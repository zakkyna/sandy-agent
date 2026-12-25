//! Free models through OpenRouter, as its pages describe it: the person says yes
//! in the browser, the browser comes back to a port on this computer with a code,
//! and the code is changed for a key. No secret is shipped.
use super::http::{self, Cut, Request, Response, Url};
use super::responses::{self, End, Way, now_ms};
use super::sign_in;
use sandy_core::agent::{Entry, Outcome, Step, ToolSpec, Trouble};
use sandy_core::ports::UnixMillis;
use sandy_core::protocol_chat::{FreeSteps, SignInProblem};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const BASE: &str = "https://openrouter.ai";
const PATH: &str = "/callback";

/// The free models Sandy asks, in this order, and whether they take pictures.
const MODELS: [(&str, bool); 2] = [
    ("z-ai/glm-5.3:free", false),
    ("particle-ai/particle-1:free", true),
];

/// What one sign-in attempt holds until the browser comes back.
pub struct Attempt {
    /// Both addresses that the name localhost may stand for.
    listeners: Vec<TcpListener>,
    state: String,
    verifier: String,
    pub address: String,
}

fn listen() -> io::Result<(Vec<TcpListener>, u16)> {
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

/// The free requests of today. None when OpenRouter does not say; Err when it
/// does not take the key.
pub fn count(base: &str, key: &str, cut: &Cut) -> Result<Option<FreeSteps>, ()> {
    let Ok(response) = send(base, "/api/v1/key", None, Some(key), 20, cut) else {
        return Ok(None);
    };
    match response.status {
        401 => Err(()),
        200 => {
            let reply = response.json().unwrap_or_default();
            let today = &reply["data"]["free_model_daily_requests"];
            Ok(today["used"]
                .as_u64()
                .zip(today["remaining"].as_u64())
                .map(|(used, left)| FreeSteps { used, left }))
        }
        _ => Ok(None),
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

fn pictures(talk: &[Entry]) -> bool {
    talk.iter().any(|entry| {
        matches!(entry, Entry::Outcome { outcome: Outcome::Done { pictures, .. }, .. } if !pictures.is_empty())
    })
}

/// The models that can take this talk, of those the list still names.
pub fn fit(talk: &[Entry], listed: &[String]) -> Vec<&'static str> {
    let needed = pictures(talk);
    MODELS
        .iter()
        .filter(|(id, takes)| (*takes || !needed) && listed.iter().any(|l| l == id))
        .map(|(id, _)| *id)
        .collect()
}

/// Why a free model gave no step.
pub enum No {
    /// Another model may do.
    Next(Trouble),
    Trouble(Trouble),
    /// The key is not taken any more.
    Key,
    /// A price was reported.
    Charged,
    /// The request was not put right for this model.
    Shape,
}

fn soon(seconds: Option<u64>) -> Option<UnixMillis> {
    let wait = seconds.unwrap_or(60).saturating_mul(1000);
    Some(UnixMillis(now_ms().saturating_add(wait)))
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
    used_up: impl FnOnce() -> bool,
) -> No {
    let metadata = &error["metadata"];
    let kind = metadata["error_type"]
        .as_str()
        .or(error["error_type"].as_str())
        .unwrap_or_default();
    let logged: String = kind
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(64)
        .collect();
    eprintln!("brain: request failed, status {status:?}, type {logged}");
    let retry = metadata["retry_after_seconds"].as_u64().or(retry);
    let busy = || No::Next(Trouble::Busy { until: soon(retry) });
    match (kind, status) {
        _ if metadata["limit_source"] == "upstream_provider_shared_pool" => busy(),
        ("provider_overloaded" | "provider_unavailable", _) => busy(),
        ("context_length_exceeded", _) | (_, Some(413)) => No::Trouble(Trouble::TooLong),
        ("authentication", _) | (_, Some(401)) => No::Key,
        ("payment_required", _) | (_, Some(402)) => No::Trouble(Trouble::NoCredit),
        ("permission_denied", _) | (_, Some(403)) => No::Trouble(Trouble::Blocked),
        ("rate_limit_exceeded", _) | (_, Some(429)) => No::Trouble(match reset {
            // A cap of a minute ends soon; the day's cap does not.
            Some(at) if at > now_ms().saturating_add(120_000) => Trouble::Limit {
                until: Some(UnixMillis(at)),
            },
            Some(at) => Trouble::MinuteLimit {
                until: Some(UnixMillis(at)),
            },
            None if used_up() => Trouble::Limit { until: tomorrow() },
            None => Trouble::MinuteLimit { until: soon(retry) },
        }),
        // Under Sandy's rules no company takes it: that does not pass by itself.
        ("not_found", _) | (_, Some(404)) => No::Next(Trouble::NoModel { until: None }),
        (_, Some(503)) => No::Next(Trouble::NoModel { until: soon(retry) }),
        ("server", _) | (_, Some(408 | 500..)) => No::Trouble(Trouble::Offline),
        (_, Some(400)) => No::Shape,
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
}

impl Asked<'_> {
    /// One step from `model`. Only free models are named, and no price is allowed.
    pub fn step(&self, model: &str, cut: &Cut) -> Result<Step, No> {
        match self.post(model, false, cut) {
            // Some companies take no picture inside the outcome of a tool.
            Err(No::Shape) if pictures(self.talk) => self.post(model, true, cut),
            other => other,
        }
    }

    fn post(&self, model: &str, apart: bool, cut: &Cut) -> Result<Step, No> {
        let way = Way::Openrouter { model, apart };
        let mut body = json!({
            "model": model,
            "instructions": self.rules,
            "input": responses::input(self.talk, way),
            "store": false,
            "stream": true,
            "provider": {"max_price":{"prompt":0,"completion":0},"data_collection":"deny"},
        });
        if let Some(tools) = responses::tools(self.tools, false) {
            body["tools"] = tools;
        }
        let response = send(
            self.base,
            "/api/v1/responses",
            Some(&body),
            Some(self.key),
            300,
            cut,
        )
        .map_err(|_| No::Trouble(Trouble::Offline))?;
        let (status, retry, reset) = (response.status, response.retry_after, response.reset);
        let used_up = || matches!(count(self.base, self.key, cut), Ok(Some(c)) if c.left == 0);
        match responses::answer(response, &["response.completed", "response.done"]) {
            End::Done(items, response) => {
                if response["usage"]["cost"].as_f64().is_some_and(|c| c > 0.0) {
                    return Err(No::Charged);
                }
                match response["status"].as_str() {
                    Some("failed") => Err(refusal(None, &response, None, None, used_up)),
                    Some("incomplete") => Err(No::Trouble(Trouble::Broken)),
                    _ => {
                        let used = responses::usage(&response);
                        let mut step = responses::read(items, used)
                            .map_err(|_| No::Trouble(Trouble::Broken))?;
                        step.keep = step.keep.map(|items| {
                            let items: Value = serde_json::from_str(&items).unwrap_or_default();
                            json!({"model":model,"items":items}).to_string()
                        });
                        Ok(step)
                    }
                }
            }
            End::Refused(body) => Err(refusal(Some(status), &body["error"], retry, reset, used_up)),
            End::Failed(event) => Err(refusal(None, &event, None, None, used_up)),
            End::Lost(trouble) => Err(No::Trouble(trouble)),
        }
    }
}
