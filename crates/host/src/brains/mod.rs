//! One connection at a time, or the AI programs of the person's own that they
//! chose, which come before it. Only routes with a known cost boundary are
//! offered. A previously connected account can still be signed out.
pub(crate) mod guest;
pub(crate) mod http;
mod mend;
pub(crate) mod openrouter;
mod programs;
mod responses;
pub(crate) mod sign_in;

#[doc(hidden)]
pub use openrouter::Free as FreeModel;

use responses::{Failure, Way, Words};
use sandy_core::agent::{Brain, Entry, Step, ToolSpec, Trouble};
use sandy_core::policy::usage::{self, Quota};
use sandy_core::ports::{Cancellation, UnixMillis};
use sandy_core::protocol::Pace;
use sandy_core::protocol_chat::{
    AvailabilityProblem, BrainControl, BrainMaker, BrainState, BrainView, FreeSteps, Promise,
    SignInProblem, WayFacts,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

/// Where OpenAI is. Tests stand a pretend one in its place.
#[derive(Clone, Debug)]
struct OpenAi {
    issuer: String,
    api: String,
    #[cfg(test)]
    simulated_plan: bool,
}

impl Default for OpenAi {
    fn default() -> Self {
        Self {
            issuer: "https://auth.openai.com".into(),
            api: "https://api.openai.com".into(),
            #[cfg(test)]
            simulated_plan: false,
        }
    }
}

impl OpenAi {
    /// There is no documented request-level guarantee against using credits
    /// or automatic reloads on this route. Login, a saved plan, and remaining
    /// quota cannot provide it. Only the unit tests simulate such a contract.
    fn no_extra_cost(&self) -> bool {
        #[cfg(test)]
        {
            self.simulated_plan
                && local("issuer", &self.issuer).is_ok()
                && local("api", &self.api).is_ok()
        }
        #[cfg(not(test))]
        {
            false
        }
    }

    fn unavailable(&self, account: &Account) -> Option<AvailabilityProblem> {
        if self.no_extra_cost() {
            account.unavailable
        } else {
            Some(AvailabilityProblem::BillingUnknown)
        }
    }
}

/// An existing ChatGPT connection, including any sign-outs yet to confirm.
#[derive(Clone, Default, Deserialize, Serialize)]
struct Account {
    host_id: String,
    client_id: Option<String>,
    subject: Option<String>,
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_at: u64,
    /// It was connected and has to be signed in again.
    signed_out: bool,
    /// The person said no to the use of their plan.
    ask_consent: bool,
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unavailable: Option<AvailabilityProblem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    limit: Option<Trouble>,
    /// A local wait is not a reset promised by the service. It must never
    /// schedule a job to resume by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unknown_limit_until: Option<u64>,
    /// Sessions to end at OpenAI, as client and refresh token, until it says
    /// that it did.
    #[serde(default)]
    to_revoke: Vec<(String, String)>,
}

impl Account {
    fn active_limit(&self, now: u64) -> Option<Trouble> {
        if self.unknown_limit_until.is_some_and(|end| end > now) {
            return Some(Trouble::Limit { until: None });
        }
        usage::active(self.limit, now)
    }
}

/// A free model at rest.
#[derive(Clone, Copy)]
struct Rest {
    /// Milliseconds since 1970.
    until: u64,
    /// It was not to be had, and not only busy or failing.
    gone: bool,
}

/// A model that failed this often within the window rests.
const FAILURES: usize = 3;
const WINDOW: u64 = 15 * 60_000;
const FAILING_REST: u64 = 10 * 60_000;
const GONE_REST: u64 = 60 * 60_000;
const SILENT_REST: u64 = 10 * 60_000;
/// How long a model is waited for after no other could stand in for it. Longer
/// than a job waits between two tries.
const PATIENT: u64 = 30 * 60_000;

/// What is kept of the free way, in a file of its own.
#[derive(Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
struct Free {
    key: Option<String>,
    /// OpenRouter stopped taking the key.
    signed_out: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unavailable: Option<AvailabilityProblem>,
}

fn unavailable(trouble: Trouble) -> Option<AvailabilityProblem> {
    match trouble {
        Trouble::BillingUnknown => Some(AvailabilityProblem::BillingUnknown),
        Trouble::Offline => Some(AvailabilityProblem::Offline),
        _ => None,
    }
}

#[derive(Default)]
struct State {
    #[cfg(test)]
    prepared: Option<(BrainMaker, Arc<dyn Brain>)>,
    free: Free,
    programs: programs::Programs,
    /// A check at startup must not overwrite what a later request learned.
    checked_for_request: bool,
    /// The free models that may be asked, and those for a quick request.
    models: &'static [openrouter::Free],
    quick: &'static [openrouter::Free],
    /// The silences of them that are waited for.
    silence: (Duration, Duration),
    /// Kept across sign-outs and out of chat backups.
    /// None if the stored count was unreadable. Other work stays available.
    quota: Option<Quota>,
    /// The public list of models, read once after the program starts.
    listed: Option<Vec<String>>,
    /// What each free model did with a picture, so that it is not found out
    /// again at every step.
    sight: HashMap<&'static str, openrouter::Sight>,
    /// Each model with the digest of pictures it refused.
    refused: HashSet<(&'static str, [u8; 32])>,
    account: Account,
    /// The free models that are not asked for a while, and why.
    resting: HashMap<&'static str, Rest>,
    /// The models that were left before they began, since they were last asked.
    left: HashSet<&'static str>,
    /// Those of them that no other could stand in for at that pace: until when
    /// they are waited for, in milliseconds since 1970, and whether the others
    /// only had no room.
    patient: HashMap<(&'static str, Pace), (u64, bool)>,
    /// When each free model failed lately, in milliseconds since 1970.
    failed: HashMap<&'static str, Vec<u64>>,
    /// Moves when the person signs in or out, so that an older request does not
    /// write over that.
    epoch: u64,
    /// The sign-in under way: its address and how to end it.
    attempt: Option<(String, Arc<AtomicBool>)>,
    problem: Option<SignInProblem>,
    /// OpenAI will not let this account be used.
    not_eligible: bool,
    /// The saved model was in the list the last time it was read.
    model_listed: bool,
}

struct Inner {
    file: PathBuf,
    free_file: PathBuf,
    programs_file: PathBuf,
    roles_file: PathBuf,
    usage_file: PathBuf,
    /// Wall clock for the persisted usage limits, in milliseconds since 1970.
    usage_time: Box<dyn Fn() -> u64 + Send + Sync>,
    openai: OpenAi,
    openrouter: String,
    test: Option<String>,
    changed: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
    /// A refresh token works once, so one refresh at a time.
    refreshing: Mutex<()>,
}

pub struct Connection {
    inner: Arc<Inner>,
}

/// Hosts choose a connection factory in code. No protocol or configuration
/// field can select a different factory.
pub type Connect<'a> = dyn Fn(&Path, Box<dyn Fn() + Send + Sync>) -> io::Result<Connection> + 'a;

/// A loopback fixture. Never constructed by the installed application.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub enum Simulation {
    Local,
    Services,
    #[cfg(test)]
    IncludedPlan,
}

impl Connection {
    /// Production connections never inherit provider addresses from the
    /// environment.
    pub fn open(folder: &Path, changed: Box<dyn Fn() + Send + Sync>) -> io::Result<Self> {
        Self::create(
            folder,
            None,
            OpenAi::default(),
            openrouter::BASE,
            changed,
            responses::now_ms,
        )
    }

    #[doc(hidden)]
    pub fn simulated(
        folder: &Path,
        fixture: Simulation,
        url: &str,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> io::Result<Self> {
        Self::simulated_with_clock(folder, fixture, url, changed, responses::now_ms)
    }

    /// Tests can move past a quota boundary without changing the system clock.
    #[doc(hidden)]
    pub fn simulated_with_clock(
        folder: &Path,
        fixture: Simulation,
        url: &str,
        changed: Box<dyn Fn() + Send + Sync>,
        usage_time: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let url = local("simulated service", url)?;
        let openai = OpenAi {
            issuer: url.clone(),
            api: url.clone(),
            #[cfg(test)]
            simulated_plan: matches!(fixture, Simulation::IncludedPlan),
        };
        let test = matches!(fixture, Simulation::Local).then(|| url.clone());
        Self::create(folder, test, openai, &url, changed, usage_time)
    }

    fn create(
        folder: &Path,
        test: Option<String>,
        openai: OpenAi,
        openrouter: &str,
        changed: Box<dyn Fn() + Send + Sync>,
        usage_time: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> io::Result<Self> {
        std::fs::create_dir_all(folder)?;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
        let file = folder.join("account.json");
        // A file that cannot be read counts as no account: signing in writes a
        // new one.
        let mut account: Account = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Account::default(),
            Err(error) => return Err(error),
        };
        // Older versions saved an untimed refusal forever. Its job already
        // waits for an explicit resume, and the service gave no deadline.
        if matches!(account.limit, Some(Trouble::Limit { until: None })) {
            account.limit = None;
        }
        let free_file = folder.join("openrouter.json");
        let free: Free = match std::fs::read(&free_file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Free::default(),
            Err(error) => return Err(error),
        };
        let unconfirmed = test.is_none() && !account.to_revoke.is_empty();
        let counting = test.is_none() && free.key.is_some();
        let usage_file = folder.join("usage.json");
        let programs_file = folder.join("programs.json");
        // Only the real services go with the real computer.
        let real = test.is_none() && openrouter == openrouter::BASE;
        let roles_file = folder.join("roles.json");
        let mut programs = programs::Programs::load(&programs_file, real);
        programs.set_roles(&roles_file);
        let quota = load(&usage_file).ok();
        let connection = Self {
            inner: Arc::new(Inner {
                file,
                free_file,
                programs_file,
                roles_file,
                usage_file,
                usage_time: Box::new(usage_time),
                openai,
                openrouter: openrouter.to_owned(),
                test,
                changed,
                state: Mutex::new(State {
                    account,
                    free,
                    programs,
                    quota,
                    models: openrouter::MODELS,
                    quick: openrouter::QUICK,
                    silence: openrouter::SILENCE,
                    ..State::default()
                }),
                refreshing: Mutex::new(()),
            }),
        };
        if unconfirmed {
            Inner::revoke_in_background(&connection.inner);
        }
        if counting {
            Inner::count_in_background(&connection.inner);
        }
        Ok(connection)
    }

    /// A test stands its own list of free models in the place of Sandy's.
    #[doc(hidden)]
    pub fn use_models(&self, models: &'static [FreeModel]) {
        let mut state = self.inner.lock();
        (state.models, state.quick) = (models, models);
    }

    /// A test stands short silences in the place of Sandy's.
    #[doc(hidden)]
    pub fn wait_for(&self, next: Duration, last: Duration) {
        self.inner.lock().silence = (next, last);
    }

    /// A test lets the time pass that models rest.
    #[doc(hidden)]
    pub fn end_rests(&self) {
        self.inner.lock().resting.clear();
    }

    #[cfg(test)]
    pub(crate) fn prepare(&self, service: BrainMaker, brain: Arc<dyn Brain>) {
        self.inner.lock().prepared = Some((service, brain));
    }

    pub fn state(&self) -> BrainState {
        if self.inner.test.is_some() {
            return BrainState::Ready {
                with: BrainMaker::Test,
                free: None,
            };
        }
        let state = self.inner.lock();
        #[cfg(test)]
        if let Some((with, _)) = &state.prepared {
            return BrainState::Ready {
                with: *with,
                free: None,
            };
        }
        let problem = state.problem;
        if let Some((address, _)) = &state.attempt {
            BrainState::SigningIn {
                address: address.clone(),
            }
        } else if !state.programs.chosen().is_empty() {
            let with = BrainMaker::Installed;
            if state.programs.usable() {
                BrainState::Ready { with, free: None }
            } else {
                BrainState::SignedOut { with, problem }
            }
        } else if state.free.key.is_some() {
            if let Some(problem) = state.free.unavailable {
                return BrainState::Unavailable {
                    with: BrainMaker::Openrouter,
                    problem,
                };
            }
            BrainState::Ready {
                with: BrainMaker::Openrouter,
                free: state
                    .quota
                    .as_ref()
                    .and_then(|quota| quota.available((self.inner.usage_time)())),
            }
        } else if state.free.signed_out {
            BrainState::SignedOut {
                with: BrainMaker::Openrouter,
                problem,
            }
        } else if state.not_eligible {
            // Why the free way tried since then did not connect comes first.
            BrainState::Missing {
                problem: problem.or(Some(SignInProblem::NotAllowed)),
            }
        } else if state.account.signed_out {
            BrainState::SignedOut {
                with: BrainMaker::Chatgpt,
                problem,
            }
        } else if state.account.refresh_token.is_some() {
            if let Some(problem) = self.inner.openai.unavailable(&state.account) {
                return BrainState::Unavailable {
                    with: BrainMaker::Chatgpt,
                    problem,
                };
            }
            BrainState::Ready {
                with: BrainMaker::Chatgpt,
                free: None,
            }
        } else {
            BrainState::Missing { problem }
        }
    }

    /// The state with what is true of each way to connect, as a device is told.
    pub fn view(&self) -> BrainView {
        let free = {
            let state = self.inner.lock();
            [state.models, state.quick].concat()
        };
        let mut ways = std::collections::BTreeMap::new();
        if self.inner.test.is_none() {
            ways.insert(BrainMaker::Openrouter, openrouter::facts(&free));
        }
        if self.inner.test.is_none() && self.inner.openai.no_extra_cost() {
            // OpenAI's pages do not say clearly what a plan keeps or learns.
            ways.insert(
                BrainMaker::Chatgpt,
                WayFacts {
                    readers: vec!["OpenAI".into()],
                    kept: Promise::Unstated,
                    learned: Promise::Unstated,
                    jobs_a_day: None,
                    kept_days: None,
                    sees_pictures: None,
                },
            );
        }
        let (assistants, chosen, roles) = {
            let programs = &self.inner.lock().programs;
            let chosen = programs.chosen().to_vec();
            (programs.seen(), chosen, programs.roles())
        };
        BrainView {
            state: self.state(),
            ways,
            guest_offer: None,
            assistants,
            chosen,
            roles,
        }
    }

    /// Starts, cancels or ends the sign-in and gives the state after it.
    pub fn control(&self, control: BrainControl, with: Option<BrainMaker>) -> BrainState {
        #[cfg(test)]
        if control == BrainControl::SignOut {
            self.inner.lock().prepared = None;
        }
        if self.inner.test.is_none() {
            match control {
                BrainControl::SignIn if with == Some(BrainMaker::Openrouter) => {
                    Inner::sign_in_free(&self.inner)
                }
                BrainControl::SignIn
                    if with == Some(BrainMaker::Chatgpt) && self.inner.openai.no_extra_cost() =>
                {
                    Inner::sign_in(&self.inner)
                }
                // Older clients still offer ChatGPT. Preserve any other
                // connection, and do not open the browser or start an attempt.
                BrainControl::SignIn
                | BrainControl::Look
                | BrainControl::Choose
                | BrainControl::OpenSignIn
                | BrainControl::Install
                | BrainControl::Roles => {}
                BrainControl::Cancel => {
                    if let Some((_, cancel)) = self.inner.lock().attempt.take() {
                        cancel.store(true, Ordering::SeqCst);
                    }
                }
                BrainControl::SignOut => {
                    if !self.inner.lock().programs.chosen().is_empty() {
                        let _ = self.choose(Vec::new());
                    } else if !self.inner.leave_free() {
                        self.inner.sign_out();
                    }
                }
            }
        }
        self.state()
    }
}

/// What the thread of an exchange tells.
enum News {
    Words(Option<String>),
    Step(Result<Step, Trouble>),
}

impl Brain for Connection {
    fn next(
        &self,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        self.next_at(Pace::Careful, rules, talk, tools, stop, &|_| {})
    }

    fn next_at(
        &self,
        pace: Pace,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
        writing: &dyn Fn(Option<&str>),
    ) -> Result<Step, Trouble> {
        #[cfg(test)]
        {
            let prepared = self.inner.lock().prepared.clone();
            if let Some((_, brain)) = prepared {
                return brain.next_at(pace, rules, talk, tools, stop, writing);
            }
        }
        // The exchange has its own thread, so that Stop is heard while it waits.
        // It goes on without us only as far as a refresh that has to be kept.
        let (inner, cut) = (self.inner.clone(), Arc::new(http::Cut::default()));
        let (sender, receiver) = mpsc::channel();
        let theirs = cut.clone();
        let (rules, talk, tools) = (rules.to_owned(), talk.to_vec(), tools.to_vec());
        std::thread::spawn(move || {
            let programs = inner.test.is_none() && !inner.lock().programs.chosen().is_empty();
            let free = inner.test.is_none() && {
                let state = inner.lock();
                state.free.key.is_some() || state.free.signed_out
            };
            let words = |words: Option<&str>| {
                let _ = sender.send(News::Words(words.map(String::from)));
            };
            let step = if programs {
                inner.ask_programs(&rules, &talk, &tools, &theirs)
            } else if free {
                Inner::ask_free(&inner, pace, &rules, &talk, &tools, &theirs, &words)
            } else {
                inner.ask(&rules, &talk, &tools, &theirs, &words)
            };
            let _ = sender.send(News::Step(step));
        });
        const LOOK: Duration = Duration::from_millis(50);
        let mut looked = Instant::now();
        loop {
            match receiver.recv_timeout(LOOK) {
                Ok(News::Step(step)) => {
                    if step.as_ref().map_or(true, |step| !step.calls.is_empty()) {
                        writing(None);
                    }
                    return step;
                }
                Ok(News::Words(words)) => writing(words.as_deref()),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            // Also while words come without a pause.
            if looked.elapsed() >= LOOK {
                if stop.cancelled() {
                    break;
                }
                looked = Instant::now();
            }
        }
        cut.cut();
        writing(None);
        Err(Trouble::Broken)
    }

    fn researcher(&self) -> Option<String> {
        #[cfg(test)]
        if let Some((_, brain)) = &self.inner.lock().prepared {
            return brain.researcher();
        }
        self.inner.researcher()
    }

    fn research(&self, question: &str, stop: &dyn Cancellation) -> Result<String, Trouble> {
        self.inner.research(question, &|| stop.cancelled())
    }

    fn ready(&self) -> bool {
        matches!(self.state(), BrainState::Ready { .. })
    }

    fn connection(&self) -> u64 {
        self.inner.lock().epoch
    }
}

impl State {
    fn rest(&mut self, model: &'static str, wait: u64, gone: bool) {
        let until = responses::now_ms().saturating_add(wait);
        self.resting.insert(model, Rest { until, gone });
    }

    fn note_failure(&mut self, model: &'static str) {
        let now = responses::now_ms();
        let failed = self.failed.entry(model).or_default();
        failed.retain(|at| now.saturating_sub(*at) < WINDOW);
        failed.push(now);
        if failed.len() >= FAILURES {
            failed.clear();
            self.rest(model, FAILING_REST, false);
        }
    }
}

/// A step that broke off, or that says and asks for nothing.
fn broken(step: &Step) -> bool {
    step.cut || (step.say.trim().is_empty() && step.calls.is_empty())
}

/// The free model that made the last step of the job now worked on. A new
/// message starts at the top of the list again.
fn last_model(talk: &[Entry]) -> Option<String> {
    talk.iter()
        .rev()
        .take_while(|entry| !matches!(entry, Entry::Person { .. }))
        .find_map(|entry| match entry {
            Entry::Said {
                keep: Some(keep), ..
            } => serde_json::from_str::<Value>(keep).ok()?["model"]
                .as_str()
                .map(str::to_owned),
            _ => None,
        })
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    fn save(&self, account: &Account) {
        write(&self.file, account);
    }

    fn sign_in_free(inner: &Arc<Self>) {
        let mut state = inner.lock();
        if state.attempt.is_some() {
            return;
        }
        state.problem = None;
        let Ok(attempt) = openrouter::begin(&inner.openrouter) else {
            state.problem = Some(SignInProblem::Failed);
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        state.attempt = Some((attempt.address.clone(), cancel.clone()));
        let inner = inner.clone();
        std::thread::spawn(move || {
            let Some(result) = openrouter::finish(attempt, &inner.openrouter, &cancel) else {
                return;
            };
            let checked = (inner.usage_time)();
            let result = result.map(|key| {
                let counted = openrouter::count(&inner.openrouter, &key, &http::Cut::default());
                (key, counted)
            });
            let mut state = inner.lock();
            if cancel.load(Ordering::SeqCst) {
                // The key was already made; only the person can delete it.
                if result.is_ok() {
                    state.problem = Some(SignInProblem::KeyRemains);
                }
                return;
            }
            state.attempt = None;
            let mut ends = false;
            match result {
                Ok((key, counted)) => {
                    // One way at a time: a ChatGPT session is ended.
                    ends = inner.end_session(&mut state);
                    inner.checked_key(&mut state, key, checked, counted);
                }
                Err(problem) => state.problem = Some(problem),
            }
            drop(state);
            (inner.changed)();
            if ends {
                Inner::revoke_in_background(&inner);
            }
        });
    }

    /// Signing in and reopening a saved connection use the same check.
    fn checked_key(
        &self,
        state: &mut State,
        key: String,
        checked: u64,
        counted: Result<FreeSteps, Trouble>,
    ) {
        if counted == Err(Trouble::SignedOut) {
            self.forget_free(state, true);
            state.problem = None;
            return;
        }
        let free = Free {
            key: Some(key),
            signed_out: false,
            unavailable: counted.err().and_then(unavailable),
        };
        if state.free != free {
            state.free = free;
            write(&self.free_file, &state.free);
        }
        if let (Some(quota), Ok(counted)) = (&mut state.quota, counted) {
            quota.observe(checked, counted);
        }
    }

    /// Forgets the free way. False when it was not the one in use.
    fn leave_free(&self) -> bool {
        let mut state = self.lock();
        let had = state.free.key.is_some();
        if !had && !state.free.signed_out {
            return false;
        }
        if let Some((_, cancel)) = state.attempt.take() {
            cancel.store(true, Ordering::SeqCst);
        }
        // The key still works at OpenRouter until the person deletes it there.
        self.forget_free(&mut state, false);
        state.problem = had.then_some(SignInProblem::KeyRemains);
        true
    }

    fn forget_free(&self, state: &mut State, signed_out: bool) {
        state.free = Free {
            key: None,
            signed_out,
            unavailable: None,
        };
        state.epoch += 1;
        write(&self.free_file, &state.free);
    }

    /// Ends the free way because of what a request of `epoch` was told.
    fn end_free(&self, epoch: u64, signed_out: bool, problem: Option<SignInProblem>) {
        let mut state = self.lock();
        if state.epoch != epoch {
            return;
        }
        self.forget_free(&mut state, signed_out);
        state.problem = problem;
        drop(state);
        (self.changed)();
    }

    /// Save only the reason the current connection cannot be used. A late
    /// answer must not change the next account or restore a signed-out one.
    fn availability(&self, epoch: u64, problem: Option<AvailabilityProblem>) {
        let mut state = self.lock();
        if state.epoch != epoch {
            return;
        }
        if state.free.key.is_some() {
            if state.free.unavailable == problem {
                return;
            }
            state.free.unavailable = problem;
            write(&self.free_file, &state.free);
        } else if state.account.refresh_token.is_some() && !state.account.signed_out {
            // A successful reply to an earlier request is not a cost check.
            if state.account.unavailable == problem
                || state.account.unavailable == Some(AvailabilityProblem::BillingUnknown)
            {
                return;
            }
            state.account.unavailable = problem;
            self.save(&state.account);
        } else {
            return;
        }
        drop(state);
        (self.changed)();
    }

    fn count_in_background(inner: &Arc<Self>) {
        let inner = inner.clone();
        std::thread::spawn(move || {
            let (key, epoch) = {
                let state = inner.lock();
                (state.free.key.clone(), state.epoch)
            };
            let Some(key) = key else {
                return;
            };
            let checked = (inner.usage_time)();
            let counted = openrouter::count(&inner.openrouter, &key, &http::Cut::default());
            let mut state = inner.lock();
            if state.epoch == epoch && !state.checked_for_request {
                inner.checked_key(&mut state, key, checked, counted);
                drop(state);
                (inner.changed)();
            }
        });
    }

    /// Every inference POST costs a free request, including a new shape of the
    /// same picture or a second model. A missing count never allows a call.
    fn reserve(&self, epoch: u64, key: &str, cut: &http::Cut) -> Result<(), openrouter::No> {
        use openrouter::No;
        {
            let mut state = self.lock();
            if state.epoch != epoch || cut.is_cut() {
                return Err(No::Trouble(Trouble::NeedsBrain));
            }
            state.checked_for_request = true;
        }
        let checked = (self.usage_time)();
        let count =
            openrouter::count(&self.openrouter, key, cut).map_err(|trouble| match trouble {
                Trouble::SignedOut => No::Key,
                trouble => No::Trouble(trouble),
            })?;
        let mut state = self.lock();
        if state.epoch != epoch || cut.is_cut() {
            return Err(No::Trouble(Trouble::NeedsBrain));
        }
        let now = (self.usage_time)();
        let stored = state.quota.as_mut().ok_or(No::Trouble(Trouble::Broken))?;
        let mut quota = stored.clone();
        let result = quota.reserve_checked(checked, now, count);
        let reserved = quota != *stored;
        if reserved {
            persist(&self.usage_file, &quota).map_err(|_| No::Trouble(Trouble::Broken))?;
            *stored = quota;
        }
        let recovered = state.free.unavailable.take().is_some();
        if recovered {
            write(&self.free_file, &state.free);
        }
        if recovered || reserved {
            drop(state);
            (self.changed)();
        }
        result.map_err(No::Trouble)
    }

    /// A step from a free model. When none gives one, those that were left
    /// before they began are given their time after all: a slow model that does
    /// the job is better than none.
    fn ask_free(
        inner: &Arc<Self>,
        pace: Pace,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        cut: &http::Cut,
        words: Words,
    ) -> Result<Step, Trouble> {
        let result = Self::ask_models(inner, pace, rules, talk, tools, cut, words);
        if cut.is_cut() || result.as_ref().is_ok_and(|step| !broken(step)) {
            return result;
        }
        let mut state = inner.lock();
        let left = std::mem::take(&mut state.left);
        if left.is_empty() {
            return result;
        }
        let now = responses::now_ms();
        let no_room = matches!(result, Err(Trouble::Busy { .. }));
        for model in left {
            state.resting.remove(model);
            let patient = (now + PATIENT, no_room);
            state.patient.insert((model, pace), patient);
        }
        // Whatever the others said, the job is not over and has nobody's rest to
        // wait for.
        match result {
            Err(Trouble::Crowded { until: Some(_) }) => Err(Trouble::Crowded {
                until: Some(UnixMillis(now)),
            }),
            Err(
                Trouble::Busy { .. } | Trouble::NoModel { .. } | Trouble::Blocked | Trouble::Broken,
            ) => Err(Trouble::Busy { until: None }),
            result => result,
        }
    }

    fn ask_models(
        inner: &Arc<Self>,
        pace: Pace,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        cut: &http::Cut,
        words: Words,
    ) -> Result<Step, Trouble> {
        let (key, epoch, listed, models, silence, enough) = {
            let state = inner.lock();
            let Some(key) = state.free.key.clone() else {
                return Err(Trouble::SignedOut);
            };
            (
                key,
                state.epoch,
                state.listed.clone(),
                match pace {
                    Pace::Quick => state.quick,
                    Pace::Careful => state.models,
                },
                state.silence,
                // With the last requests of the day nobody is left: there may be
                // none for another, or to come back.
                state
                    .quota
                    .as_ref()
                    .and_then(|quota| quota.available((inner.usage_time)()))
                    .is_none_or(|today| today.left >= openrouter::AT_MOST.into()),
            )
        };
        let listed = match listed {
            Some(listed) => listed,
            None => openrouter::listed(&inner.openrouter, cut)?,
        };
        let named = openrouter::fit(models, talk, &listed);
        let none = named.is_empty();
        let mut models = named.clone();
        let patient: HashMap<&str, bool> = {
            let mut state = inner.lock();
            // A list that names none of ours is read again the next time.
            state.listed = (!none).then_some(listed);
            let now = responses::now_ms();
            state.resting.retain(|_, rest| rest.until > now);
            models.retain(|free| !state.resting.contains_key(free.model));
            state.patient.retain(|_, (until, _)| *until > now);
            let patient = state.patient.iter().filter(|((_, of), _)| *of == pace);
            patient
                .map(|((model, _), (_, no_room))| (*model, *no_room))
                .collect()
        };
        // The model that made the job's last step goes on, among those that can
        // see what there is to see. One that no other could stand in for comes
        // before it, but after those that only had no room: they say at once
        // whether they have it now.
        let last = last_model(talk);
        let pictures = openrouter::pictures(talk);
        models.sort_by_key(|free| {
            let other = last.as_deref() != Some(free.model);
            let turn = match patient.get(free.model) {
                Some(no_room) if *no_room && other => 2,
                Some(_) => 0,
                None => 1,
            };
            (pictures && !free.pictures, turn, other)
        });
        // Its turn comes within the requests of a step.
        let most = openrouter::AT_MOST as usize;
        let mut beyond = models.iter().skip(most);
        if let Some(at) = beyond.position(|free| patient.contains_key(free.model)) {
            let slow = models.remove(most + at);
            models.insert(most - 1, slow);
        }
        let connected = || inner.lock().epoch == epoch;
        let asked = openrouter::Asked {
            connected: &connected,
            reserve: &|| inner.reserve(epoch, &key, cut),
            base: &inner.openrouter,
            key: &key,
            rules,
            talk,
            tools,
            requests: Default::default(),
            used: Default::default(),
            silence,
            spare: Default::default(),
            words,
        };
        // Models that refused the request with a picture in it.
        let mut refused = Vec::new();
        let (mut failed, mut malformed) = (false, 0);
        // Models that the talk is too long for.
        let mut long = Vec::new();
        // What arrived of a reply that broke off or said nothing.
        let mut broke = None;
        let shown = openrouter::digest(talk);
        for (at, free) in models.iter().enumerate() {
            let model = free.model;
            let seen = {
                let state = inner.lock();
                // One that sees no less: with pictures, a model that sees them
                // and has not refused these, unless this one is blind itself.
                let other = models[at + 1..].iter().any(|next| {
                    !pictures
                        || !free.pictures
                        || (next.pictures && !state.refused.contains(&(next.model, shown)))
                });
                asked
                    .spare
                    .set(other && enough && !patient.contains_key(model));
                if state.refused.contains(&(model, shown)) {
                    Some(openrouter::Sight::Refused)
                } else {
                    state.sight.get(model).copied()
                }
            };
            let before = asked.requests.get();
            let result = asked.step(free, seen, cut);
            if asked.requests.get() > before {
                inner.lock().left.remove(model);
            }
            // The next one starts its own answer.
            if result.as_ref().map_or(true, |(step, _)| broken(step)) {
                words(None);
            }
            match result {
                Ok((mut step, sight)) => {
                    let mut state = inner.lock();
                    if let Some(sight) = sight {
                        state.sight.insert(model, sight);
                    }
                    // Another model took the same talk, so it was the pictures.
                    for model in refused.drain(..) {
                        state.refused.insert((model, shown));
                    }
                    let broken = broken(&step);
                    if broken {
                        state.note_failure(model);
                    }
                    drop(state);
                    if !broken {
                        step.used = asked.used.get();
                        return Ok(step);
                    }
                    broke = Some(step);
                }
                // Money is told of, whichever connection it was.
                Err(openrouter::No::Charged) => {
                    inner.end_free(epoch, false, Some(SignInProblem::Charged));
                    return Err(Trouble::Charged);
                }
                // Stopped: nothing more is sent, and nothing is held against
                // the model.
                Err(_) if cut.is_cut() => return Err(Trouble::Failed),
                // What a connection that is gone was told says nothing about
                // the present one.
                Err(_) if !connected() => return Err(Trouble::NeedsBrain),
                Err(openrouter::No::Key) => {
                    inner.end_free(epoch, true, None);
                    return Err(Trouble::SignedOut);
                }
                Err(openrouter::No::Busy(seconds)) => {
                    let wait = seconds.unwrap_or(60).saturating_mul(1000);
                    inner.lock().rest(model, wait, false);
                }
                // Asked again only when it has rested, so that the next
                // steps do not wait for it too.
                Err(openrouter::No::Silent { early }) => {
                    let mut state = inner.lock();
                    state.rest(model, SILENT_REST, false);
                    if early {
                        state.left.insert(model);
                    } else {
                        // It had the longer wait.
                        state.patient.remove(&(model, pace));
                    }
                }
                Err(openrouter::No::Failed) => {
                    inner.lock().note_failure(model);
                    failed = true;
                }
                Err(openrouter::No::Gone) => {
                    let mut state = inner.lock();
                    state.rest(model, GONE_REST, true);
                    state.listed = None;
                }
                // Another model may have more room.
                Err(openrouter::No::Trouble(Trouble::TooLong)) => long.push(model),
                Err(openrouter::No::Trouble(trouble)) => {
                    if let Some(problem) = unavailable(trouble) {
                        inner.availability(epoch, Some(problem));
                    }
                    if matches!(trouble, Trouble::Limit { .. } | Trouble::MinuteLimit { .. }) {
                        let mut state = inner.lock();
                        if state.epoch == epoch
                            && let Some(quota) = &mut state.quota
                        {
                            quota.pause(trouble);
                            persist(&inner.usage_file, quota).map_err(|_| Trouble::Broken)?;
                        }
                    }
                    return Err(trouble);
                }
                // The model that sees pictures is asked first. When it refuses
                // the request, the text model is still to be asked.
                Err(openrouter::No::Shape) if pictures => refused.push(model),
                // One other model may take it. Not more.
                Err(openrouter::No::Shape) => {
                    malformed += 1;
                    if malformed == 2 {
                        return Err(Trouble::Broken);
                    }
                }
                Err(openrouter::No::Spent) => break,
            }
        }
        // The loop goes on from what did arrive.
        if let Some(mut step) = broke {
            step.used = asked.used.get();
            return Ok(step);
        }
        if failed {
            return Err(if long.is_empty() {
                Trouble::Failed
            } else {
                Trouble::Crowded { until: None }
            });
        }
        // Nobody is left: the wait is until the first of them has rested. When
        // the talk was too long for one, only a model that rests and is still
        // to be had may take it.
        let first = {
            let state = inner.lock();
            let resting = named
                .iter()
                .filter(|free| !long.contains(&free.model))
                .filter_map(|free| state.resting.get(free.model))
                .filter(|rest| long.is_empty() || !rest.gone);
            resting.copied().min_by_key(|rest| rest.until)
        };
        Err(match first {
            Some(Rest { until, gone: true }) => Trouble::NoModel {
                until: Some(UnixMillis(until)),
            },
            Some(Rest { until, .. }) if !long.is_empty() => Trouble::Crowded {
                until: Some(UnixMillis(until)),
            },
            Some(Rest { until, .. }) => Trouble::Busy {
                until: Some(UnixMillis(until)),
            },
            None if none => Trouble::NoModel { until: None },
            None if !long.is_empty() => Trouble::TooLong,
            None => Trouble::Broken,
        })
    }

    fn sign_in(inner: &Arc<Self>) {
        let mut state = inner.lock();
        if state.attempt.is_some() {
            return;
        }
        state.problem = None;
        state.not_eligible = false;
        if state.account.host_id.is_empty() {
            match sign_in::host_id() {
                Ok(id) => state.account.host_id = id,
                Err(_) => {
                    state.problem = Some(SignInProblem::Failed);
                    return;
                }
            }
            inner.save(&state.account);
        }
        let account = &state.account;
        // A person who said no to the plan has a client but no subject yet.
        let known = account
            .client_id
            .clone()
            .map(|client| (client, account.subject.clone()));
        let attempt = match sign_in::begin(
            &inner.openai.issuer,
            &account.host_id,
            known,
            account.ask_consent,
        ) {
            Ok(attempt) => attempt,
            Err(_) => {
                state.problem = Some(SignInProblem::Failed);
                return;
            }
        };
        let cancel = Arc::new(AtomicBool::new(false));
        state.attempt = Some((attempt.address.clone(), cancel.clone()));
        let inner = inner.clone();
        std::thread::spawn(move || {
            let Some(result) = sign_in::finish(&attempt, &inner.openai.issuer, &cancel) else {
                return;
            };
            let mut state = inner.lock();
            if cancel.load(Ordering::SeqCst) {
                drop(state);
                let session = match result {
                    Ok(signed_in) => Some((signed_in.client_id, signed_in.tokens.refresh)),
                    Err(failed) => failed.dropped,
                };
                if let Some(session) = session {
                    inner.to_end(session);
                    Inner::revoke_in_background(&inner);
                }
                return;
            }
            state.attempt = None;
            let mut dropped = None;
            let account = &mut state.account;
            match result {
                Ok(signed_in) => {
                    account.client_id = Some(signed_in.client_id);
                    account.subject = Some(signed_in.subject);
                    account.access_token = Some(signed_in.tokens.access);
                    account.refresh_token = Some(signed_in.tokens.refresh);
                    account.expires_at = signed_in.tokens.expires_at;
                    account.signed_out = false;
                    account.ask_consent = false;
                    account.model = None;
                    account.unavailable = None;
                    account.limit = None;
                    account.unknown_limit_until = None;
                    if state.free.key.is_some() || state.free.signed_out {
                        inner.forget_free(&mut state, false);
                    }
                    state.epoch += 1;
                    state.model_listed = false;
                }
                Err(failed) => {
                    dropped = failed.dropped;
                    if let Some(client) = failed.without_plan {
                        account.client_id = Some(client);
                        account.ask_consent = true;
                    } else if failed.problem == SignInProblem::Failed && attempt.known.is_some() {
                        // The saved client did not work, perhaps for another
                        // account. The next attempt registers anew.
                        account.client_id = None;
                        account.subject = None;
                    }
                    state.problem = Some(failed.problem);
                }
            }
            let unkept = dropped.is_some();
            state.account.to_revoke.extend(dropped);
            inner.save(&state.account);
            drop(state);
            (inner.changed)();
            if unkept {
                Inner::revoke_in_background(&inner);
            }
        });
    }

    fn sign_out(self: &Arc<Self>) {
        let mut state = self.lock();
        if let Some((_, cancel)) = state.attempt.take() {
            cancel.store(true, Ordering::SeqCst);
        }
        let ends = self.end_session(&mut state);
        drop(state);
        if ends {
            Self::revoke_in_background(self);
        }
    }

    /// Forgets the ChatGPT account. True when a session has to be ended at
    /// OpenAI.
    fn end_session(&self, state: &mut State) -> bool {
        state.epoch += 1;
        state.problem = None;
        state.not_eligible = false;
        state.model_listed = false;
        let account = &mut state.account;
        let token = account.refresh_token.take();
        account.access_token = None;
        account.expires_at = 0;
        account.signed_out = false;
        account.model = None;
        account.unavailable = None;
        account.limit = None;
        account.unknown_limit_until = None;
        let session = account.client_id.clone().zip(token);
        let ends = session.is_some();
        account.to_revoke.extend(session);
        // Saved with the token still named, so that the end of the session is
        // not forgotten when the program ends now.
        self.save(account);
        ends
    }

    /// Keeps a session that has to be ended at OpenAI.
    fn to_end(&self, session: (String, String)) {
        let mut state = self.lock();
        state.account.to_revoke.push(session);
        self.save(&state.account);
    }

    fn revoke_in_background(inner: &Arc<Self>) {
        let inner = inner.clone();
        std::thread::spawn(move || inner.revoke_all());
    }

    /// Ends the sessions that wait for it. What OpenAI does not confirm stays,
    /// is said to the person, and is tried again at the next start.
    fn revoke_all(&self) {
        let waiting = self.lock().account.to_revoke.clone();
        for session in waiting {
            if sign_in::revoke(&self.openai.issuer, &session.0, &session.1) {
                let mut state = self.lock();
                state.account.to_revoke.retain(|left| *left != session);
                self.save(&state.account);
            } else {
                eprintln!("brain: OpenAI did not confirm the sign-out");
            }
        }
        let mut state = self.lock();
        if !state.account.to_revoke.is_empty() {
            state.problem = Some(SignInProblem::SignOutUnconfirmed);
        } else if state.problem == Some(SignInProblem::SignOutUnconfirmed) {
            state.problem = None;
        }
        drop(state);
        (self.changed)();
    }

    /// Checked before refresh, model discovery, and each submission. A stale
    /// account or an earlier successful reply cannot authorize another call.
    fn check_chatgpt(&self, state: &State, epoch: u64) -> Result<(), Trouble> {
        if state.epoch != epoch || state.not_eligible {
            return Err(Trouble::NeedsBrain);
        }
        if state.account.signed_out {
            return Err(Trouble::SignedOut);
        }
        if state.account.refresh_token.is_none() {
            return Err(Trouble::NeedsBrain);
        }
        if self.openai.unavailable(&state.account) == Some(AvailabilityProblem::BillingUnknown) {
            return Err(Trouble::BillingUnknown);
        }
        if let Some(limit) = state.account.active_limit((self.usage_time)()) {
            return Err(limit);
        }
        Ok(())
    }

    /// The token to send, refreshed when it is about to end or when `rejected`
    /// is the one in use.
    fn token(&self, epoch: u64, rejected: Option<&str>) -> Result<String, Trouble> {
        let _one = self.refreshing.lock().unwrap();
        let (client, refresh) = {
            let state = self.lock();
            self.check_chatgpt(&state, epoch)?;
            let account = &state.account;
            let (Some(access), Some(refresh), Some(client)) = (
                &account.access_token,
                &account.refresh_token,
                &account.client_id,
            ) else {
                return Err(Trouble::NeedsBrain);
            };
            if account.expires_at > sign_in::now() + 60 && rejected != Some(access.as_str()) {
                return Ok(access.clone());
            }
            (client.clone(), refresh.clone())
        };
        let answer = sign_in::refresh(&self.openai.issuer, &client, &refresh);
        let mut state = self.lock();
        if state.epoch != epoch {
            // The person signed out or in meanwhile.
            drop(state);
            if let Ok(tokens) = answer {
                self.to_end((client, tokens.refresh));
                self.revoke_all();
            }
            return Err(Trouble::Offline);
        }
        match answer {
            Ok(tokens) => {
                state.account.access_token = Some(tokens.access.clone());
                state.account.refresh_token = Some(tokens.refresh);
                state.account.expires_at = tokens.expires_at;
                self.save(&state.account);
                Ok(tokens.access)
            }
            Err(sign_in::Refused::Dead) => {
                state.account.access_token = None;
                state.account.refresh_token = None;
                drop(state);
                self.signed_out(epoch);
                Err(Trouble::SignedOut)
            }
            Err(sign_in::Refused::Offline) => Err(Trouble::Offline),
            Err(sign_in::Refused::Limit) => Err(Trouble::Limit { until: None }),
            Err(sign_in::Refused::Other) => Err(Trouble::Broken),
        }
    }

    fn signed_out(&self, epoch: u64) {
        let mut state = self.lock();
        if state.epoch != epoch {
            return;
        }
        state.account.signed_out = true;
        self.save(&state.account);
        drop(state);
        (self.changed)();
    }

    fn ask(
        &self,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        cut: &http::Cut,
        words: Words,
    ) -> Result<Step, Trouble> {
        let grouped = self.test.is_none();
        let way = if grouped { Way::Chatgpt } else { Way::Local };
        let mut body = json!({
            "instructions": rules,
            "input": responses::input(talk, way),
            "store": false,
            "stream": true,
        });
        if let Some(sent) = responses::tools(tools, grouped) {
            body["tools"] = sent;
        }
        if let Some(base) = &self.test {
            return self.post(base, &body, None, tools, cut, words).map_err(
                |failure| match failure {
                    Failure::Trouble(trouble) => trouble,
                    Failure::Unauthorized => Trouble::SignedOut,
                    Failure::NotEligible => Trouble::NeedsBrain,
                    Failure::Model => Trouble::Broken,
                },
            );
        }
        let epoch = self.lock().epoch;
        let mut token = self.token(epoch, None)?;
        let mut again = true;
        loop {
            let result = self.model(&token, epoch, cut).and_then(|model| {
                self.check_chatgpt(&self.lock(), epoch)?;
                body["model"] = model.into();
                self.post(&self.openai.api, &body, Some(&token), tools, cut, words)
            });
            return match result {
                Ok(step) => {
                    self.availability(epoch, None);
                    Ok(step)
                }
                // What an account that was left is told says nothing about the
                // present one.
                Err(_) if !cut.is_cut() && self.lock().epoch != epoch => Err(Trouble::NeedsBrain),
                Err(Failure::Trouble(trouble)) => {
                    if !cut.is_cut()
                        && let Some(problem) = unavailable(trouble)
                    {
                        self.availability(epoch, Some(problem));
                    }
                    if let Trouble::Limit { until } = trouble {
                        let mut state = self.lock();
                        if state.epoch == epoch {
                            if until.is_some() {
                                state.account.limit =
                                    Some(usage::longer(state.account.limit, trouble));
                            } else {
                                let end = (self.usage_time)().saturating_add(15 * 60_000);
                                state.account.unknown_limit_until = Some(end);
                            }
                            self.save(&state.account);
                        }
                    }
                    Err(trouble)
                }
                Err(Failure::Unauthorized) if again => {
                    again = false;
                    token = self.token(epoch, Some(&token))?;
                    continue;
                }
                Err(Failure::Unauthorized) => {
                    self.signed_out(epoch);
                    Err(Trouble::SignedOut)
                }
                Err(Failure::NotEligible) => {
                    let mut state = self.lock();
                    if state.epoch == epoch {
                        state.not_eligible = true;
                        state.problem = None;
                        drop(state);
                        (self.changed)();
                    }
                    Err(Trouble::NeedsBrain)
                }
                Err(Failure::Model) => {
                    let mut state = self.lock();
                    if state.epoch == epoch {
                        state.model_listed = false;
                    }
                    Err(Trouble::Broken)
                }
            };
        }
    }

    fn post(
        &self,
        base: &str,
        body: &Value,
        token: Option<&str>,
        tools: &[ToolSpec],
        cut: &http::Cut,
        words: Words,
    ) -> Result<Step, Failure> {
        let url = http::Url::parse(&format!("{base}/v1/responses")).ok_or(Trouble::Broken)?;
        let body = body.to_string();
        let response = http::send(
            http::Request {
                url: &url,
                body: Some(("application/json", body.as_bytes())),
                bearer: token,
                patience: Duration::from_secs(300),
            },
            cut,
        )
        .map_err(|error| {
            if http::reached(&error) {
                Trouble::Failed
            } else {
                Trouble::Offline
            }
        })?;
        responses::step(response, tools, words, (self.usage_time)())
    }

    /// The chosen model. The list is read once after the program starts; the
    /// choice stays while the list has it.
    fn model(&self, token: &str, epoch: u64, cut: &http::Cut) -> Result<String, Failure> {
        let chosen = {
            let state = self.lock();
            self.check_chatgpt(&state, epoch)?;
            match &state.account.model {
                Some(model) if state.model_listed => return Ok(model.clone()),
                model => model.clone(),
            }
        };
        let url = http::Url::parse(&format!("{}/v1/models", self.openai.api));
        let response = http::send(
            http::Request {
                url: &url.ok_or(Trouble::Broken)?,
                body: None,
                bearer: Some(token),
                patience: Duration::from_secs(30),
            },
            cut,
        )
        .map_err(|_| Trouble::Offline)?;
        let (status, retry) = (response.status, response.retry_after);
        let list = response.json().map_err(|_| Trouble::Offline)?;
        if status != 200 {
            return Err(responses::failure(
                Some(status),
                &list["error"],
                retry,
                (self.usage_time)(),
            ));
        }
        // OpenAI's pages name no mark for a default: the server's order is kept.
        let visible: Vec<&str> = list["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["visibility"] == "list")
            .filter_map(|m| m["slug"].as_str())
            .collect();
        let model = chosen
            .filter(|c| visible.contains(&c.as_str()))
            .or_else(|| visible.first().map(|m| (*m).to_owned()))
            .ok_or(Trouble::Broken)?;
        let mut state = self.lock();
        if state.epoch == epoch {
            state.account.model = Some(model.clone());
            state.model_listed = true;
            self.save(&state.account);
        }
        Ok(model)
    }
}

/// Only a new workspace may start its count from zero.
fn load(path: &Path) -> io::Result<Quota> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Quota::default()),
        Err(error) => Err(error),
    }
}

/// Writes what is private, readable by its owner only, whole or not at all.
/// Only the owner of this computer can read what it writes.
pub(crate) fn persist(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::NotFound)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&serde_json::to_vec(value)?)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    std::fs::File::open(folder)?.sync_all()
}

fn write(path: &Path, value: &impl Serialize) {
    if let Err(error) = persist(path, value) {
        eprintln!("brain: the account could not be saved: {}", error.kind());
    }
}

/// An address for development and tests: http on this computer, and nothing else.
fn local(name: &str, text: &str) -> io::Result<String> {
    let base = text.strip_suffix('/').unwrap_or(text);
    http::Url::parse(base)
        .filter(|url| base.starts_with("http://") && url.loopback() && url.path() == "/")
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{name} must be http on 127.0.0.1 or [::1]"),
            )
        })?;
    Ok(base.to_owned())
}
