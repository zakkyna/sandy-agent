//! Free models through OpenRouter, as its pages describe it: the person says yes
//! in the browser, the browser comes back to a port on this computer with a code,
//! and the code is changed for a key. No secret is shipped.
use super::http::{self, Cut, Request, Response, Url};
use super::responses::{self, End, Way, now_ms};
use super::sign_in;
use sandy_core::agent::{Entry, Outcome, Step, ToolSpec, Trouble, Usage};
use sandy_core::ports::UnixMillis;
use sandy_core::protocol_chat::{FreeSteps, Promise, SignInProblem, WayFacts};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const BASE: &str = "https://openrouter.ai";
const PATH: &str = "/callback";

/// A free model and the one company that may run it: what the person is told
/// and what every request asks for both come from here.
#[derive(Clone, Copy)]
pub struct Free {
    pub model: &'static str,
    /// The company's name as the person is told it.
    pub company: &'static str,
    /// Its name in a request.
    pub slug: &'static str,
    pub pictures: bool,
    /// The days OpenRouter lists it as keeping what is sent, and whether it is
    /// listed as training on it (read on 25 December 2026).
    pub days_kept: u16,
    pub trains: bool,
}

#[rustfmt::skip]
const GLM: Free = Free { model: "z-ai/glm-5.3:free", company: "Decart", slug: "decart", pictures: false, days_kept: 0, trains: false };
#[rustfmt::skip]
const GEMMA: Free = Free { model: "google/gemma-4-31b-it:free", company: "Google", slug: "google-ai-studio", pictures: true, days_kept: 55, trains: false };
/// Quicker than the other of Google, and smaller. The same company runs it and
/// keeps what is sent as long.
const GEMMA_SMALL: Free = Free {
    model: "google/gemma-4-26b-a4b-it:free",
    ..GEMMA
};
#[rustfmt::skip]
const FLINT: Free = Free { model: "recursive/flint-v1.1:free", company: "Recursive", slug: "recursive", pictures: false, days_kept: 30, trains: false };

/// The free models Sandy asks, in this order. A person's yes covers the
/// companies named here and in [`QUICK`], and no request goes to another.
pub const MODELS: &[Free] = &[GLM, GEMMA, FLINT];
/// The same for a quick request.
pub const QUICK: &[Free] = &[GEMMA_SMALL, GEMMA, GLM, FLINT];

/// About how many small jobs OpenRouter's free requests of a day are enough for.
const JOBS_A_DAY: u32 = 7;

/// The most requests one step may cost.
pub const AT_MOST: u32 = 3;

/// The longest silence of a model that has not begun and that another can stand
/// in for, and of any other.
pub const SILENCE: (Duration, Duration) = (Duration::from_secs(60), Duration::from_secs(300));

/// What a model that cannot see is told in the place of the pictures.
const NOT_SHOWN: &str = "(The picture could not be shown to you: no model that sees pictures answered. Go on with the text above, and tell the person what you could not check.)";

pub fn facts(models: &[Free]) -> WayFacts {
    let none = |never: bool| {
        if never {
            Promise::No
        } else {
            Promise::Unstated
        }
    };
    let mut readers: Vec<String> = Vec::new();
    for company in models.iter().map(|m| m.company) {
        if !readers.iter().any(|reader| reader == company) {
            readers.push(company.to_owned());
        }
    }
    WayFacts {
        readers,
        kept: none(models.iter().all(|m| m.days_kept == 0)),
        // Every request also refuses companies that collect what is sent.
        learned: none(models.iter().all(|m| !m.trains)),
        jobs_a_day: Some(JOBS_A_DAY),
        kept_days: models
            .iter()
            .map(|m| m.days_kept)
            .max()
            .filter(|days| *days > 0),
        sees_pictures: Some(models.iter().any(|m| m.pictures)),
    }
}

/// What one sign-in attempt holds until the browser comes back.
pub struct Attempt {
    /// Both addresses that the name localhost may stand for.
    listeners: Vec<TcpListener>,
    state: String,
    verifier: String,
    pub address: String,
}

/// Where the browser comes back to at `localhost`.
pub(crate) fn listen() -> io::Result<(Vec<TcpListener>, u16)> {
    let mut last = io::Error::from(io::ErrorKind::AddrInUse);
    for _ in 0..20 {
        let four = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = four.local_addr()?.port();
        let mut both = vec![four];
        match TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
            Ok(six) => both.push(six),
            // Another program holds the port there and would get the code.
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
                last = error;
                continue;
            }
            // A computer without ::1.
            Err(_) => {}
        }
        for listener in &both {
            listener.set_nonblocking(true)?;
        }
        return Ok((both, port));
    }
    Err(last)
}

pub fn begin(base: &str) -> io::Result<Attempt> {
    let (listeners, port) = listen()?;
    let state = sign_in::base64url(&sign_in::random::<32>()?);
    let verifier = sign_in::base64url(&sign_in::random::<32>()?);
    let challenge = sign_in::base64url(&Sha256::digest(verifier.as_bytes()));
    let back = format!("http://localhost:{port}{PATH}");
    let query = sign_in::form(&[
        ("callback_url", &back),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("state", &state),
        ("key_label", "Sandy"),
    ]);
    Ok(Attempt {
        listeners,
        state,
        verifier,
        address: format!("{base}/auth?{query}"),
    })
}

/// Waits for the browser and gives the key. None when the attempt was cancelled.
pub fn finish(
    attempt: Attempt,
    base: &str,
    cancelled: &AtomicBool,
) -> Option<Result<String, SignInProblem>> {
    let deadline = Instant::now() + sign_in::WAIT;
    while !cancelled.load(Ordering::SeqCst) {
        if Instant::now() > deadline {
            return Some(Err(SignInProblem::TimedOut));
        }
        let Some(mut stream) = attempt
            .listeners
            .iter()
            .find_map(|listener| listener.accept().ok())
            .map(|(stream, _)| stream)
        else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        // A refusal comes back without the state. A code never counts without it.
        let query = sign_in::callback(&mut stream, PATH).filter(|query| {
            match sign_in::value(query, "state") {
                Some(state) => state == attempt.state,
                None => sign_in::value(query, "error").is_some(),
            }
        });
        let Some(query) = query else {
            let _ = sign_in::reply(&mut stream, "404 Not Found", "");
            continue;
        };
        let result = match (
            sign_in::value(&query, "error"),
            sign_in::value(&query, "code"),
        ) {
            (Some("access_denied"), _) => Err(SignInProblem::Declined),
            (None, Some(code)) => exchange(base, code, &attempt.verifier),
            _ => Err(SignInProblem::Failed),
        };
        sign_in::say_how_it_went(&mut stream, result.is_ok());
        return Some(result);
    }
    None
}

fn send(
    base: &str,
    path: &str,
    body: Option<&Value>,
    key: Option<&str>,
    patience: u64,
    cut: &Cut,
) -> io::Result<Response> {
    let url = Url::parse(&format!("{base}{path}")).ok_or(io::ErrorKind::InvalidInput)?;
    let body = body.map(Value::to_string);
    http::send(
        Request {
            url: &url,
            body: body.as_deref().map(|b| ("application/json", b.as_bytes())),
            bearer: key,
            patience: Duration::from_secs(patience),
        },
        cut,
    )
}

fn exchange(base: &str, code: &str, verifier: &str) -> Result<String, SignInProblem> {
    let body = json!({"code":code,"code_verifier":verifier,"code_challenge_method":"S256"});
    let response = send(
        base,
        "/api/v1/auth/keys",
        Some(&body),
        None,
        20,
        &Cut::default(),
    )
    .map_err(|_| SignInProblem::Offline)?;
    let status = response.status;
    let reply = response.json().map_err(|_| SignInProblem::Offline)?;
    let key = reply["key"].as_str().filter(|key| !key.is_empty());
    match key {
        Some(key) if status == 200 => Ok(key.to_owned()),
        _ => {
            eprintln!("brain: sign-in code refused, status {status}");
            Err(SignInProblem::Failed)
        }
    }
}

/// Only the Free plan rules out automatic top-ups and provider-billed keys.
/// Check today's charges as well, not the historical spend of an old key.
/// https://openrouter.ai/pricing and https://openrouter.ai/docs/api_reference/limits
pub fn count(base: &str, key: &str, cut: &Cut) -> Result<FreeSteps, Trouble> {
    let Ok(response) = send(base, "/api/v1/key", None, Some(key), 20, cut) else {
        return Err(Trouble::Offline);
    };
    match response.status {
        401 => Err(Trouble::SignedOut),
        200 => {
            let reply = response.json().map_err(|_| Trouble::Offline)?;
            let data = &reply["data"];
            // A paid account may omit the daily free count altogether.
            if data["is_free_tier"] != true
                || data["usage_daily"].as_f64() != Some(0.0)
                || data["byok_usage_daily"].as_f64() != Some(0.0)
            {
                return Err(Trouble::BillingUnknown);
            }
            let today = &data["free_model_daily_requests"];
            let (Some(used), Some(remaining), Some(limit)) = (
                today["used"].as_u64(),
                today["remaining"].as_u64(),
                today["limit"].as_u64(),
            ) else {
                return Err(Trouble::Offline);
            };
            let left = remaining.min(limit.saturating_sub(used));
            // Only a coherent, positive raw report confirms a daily total.
            let confirmed =
                (limit > 0 && remaining == left && used.checked_add(remaining) == Some(limit))
                    .then_some(limit);
            Ok(FreeSteps {
                used,
                left,
                limit: confirmed,
            })
        }
        _ => Err(Trouble::Offline),
    }
}

/// The ids of the public list of models.
pub fn listed(base: &str, cut: &Cut) -> Result<Vec<String>, Trouble> {
    let response =
        send(base, "/api/v1/models", None, None, 30, cut).map_err(|_| Trouble::Offline)?;
    if response.status != 200 {
        return Err(Trouble::Offline);
    }
    // The list of every model is longer than other replies.
    let mut bytes = Vec::new();
    io::Read::read_to_end(&mut io::Read::take(response.body, 16 << 20), &mut bytes)
        .map_err(|_| Trouble::Offline)?;
    let list: Value = serde_json::from_slice(&bytes).map_err(|_| Trouble::Offline)?;
    Ok(list["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| model["id"].as_str().map(str::to_owned))
        .collect())
}

pub fn pictures(talk: &[Entry]) -> bool {
    talk.iter().any(|entry| {
        matches!(entry, Entry::Outcome { outcome: Outcome::Done { pictures, .. }, .. } if !pictures.is_empty())
    })
}

/// What the pictures of a talk are, so that a refusal of them is not taken for
/// one of others.
pub fn digest(talk: &[Entry]) -> [u8; 32] {
    let mut all = Sha256::new();
    for entry in talk {
        if let Entry::Outcome {
            outcome: Outcome::Done { pictures, .. },
            ..
        } = entry
        {
            for picture in pictures {
                all.update(Sha256::digest(&picture.bytes));
            }
        }
    }
    all.finalize().into()
}

/// The models to ask, of those the list still names, the best first: when there
/// are pictures, those that see them before those that do not.
pub fn fit(models: &'static [Free], talk: &[Entry], listed: &[String]) -> Vec<&'static Free> {
    let needed = pictures(talk);
    let mut models: Vec<&Free> = models
        .iter()
        .filter(|m| m.model.ends_with(":free") && !m.trains)
        .filter(|m| listed.iter().any(|l| l == m.model))
        .collect();
    models.sort_by_key(|m| needed && !m.pictures);
    models
}

/// The talk with a note in the place of every picture.
fn without_pictures(talk: &[Entry]) -> Vec<Entry> {
    let mut talk = talk.to_vec();
    for entry in &mut talk {
        if let Entry::Outcome {
            outcome: Outcome::Done { text, pictures, .. },
            ..
        } = entry
            && !pictures.is_empty()
        {
            pictures.clear();
            text.push('\n');
            text.push_str(NOT_SHOWN);
        }
    }
    talk
}

/// What a model was found to do with a picture.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sight {
    /// It takes one only after the outcome, as the person's.
    Apart,
    /// It refused the request with these pictures in it.
    Refused,
}

/// Why a free model gave no step.
pub enum No {
    /// Its company has no room for it, for this long when it says.
    Busy(Option<u64>),
    /// The model was reached and no whole step came of it.
    Failed,
    /// The model is not to be had.
    Gone,
    /// Nothing of its answer came for too long. `early`: another was to stand in
    /// for it, or it would have been waited for longer.
    Silent { early: bool },
    /// Another model does not help.
    Trouble(Trouble),
    /// The key is not taken any more.
    Key,
    /// A price was reported.
    Charged,
    /// The request was not put right for this model.
    Shape,
    /// This step has cost as many requests as it may.
    Spent,
}

/// When OpenRouter's day ends: at midnight UTC.
fn tomorrow() -> Option<UnixMillis> {
    const DAY: u64 = 86_400_000;
    Some(UnixMillis((now_ms() / DAY + 1) * DAY))
}

/// What a refusal stands for. `error` is the error object or the failed event.
fn refusal(
    status: Option<u16>,
    error: &Value,
    retry: Option<u64>,
    reset: Option<u64>,
    used_up: impl FnOnce() -> Result<bool, Trouble>,
) -> No {
    let metadata = &error["metadata"];
    // A plain error event, or a failed answer, may say no more than a code.
    let kind = metadata["error_type"]
        .as_str()
        .or(error["error_type"].as_str())
        .or(error["code"].as_str())
        .or(error["error"]["code"].as_str())
        .unwrap_or_default();
    let logged: String = kind
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(64)
        .collect();
    eprintln!("brain: request failed, status {status:?}, type {logged}");
    let retry = metadata["retry_after_seconds"].as_u64().or(retry);
    match (kind, status) {
        _ if metadata["limit_source"] == "upstream_provider_shared_pool" => No::Busy(retry),
        ("provider_overloaded" | "provider_unavailable", _) => No::Busy(retry),
        (
            "context_length_exceeded"
            | "max_tokens_exceeded"
            | "token_limit_exceeded"
            | "string_too_long",
            _,
        )
        | (_, Some(413)) => No::Trouble(Trouble::TooLong),
        ("authentication", _) | (_, Some(401)) => No::Key,
        ("payment_required", _) | (_, Some(402)) => No::Trouble(Trouble::NoCredit),
        ("permission_denied" | "content_policy_violation" | "refusal", _) | (_, Some(403)) => {
            No::Trouble(Trouble::Blocked)
        }
        // A cap of the person says when it ends, or has used up the day. A
        // company's limit does neither.
        ("rate_limit_exceeded", _) | (_, Some(429)) => match reset {
            // A cap of a minute ends soon; the day's cap does not.
            Some(at) if at > now_ms().saturating_add(120_000) => No::Trouble(Trouble::Limit {
                until: Some(UnixMillis(at)),
            }),
            Some(at) => No::Trouble(Trouble::MinuteLimit {
                until: Some(UnixMillis(at)),
            }),
            None => match used_up() {
                Ok(true) => No::Trouble(Trouble::Limit { until: tomorrow() }),
                Ok(false) => No::Busy(retry),
                Err(Trouble::SignedOut) => No::Key,
                Err(trouble) => No::Trouble(trouble),
            },
        },
        ("not_found", _) | (_, Some(404 | 410)) => No::Gone,
        (_, Some(503)) => No::Busy(retry),
        // "unmapped" says nothing by itself: with a status that refuses the
        // request, the status counts.
        ("server" | "server_error" | "timeout", _)
        | ("unmapped", None)
        | (_, Some(408 | 500..)) => No::Failed,
        (_, Some(400 | 422)) => No::Shape,
        _ => No::Trouble(Trouble::Broken),
    }
}

/// What one request is made of.
pub struct Asked<'a> {
    pub base: &'a str,
    pub key: &'a str,
    pub rules: &'a str,
    pub talk: &'a [Entry],
    pub tools: &'a [ToolSpec],
    /// The requests this step has cost so far.
    pub requests: Cell<u32>,
    /// Tokens reported by all attempts, including abandoned answers.
    pub used: Cell<Usage>,
    /// [`SILENCE`], or what a test put in its place.
    pub silence: (Duration, Duration),
    /// Whether another model can do the job when the one asked now is left.
    pub spare: Cell<bool>,
    /// Whether the person is still connected with this key.
    pub connected: &'a dyn Fn() -> bool,
    pub reserve: &'a dyn Fn() -> Result<(), No>,
    pub words: responses::Words<'a>,
}

impl Asked<'_> {
    /// One step from a free model. No price is allowed.
    /// `seen` is what the model did with a picture before; what is returned with
    /// the step is what it did now.
    pub fn step(
        &self,
        free: &Free,
        seen: Option<Sight>,
        cut: &Cut,
    ) -> Result<(Step, Option<Sight>), No> {
        let plain = |step| (step, None);
        if !pictures(self.talk) {
            return self.post(free, self.talk, false, cut).map(plain);
        }
        if !free.pictures {
            let talk = without_pictures(self.talk);
            return self.post(free, &talk, false, cut).map(plain);
        }
        match seen {
            Some(Sight::Refused) => return Err(No::Shape),
            Some(Sight::Apart) => {}
            None => match self.post(free, self.talk, false, cut) {
                // Some companies take no picture inside the outcome of a tool.
                Err(No::Shape) => {}
                other => return other.map(plain),
            },
        }
        self.post(free, self.talk, true, cut)
            .map(|step| (step, Some(Sight::Apart)))
    }

    fn post(&self, free: &Free, talk: &[Entry], apart: bool, cut: &Cut) -> Result<Step, No> {
        if self.requests.get() == AT_MOST {
            return Err(No::Spent);
        }
        if !(self.connected)() {
            return Err(No::Trouble(Trouble::NeedsBrain));
        }
        (self.reserve)()?;
        self.requests.set(self.requests.get() + 1);
        let model = free.model;
        // The cap on tokens alone does not cap per-request or image prices.
        // https://openrouter.ai/docs/guides/routing/provider-selection
        let mut provider = json!({"max_price":{"prompt":0,"completion":0,"image":0,"request":0},
            "allow_fallbacks":false,
            "data_collection":"deny","only":[free.slug]});
        if free.days_kept == 0 {
            provider["zdr"] = true.into();
        }
        let way = Way::Openrouter { model, apart };
        let mut body = json!({
            "model": model,
            "instructions": self.rules,
            "input": responses::input(talk, way),
            "store": false,
            "stream": true,
            "provider": provider,
        });
        if let Some(tools) = responses::tools(self.tools, false) {
            body["tools"] = tools;
        }
        // A model is left early only when there is someone to ask instead.
        let (next, last) = self.silence;
        let spare = self.spare.get() && self.requests.get() < AT_MOST;
        let silence = http::Silence::new(if spare { next } else { last }, last);
        let silent = || No::Silent {
            early: silence.early(),
        };
        let url = Url::parse(&format!("{}/api/v1/responses", self.base))
            .ok_or(No::Trouble(Trouble::Offline))?;
        let body = body.to_string();
        let request = Request {
            url: &url,
            body: Some(("application/json", body.as_bytes())),
            bearer: Some(self.key),
            patience: last,
        };
        let response = http::send_watched(request, &silence, cut).map_err(|error| {
            if !http::reached(&error) {
                No::Trouble(Trouble::Offline)
            } else if silence.over() {
                silent()
            } else {
                No::Failed
            }
        })?;
        let (status, retry, reset) = (response.status, response.retry_after, response.reset);
        let used_up = || count(self.base, self.key, cut).map(|c| c.left == 0);
        let ends = ["response.completed", "response.done"];
        let end = responses::answer(response, &ends, &|| silence.heard(), self.words);
        if let End::Done(_, body) | End::Failed(body) | End::Refused(body) = &end {
            let prior = self.used.get();
            let report = responses::usage(body);
            self.used.set(Usage {
                input: prior
                    .input
                    .saturating_add(report.input)
                    .min(i64::MAX as u64),
                output: prior
                    .output
                    .saturating_add(report.output)
                    .min(i64::MAX as u64),
            });
            let cost = &body["usage"]["cost"];
            if !cost.is_null() {
                match cost.as_f64().or_else(|| cost.as_str()?.parse().ok()) {
                    Some(0.0) => {}
                    Some(c) if c > 0.0 => return Err(No::Charged),
                    _ => return Err(No::Trouble(Trouble::Broken)),
                }
            }
        }
        match end {
            End::Done(items, response) => {
                match response["status"].as_str() {
                    Some("failed") => Err(refusal(None, &response, None, None, used_up)),
                    _ => {
                        let mut step =
                            responses::whole(items, &response, self.tools).map_err(|failure| {
                                match failure {
                                    responses::Failure::Trouble(Trouble::Blocked) => {
                                        No::Trouble(Trouble::Blocked)
                                    }
                                    _ => No::Failed,
                                }
                            })?;
                        let cut = step.cut;
                        step.keep = match step.keep {
                            Some(items) => {
                                let items: Value = serde_json::from_str(&items).unwrap_or_default();
                                Some(json!({"model":model,"items":items}).to_string())
                            }
                            // Which model it was, so that it goes on.
                            None => cut.then(|| json!({"model":model}).to_string()),
                        };
                        Ok(step)
                    }
                }
            }
            End::Refused(body) => Err(refusal(Some(status), &body["error"], retry, reset, used_up)),
            End::Failed(event) => Err(refusal(None, &event, None, None, used_up)),
            End::Lost(Trouble::Failed) if silence.over() => Err(silent()),
            End::Lost(Trouble::Failed) => Err(No::Failed),
            End::Lost(trouble) => Err(No::Trouble(trouble)),
        }
    }
}
