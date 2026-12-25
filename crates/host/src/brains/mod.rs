//! The way to the brain: the person's own ChatGPT account, or for development
//! and tests a program on this computer.
mod http;
mod responses;
mod sign_in;

use responses::Failure;
use sandy_core::agent::{Brain, Entry, Step, ToolSpec, Trouble};
use sandy_core::ports::Cancellation;
use sandy_core::protocol_chat::{BrainControl, BrainMaker, BrainState, SignInProblem};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::Duration;

/// Where OpenAI is. Tests stand a pretend one in its place.
#[derive(Clone, Debug)]
pub struct OpenAi {
    pub issuer: String,
    pub api: String,
}

impl Default for OpenAi {
    fn default() -> Self {
        Self {
            issuer: "https://auth.openai.com".into(),
            api: "https://api.openai.com".into(),
        }
    }
}

/// The only thing kept in the private folder.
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
    /// Sessions to end at OpenAI, as client and refresh token, until it says
    /// that it did.
    #[serde(default)]
    to_revoke: Vec<(String, String)>,
}

#[derive(Default)]
struct State {
    account: Account,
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
    openai: OpenAi,
    test: Option<String>,
    changed: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
    /// A refresh token works once, so one refresh at a time.
    refreshing: Mutex<()>,
}

pub struct Connection {
    inner: Arc<Inner>,
}

impl Connection {
    /// `folder` is a private folder for the account and nothing else. `test_url`
    /// is the value of SANDY_BRAIN_URL and stands in for the account. Anything
    /// but http on 127.0.0.1 or [::1] is an error. `changed` is called when the
    /// state moves by itself.
    pub fn open(
        folder: &Path,
        test_url: Option<&str>,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> io::Result<Self> {
        Self::open_with(folder, test_url, OpenAi::default(), changed)
    }

    #[doc(hidden)]
    pub fn open_with(
        folder: &Path,
        test_url: Option<&str>,
        openai: OpenAi,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> io::Result<Self> {
        let test = match test_url {
            None => None,
            Some(text) => {
                let base = text.strip_suffix('/').unwrap_or(text);
                http::Url::parse(base)
                    .filter(|url| {
                        base.starts_with("http://") && url.loopback() && url.path() == "/"
                    })
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "SANDY_BRAIN_URL must be http on 127.0.0.1 or [::1]",
                        )
                    })?;
                Some(base.to_owned())
            }
        };
        std::fs::create_dir_all(folder)?;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
        let file = folder.join("account.json");
        // A file that cannot be read counts as no account: signing in writes a
        // new one.
        let account = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Account::default(),
            Err(error) => return Err(error),
        };
        let unconfirmed = test.is_none() && !account.to_revoke.is_empty();
        let connection = Self {
            inner: Arc::new(Inner {
                file,
                openai,
                test,
                changed,
                state: Mutex::new(State {
                    account,
                    ..State::default()
                }),
                refreshing: Mutex::new(()),
            }),
        };
        if unconfirmed {
            Inner::revoke_in_background(&connection.inner);
        }
        Ok(connection)
    }

    pub fn state(&self) -> BrainState {
        if self.inner.test.is_some() {
            return BrainState::Ready {
                with: BrainMaker::Test,
            };
        }
        let state = self.inner.lock();
        let problem = state.problem;
        if let Some((address, _)) = &state.attempt {
            BrainState::SigningIn {
                address: address.clone(),
            }
        } else if state.not_eligible {
            BrainState::Missing {
                problem: Some(SignInProblem::NotAllowed),
            }
        } else if state.account.signed_out {
            BrainState::SignedOut { problem }
        } else if state.account.refresh_token.is_some() {
            BrainState::Ready {
                with: BrainMaker::Chatgpt,
            }
        } else {
            BrainState::Missing { problem }
        }
    }

    /// Starts, cancels or ends the sign-in and gives the state after it.
    pub fn control(&self, control: BrainControl) -> BrainState {
        if self.inner.test.is_none() {
            match control {
                BrainControl::SignIn => Inner::sign_in(&self.inner),
                BrainControl::Cancel => {
                    if let Some((_, cancel)) = self.inner.lock().attempt.take() {
                        cancel.store(true, Ordering::SeqCst);
                    }
                }
                BrainControl::SignOut => self.inner.sign_out(),
            }
        }
        self.state()
    }
}

impl Brain for Connection {
    fn next(
        &self,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        let grouped = self.inner.test.is_none();
        let mut body = json!({
            "instructions": rules,
            "input": responses::input(talk, grouped),
            "store": false,
            "stream": true,
        });
        if let Some(tools) = responses::tools(tools, grouped) {
            body["tools"] = tools;
        }
        // The exchange has its own thread, so that Stop is heard while it waits.
        // It goes on without us only as far as a refresh that has to be kept.
        let (inner, cut) = (self.inner.clone(), Arc::new(http::Cut::default()));
        let (sender, receiver) = mpsc::channel();
        let theirs = cut.clone();
        std::thread::spawn(move || {
            let _ = sender.send(inner.ask(body, &theirs));
        });
        loop {
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(result) => return result,
                Err(mpsc::RecvTimeoutError::Timeout) if !stop.cancelled() => {}
                Err(_) => {
                    cut.cut();
                    return Err(Trouble::Broken);
                }
            }
        }
    }

    fn ready(&self) -> bool {
        matches!(self.state(), BrainState::Ready { .. })
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Writes the account, readable by its owner only, whole or not at all.
    fn save(&self, account: &Account) {
        let write = || -> io::Result<()> {
            let folder = self.file.parent().ok_or(io::ErrorKind::NotFound)?;
            let mut file = tempfile::NamedTempFile::new_in(folder)?;
            file.write_all(&serde_json::to_vec(account)?)?;
            file.as_file().sync_all()?;
            file.persist(&self.file)?;
            std::fs::File::open(folder)?.sync_all()
        };
        if let Err(error) = write() {
            eprintln!("brain: the account could not be saved: {}", error.kind());
        }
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
        let session = account.client_id.clone().zip(token);
        let ends = session.is_some();
        account.to_revoke.extend(session);
        // Saved with the token still named, so that the end of the session is
        // not forgotten when the program ends now.
        self.save(account);
        drop(state);
        if ends {
            Self::revoke_in_background(self);
        }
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

    /// The token to send, refreshed when it is about to end or when `rejected`
    /// is the one in use.
    fn token(&self, rejected: Option<&str>) -> Result<String, Trouble> {
        let _one = self.refreshing.lock().unwrap();
        let (epoch, client, refresh) = {
            let state = self.lock();
            let account = &state.account;
            if account.signed_out {
                return Err(Trouble::SignedOut);
            }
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
            (state.epoch, client.clone(), refresh.clone())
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

    fn ask(&self, mut body: Value, cut: &http::Cut) -> Result<Step, Trouble> {
        if let Some(base) = &self.test {
            return self
                .post(base, &body, None, cut)
                .map_err(|failure| match failure {
                    Failure::Trouble(trouble) => trouble,
                    Failure::Unauthorized => Trouble::SignedOut,
                    Failure::NotEligible => Trouble::NeedsBrain,
                    Failure::Model => Trouble::Broken,
                });
        }
        let epoch = {
            let state = self.lock();
            if state.not_eligible {
                return Err(Trouble::NeedsBrain);
            }
            state.epoch
        };
        let mut token = self.token(None)?;
        let mut again = true;
        loop {
            let result = self.model(&token, epoch, cut).and_then(|model| {
                body["model"] = model.into();
                self.post(&self.openai.api, &body, Some(&token), cut)
            });
            return match result {
                Ok(step) => Ok(step),
                Err(Failure::Trouble(trouble)) => Err(trouble),
                Err(Failure::Unauthorized) if again => {
                    again = false;
                    token = self.token(Some(&token))?;
                    continue;
                }
                Err(Failure::Unauthorized) => {
                    self.signed_out(epoch);
                    Err(Trouble::SignedOut)
                }
                Err(Failure::NotEligible) => {
                    let mut state = self.lock();
                    // A late word about an account that was left says nothing
                    // about the present one.
                    if state.epoch == epoch {
                        state.not_eligible = true;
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
        cut: &http::Cut,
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
        .map_err(|_| Trouble::Offline)?;
        responses::step(response)
    }

    /// The chosen model. The list is read once after the program starts; the
    /// choice stays while the list has it.
    fn model(&self, token: &str, epoch: u64, cut: &http::Cut) -> Result<String, Failure> {
        let chosen = {
            let state = self.lock();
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
            return Err(responses::failure(Some(status), &list["error"], retry));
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
