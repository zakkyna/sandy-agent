//! The services where the person has an account, such as Notion. Their addresses
//! came with a plugin. The person signs in at the service itself, and only Sandy
//! holds the key: the AI names what it wants, and Sandy decides and sends it.
mod door;
mod talk;

use crate::brains::http::Cut;
use crate::brains::persist;
use crate::tools::web::{Halt, within};
use door::{Door, Key, Refused, Way};
use sandy_core::ports::Cancellation;
use sandy_core::protocol_chat::{ServiceProblem, ServiceState};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use std::{fs, io, thread};
pub use talk::Tool;
use talk::{Failed, Line, Session};

/// How long a look at a service, and a call to it, may take.
const LOOK: Duration = Duration::from_secs(60);
const CALL: Duration = Duration::from_secs(180);
/// How long it is known what a service can do, and that it lets nobody in.
const FRESH: Duration = Duration::from_secs(10 * 60);

type Browser = Box<dyn Fn(&str) -> io::Result<()> + Send + Sync>;

pub struct Services(Arc<Inner>);

struct Inner {
    file: PathBuf,
    changed: Box<dyn Fn() + Send + Sync>,
    browser: Mutex<Browser>,
    state: Mutex<State>,
    /// One renewal at a time for a service: a second one would use a key that is
    /// spent. A slow service holds up no other.
    renewing: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

#[derive(Default)]
struct State {
    /// By the address of the service.
    keys: BTreeMap<String, Key>,
    attempts: HashMap<String, Arc<AtomicBool>>,
    problems: HashMap<String, ServiceProblem>,
    ways: HashMap<String, (Instant, Result<Way, ServiceProblem>)>,
    sessions: HashMap<String, Session>,
    tools: HashMap<String, (Instant, Arc<Vec<Tool>>)>,
    /// How often the sign-in ended or became another. What began before that is
    /// asked nothing more and leaves nothing here.
    ends: HashMap<String, u64>,
}

/// Why nothing came of it, in words for the brain where the service gave them.
#[derive(Debug)]
pub enum Trouble {
    SignedOut,
    Offline,
    /// It was asked, and what became of it is not known.
    Unanswered,
    Stopped,
    Said(String),
}

impl From<Failed> for Trouble {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::SignedOut => Self::SignedOut,
            Failed::Forgotten | Failed::Offline => Self::Offline,
            Failed::Unanswered => Self::Unanswered,
            Failed::Said(words) => Self::Said(words),
        }
    }
}

fn browse(address: &str) -> io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "xdg-open"
    };
    let opened = std::process::Command::new(program).arg(address).status()?;
    let well = opened.success().then_some(());
    well.ok_or_else(|| io::ErrorKind::Other.into())
}

impl Services {
    pub(crate) fn open(folder: &std::path::Path, changed: Box<dyn Fn() + Send + Sync>) -> Self {
        let file = folder.join("services.json");
        // One that cannot be read counts as no sign-in.
        let keys = fs::read(&file).unwrap_or_default();
        let state = State {
            keys: serde_json::from_slice(&keys).unwrap_or_default(),
            ..State::default()
        };
        Self(Arc::new(Inner {
            file,
            changed,
            browser: Mutex::new(Box::new(browse)),
            state: Mutex::new(state),
            renewing: Mutex::default(),
        }))
    }

    #[doc(hidden)]
    pub fn set_browser(&self, browser: impl Fn(&str) -> io::Result<()> + Send + Sync + 'static) {
        *self.0.browser.lock().unwrap() = Box::new(browser);
    }

    pub fn state(&self, address: &str) -> (ServiceState, Option<ServiceProblem>) {
        let state = self.0.lock();
        let is = if state.attempts.contains_key(address) {
            ServiceState::SigningIn
        } else if state.keys.contains_key(address) {
            ServiceState::On
        } else {
            ServiceState::Off
        };
        (is, state.problems.get(address).copied())
    }

    pub fn is_on(&self, address: &str) -> bool {
        self.0.lock().keys.contains_key(address)
    }

    pub fn on(&self) -> Vec<String> {
        self.0.lock().keys.keys().cloned().collect()
    }

    /// Whether the person could sign in there at all.
    pub fn admits(&self, address: &str, stop: &dyn Cancellation) -> Result<(), ServiceProblem> {
        let (inner, at) = (self.0.clone(), address.to_owned());
        match within(LOOK, stop, move |cut| inner.way(&at, cut)) {
            Ok(way) => way.map(|_| ()),
            Err(_) => Err(ServiceProblem::Offline),
        }
    }

    /// Opens the sign-in in the browser. What comes of it is told by
    /// [`Services::state`].
    pub fn connect(&self, address: &str) {
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut state = self.0.lock();
            if state.attempts.contains_key(address) {
                return;
            }
            state.problems.remove(address);
            state.attempts.insert(address.into(), cancel.clone());
        }
        let (inner, address) = (self.0.clone(), address.to_owned());
        thread::spawn(move || {
            let came = inner.sign_in(&address, &cancel);
            let mut state = inner.lock();
            // A newer attempt may have taken its place.
            let own = state.attempts.get(&address);
            if !own.is_some_and(|own| Arc::ptr_eq(own, &cancel)) {
                if let Some(Ok(key)) = came {
                    key.end();
                }
                return;
            }
            state.attempts.remove(&address);
            let mut old = None;
            match came {
                Some(Ok(key)) => {
                    old = state.keys.insert(address.clone(), key);
                    state.forget(&address);
                    inner.save(&state);
                }
                Some(Err(problem)) => {
                    state.problems.insert(address, problem);
                }
                None => {}
            }
            drop(state);
            (inner.changed)();
            if let Some(old) = old {
                old.end();
            }
        });
    }

    pub fn cancel(&self, address: &str) {
        if let Some(attempt) = self.0.lock().attempts.remove(address) {
            attempt.store(true, Ordering::SeqCst);
        }
    }

    /// Lets go of the key once that is written down, and ends it at the service
    /// where it can be. Else it would be back after a restart.
    pub fn disconnect(&self, address: &str) -> io::Result<()> {
        self.cancel(address);
        let mut state = self.0.lock();
        state.problems.remove(address);
        if state.keys.contains_key(address) {
            let others = state.keys.iter().filter(|(of, _)| *of != address);
            persist(&self.0.file, &others.collect::<BTreeMap<_, _>>())?;
        }
        state.forget(address);
        if let Some(key) = state.keys.remove(address) {
            thread::spawn(move || key.end());
        }
        Ok(())
    }

    pub fn tools(&self, address: &str, stop: &dyn Cancellation) -> Result<Arc<Vec<Tool>>, Trouble> {
        if let Some((at, tools)) = self.0.lock().tools.get(address)
            && at.elapsed() < FRESH
        {
            return Ok(tools.clone());
        }
        let (inner, at) = (self.0.clone(), address.to_owned());
        let ends = self.0.lock().ends(address);
        let found = within(LOOK, stop, move |cut| {
            inner.talk(&at, cut, |line, session| line.tools(session))
        });
        let tools = Arc::new(ended(found)?);
        let known = (Instant::now(), tools.clone());
        let mut state = self.0.lock();
        if state.ends(address) == ends {
            state.tools.insert(address.into(), known);
        }
        Ok(tools)
    }

    /// What came of it, and whether it went well.
    pub fn call(
        &self,
        address: &str,
        tool: &str,
        arguments: &Value,
        stop: &dyn Cancellation,
    ) -> Result<(String, bool), Trouble> {
        let (inner, at) = (self.0.clone(), address.to_owned());
        let (tool, arguments) = (tool.to_owned(), arguments.clone());
        ended(within(CALL, stop, move |cut| {
            inner.talk(&at, cut, |line, session| {
                line.call(session, &tool, &arguments)
            })
        }))
    }
}

fn ended<T>(came: Result<Result<T, Failed>, Halt>) -> Result<T, Trouble> {
    match came {
        Ok(came) => came.map_err(Trouble::from),
        Err(Halt::Stopped) => Err(Trouble::Stopped),
        Err(Halt::Late) => Err(Trouble::Unanswered),
    }
}

impl State {
    fn forget(&mut self, address: &str) {
        self.sessions.remove(address);
        self.tools.remove(address);
        self.ways.remove(address);
        *self.ends.entry(address.into()).or_default() += 1;
    }

    fn ends(&self, address: &str) -> u64 {
        self.ends.get(address).copied().unwrap_or_default()
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    fn save(&self, state: &State) {
        if let Err(error) = persist(&self.file, &state.keys) {
            eprintln!("services: could not be saved: {}", error.kind());
        }
    }

    fn way(&self, address: &str, cut: &Cut) -> Result<Way, ServiceProblem> {
        if let Some((at, way)) = self.lock().ways.get(address)
            && at.elapsed() < FRESH
        {
            return way.clone();
        }
        let way = door::find(address, cut);
        if !matches!(way, Err(ServiceProblem::Offline)) {
            let known = (Instant::now(), way.clone());
            self.lock().ways.insert(address.into(), known);
        }
        way
    }

    /// None when it was cancelled.
    fn sign_in(
        &self,
        address: &str,
        cancelled: &AtomicBool,
    ) -> Option<Result<Key, ServiceProblem>> {
        let door: Box<Door> = match self.way(address, &Cut::default()) {
            Ok(Way::Open) => return Some(Ok(Key::default())),
            Ok(Way::Door(door)) => door,
            Err(problem) => return Some(Err(problem)),
        };
        let attempt = match door::begin(&door) {
            Ok(attempt) => attempt,
            Err(problem) => {
                if problem == ServiceProblem::NotAdmitted {
                    let known = (Instant::now(), Err(problem));
                    self.lock().ways.insert(address.into(), known);
                }
                return Some(Err(problem));
            }
        };
        if cancelled.load(Ordering::SeqCst) {
            return None;
        }
        if (self.browser.lock().unwrap())(&attempt.address).is_err() {
            return Some(Err(ServiceProblem::Failed));
        }
        door::finish(attempt, cancelled)
    }

    /// The key as it is good now. `spent` is one that was just turned away.
    fn key(&self, address: &str, spent: Option<&str>) -> Result<Key, Failed> {
        let mut all = self.renewing.lock().unwrap();
        let alone = all.entry(address.into()).or_default().clone();
        drop(all);
        let _alone = alone.lock().unwrap();
        let held = || self.lock().keys.get(address).cloned();
        let key = held().ok_or(Failed::SignedOut)?;
        let turned_away = spent.is_some_and(|spent| spent == key.access);
        if key.access.is_empty() && !turned_away || !turned_away && !key.is_old() {
            return Ok(key);
        }
        let came = key.renewed();
        let mut state = self.lock();
        // The person may have disconnected it meanwhile, or signed in anew.
        if state.keys.get(address).map(|now| &now.access) != Some(&key.access) {
            drop(state);
            if let Ok(new) = came {
                new.end();
            }
            return Err(Failed::SignedOut);
        }
        match came {
            Ok(new) => {
                state.keys.insert(address.into(), new.clone());
                self.save(&state);
                Ok(new)
            }
            Err(Refused::Dead) => {
                state.keys.remove(address);
                state.forget(address);
                self.save(&state);
                Err(Failed::SignedOut)
            }
            Err(Refused::Offline) => Err(Failed::Offline),
        }
    }

    /// Does `work` in a session with the service. What was turned away before
    /// anything was done is tried once more, with a new key or a new session.
    fn talk<T>(
        &self,
        address: &str,
        cut: &Cut,
        work: impl Fn(&Line, &Session) -> Result<T, Failed>,
    ) -> Result<T, Failed> {
        let ends = self.lock().ends(address);
        let held = || self.lock().ends(address) == ends;
        let mut key = self.key(address, None)?;
        let mut again = (true, true);
        loop {
            let line = Line {
                address,
                here: door::is_here(address),
                key: Some(&*key.access).filter(|key| !key.is_empty()),
                cut,
                held: &held,
            };
            let known = self.lock().sessions.get(address).cloned();
            let session = match known {
                Some(session) => Ok(session),
                None => line.begin().inspect(|session| {
                    let mut state = self.lock();
                    if state.ends(address) == ends {
                        state.sessions.insert(address.into(), session.clone());
                    }
                }),
            };
            match session.and_then(|session| work(&line, &session)) {
                Err(Failed::SignedOut) if again.0 && held() => {
                    again.0 = false;
                    key = self.key(address, Some(&key.access))?;
                }
                Err(Failed::Forgotten) if again.1 => {
                    again.1 = false;
                    self.lock().sessions.remove(address);
                }
                came => return came,
            }
        }
    }
}
