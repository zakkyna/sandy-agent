//! "Sign in with ChatGPT" for a locally run open-source app, as OpenAI's pages
//! describe it: the app registers at the first sign-in, the browser comes back
//! to a port on this computer, and no secret is shipped.
use super::http::{self, Cut, Request, Response, Url};
use crate::workspace::{base64, decode_base64};
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use sandy_core::protocol_chat::SignInProblem;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{self, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const NEW_CLIENT: &str = "dynamic_agent_client";
const PLAN: &str = "chatgpt.tokens.use.direct";
const SCOPE: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const RESOURCE: &str = "https://api.openai.com/v1";
const PATH: &str = "/auth/callback";
pub(crate) const WAIT: Duration = Duration::from_secs(10 * 60);

/// What one sign-in attempt holds until the browser comes back.
pub struct Attempt {
    listener: TcpListener,
    redirect: String,
    state: String,
    nonce: String,
    verifier: String,
    /// The client of an earlier sign-in, and who it belongs to once that is
    /// verified.
    pub known: Option<(String, Option<String>)>,
    pub address: String,
}

pub struct Tokens {
    pub access: String,
    pub refresh: String,
    /// Seconds since 1970.
    pub expires_at: u64,
}

pub struct SignedIn {
    pub client_id: String,
    pub subject: String,
    pub tokens: Tokens,
}

pub struct Failed {
    pub problem: SignInProblem,
    /// The client that was registered before the person said no to the plan.
    pub without_plan: Option<String>,
    /// A session that was opened and is not kept: its client and refresh token.
    pub dropped: Option<(String, String)>,
}

impl From<SignInProblem> for Failed {
    fn from(problem: SignInProblem) -> Self {
        Self {
            problem,
            without_plan: None,
            dropped: None,
        }
    }
}

pub fn now() -> u64 {
    super::responses::now_ms() / 1000
}

pub(crate) fn base64url(bytes: &[u8]) -> String {
    base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

fn decode_base64url(text: &str) -> Option<Vec<u8>> {
    if text.contains(['+', '/', '=']) {
        return None;
    }
    let mut text = text.replace('-', "+").replace('_', "/");
    while !text.len().is_multiple_of(4) {
        text.push('=');
    }
    decode_base64(&text)
}

pub(crate) fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes)
}

/// A name for this installation that says nothing about its owner.
pub fn host_id() -> io::Result<String> {
    let mut b = random::<16>()?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!(
        "urn:uuid:{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

pub(crate) fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn decode(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'+' => b' ',
            b'%' => {
                let hex = [bytes.next().unwrap_or(0), bytes.next().unwrap_or(0)];
                std::str::from_utf8(&hex)
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                    .unwrap_or(b'%')
            }
            other => other,
        });
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{key}={}", encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// One request to the issuer. Its answer is read whole.
fn ask(address: &str, body: Option<&str>) -> io::Result<(u16, Value)> {
    let url = Url::parse(address).ok_or(io::ErrorKind::InvalidInput)?;
    let response: Response = http::send(
        Request {
            url: &url,
            body: body.map(|b| ("application/x-www-form-urlencoded", b.as_bytes())),
            bearer: None,
            patience: Duration::from_secs(20),
        },
        &Cut::default(),
    )?;
    Ok((response.status, response.json()?))
}

fn token_address(issuer: &str) -> String {
    format!("{issuer}/api/accounts/oauth/token")
}

/// Starts to listen and makes the address for the browser.
pub fn begin(
    issuer: &str,
    host_id: &str,
    known: Option<(String, Option<String>)>,
    ask_consent: bool,
) -> io::Result<Attempt> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let redirect = format!("http://127.0.0.1:{}{PATH}", listener.local_addr()?.port());
    let state = base64url(&random::<32>()?);
    let nonce = base64url(&random::<32>()?);
    let verifier = base64url(&random::<32>()?);
    let challenge = base64url(&Sha256::digest(verifier.as_bytes()));
    let mut query = vec![
        ("client_id", known.as_ref().map_or(NEW_CLIENT, |k| &k.0)),
        ("ext_agent_host_id", host_id),
        ("response_type", "code"),
        ("redirect_uri", &redirect),
        ("scope", SCOPE),
        ("resource", RESOURCE),
        ("state", &state),
        ("nonce", &nonce),
        ("code_challenge_method", "S256"),
        ("code_challenge", &challenge),
    ];
    if known.is_none() {
        query.push(("agent_name_hint", "Sandy"));
    } else if ask_consent {
        query.push(("prompt", "consent"));
    }
    let address = format!("{issuer}/api/accounts/authorize?{}", form(&query));
    Ok(Attempt {
        listener,
        redirect,
        state,
        nonce,
        verifier,
        known,
        address,
    })
}

/// Waits for the browser. None when the attempt was cancelled.
pub fn finish(
    attempt: &Attempt,
    issuer: &str,
    cancelled: &AtomicBool,
) -> Option<Result<SignedIn, Failed>> {
    let deadline = Instant::now() + WAIT;
    while !cancelled.load(Ordering::SeqCst) {
        if Instant::now() > deadline {
            return Some(Err(SignInProblem::TimedOut.into()));
        }
        let Ok((mut stream, _)) = attempt.listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        // Anything but the answer to this attempt is turned away, and the wait
        // goes on.
        let Some(query) = callback(&mut stream, PATH)
            .filter(|query| value(query, "state") == Some(&attempt.state))
        else {
            let _ = reply(&mut stream, "404 Not Found", "");
            continue;
        };
        let result = exchange(attempt, issuer, &query);
        say_how_it_went(&mut stream, result.is_ok());
        return Some(result);
    }
    None
}

/// The page the browser is left with.
pub(crate) fn say_how_it_went(stream: &mut TcpStream, signed_in: bool) {
    let _ = reply(
        stream,
        "200 OK",
        if signed_in {
            "Signed in. You can close this page and go back to Sandy.<br>Berhasil masuk. Tutup halaman ini dan kembali ke Sandy."
        } else {
            "Not signed in. Go back to Sandy.<br>Belum masuk. Kembali ke Sandy."
        },
    );
}

/// The query of a request for `path`, when the browser sent one.
pub(crate) fn callback(stream: &mut TcpStream, path: &str) -> Option<Vec<(String, String)>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut reader = BufReader::new(stream);
    let first = http::line(&mut reader, http::HEAD_LINE).ok()?;
    // The rest of the request is read so that closing does not reset it.
    for _ in 0..100 {
        if http::line(&mut reader, http::HEAD_LINE).ok()?.is_empty() {
            break;
        }
    }
    let target = first.strip_prefix("GET ")?.split(' ').next()?;
    let query = target.strip_prefix(path)?.strip_prefix('?')?;
    Some(
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(key, value)| (decode(key), decode(value)))
            .collect(),
    )
}

pub(crate) fn value<'a>(query: &'a [(String, String)], key: &str) -> Option<&'a str> {
    query.iter().find(|p| p.0 == key).map(|p| p.1.as_str())
}

pub(crate) fn reply(stream: &mut TcpStream, status: &str, words: &str) -> io::Result<()> {
    let page = format!("<!doctype html><meta charset=utf-8><title>Sandy</title><p>{words}");
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{page}",
        page.len()
    )
}

fn exchange(
    attempt: &Attempt,
    issuer: &str,
    query: &[(String, String)],
) -> Result<SignedIn, Failed> {
    if let Some(error) = value(query, "error") {
        return Err(if error == "access_denied" {
            SignInProblem::Declined.into()
        } else {
            SignInProblem::Failed.into()
        });
    }
    let code = value(query, "code").ok_or(SignInProblem::Failed)?;
    let given = value(query, "client_id");
    let client_id = match &attempt.known {
        None => given.filter(|id| !id.is_empty() && *id != NEW_CLIENT),
        Some((known, _)) if given.is_none_or(|id| id == known) => Some(known.as_str()),
        Some(_) => None,
    }
    .ok_or(SignInProblem::Failed)?;
    let body = form(&[
        ("grant_type", "authorization_code"),
        ("client_id", client_id),
        ("code", code),
        ("code_verifier", &attempt.verifier),
        ("redirect_uri", &attempt.redirect),
        ("resource", RESOURCE),
    ]);
    let (status, reply) =
        ask(&token_address(issuer), Some(&body)).map_err(|_| SignInProblem::Offline)?;
    if status != 200 {
        eprintln!("brain: sign-in code refused, status {status}");
        return Err(SignInProblem::Failed.into());
    }
    // From here on a session is open at OpenAI: what is not kept is ended.
    kept(attempt, issuer, client_id, &reply).map_err(|mut failed| {
        failed.dropped = reply["refresh_token"]
            .as_str()
            .map(|token| (client_id.to_owned(), token.to_owned()));
        failed
    })
}

/// The sign-in that the reply to a code stands for, when it may be kept.
fn kept(
    attempt: &Attempt,
    issuer: &str,
    client_id: &str,
    reply: &Value,
) -> Result<SignedIn, Failed> {
    let id_token = reply["id_token"].as_str().ok_or(SignInProblem::Failed)?;
    let subject = subject(issuer, client_id, &attempt.nonce, id_token)?;
    let expected = attempt.known.as_ref().and_then(|k| k.1.as_ref());
    if expected.is_some_and(|sub| *sub != subject) {
        return Err(SignInProblem::Failed.into());
    }
    let granted = reply["scope"].as_str().unwrap_or_default();
    if !granted.split(' ').any(|scope| scope == PLAN) {
        return Err(Failed {
            problem: SignInProblem::Declined,
            without_plan: Some(client_id.to_owned()),
            dropped: None,
        });
    }
    Ok(SignedIn {
        client_id: client_id.to_owned(),
        subject,
        tokens: tokens(reply).ok_or(SignInProblem::Failed)?,
    })
}

fn tokens(reply: &Value) -> Option<Tokens> {
    let text = |key: &str| reply[key].as_str().filter(|t| !t.is_empty());
    Some(Tokens {
        access: text("access_token")?.to_owned(),
        refresh: text("refresh_token")?.to_owned(),
        expires_at: now().saturating_add(reply["expires_in"].as_u64().unwrap_or(3600)),
    })
}

/// Who the ID token speaks of, once its signature and claims are right.
fn subject(
    issuer: &str,
    client_id: &str,
    nonce: &str,
    token: &str,
) -> Result<String, SignInProblem> {
    let (status, keys) = ask(&format!("{issuer}/.well-known/jwks.json"), None)
        .map_err(|_| SignInProblem::Offline)?;
    if status != 200 {
        return Err(SignInProblem::Offline);
    }
    verified(issuer, client_id, nonce, token, &keys).ok_or(SignInProblem::Failed)
}

fn verified(
    issuer: &str,
    client_id: &str,
    nonce: &str,
    token: &str,
    keys: &Value,
) -> Option<String> {
    let (signed, signature) = token.rsplit_once('.')?;
    let (head, claims) = signed.split_once('.')?;
    let json = |part| serde_json::from_slice::<Value>(&decode_base64url(part)?).ok();
    let (head, claims) = (json(head)?, json(claims)?);
    let kid = head["kid"].as_str()?;
    if head["alg"] != "RS256" {
        return None;
    }
    let key = keys["keys"]
        .as_array()?
        .iter()
        .find(|k| k["kid"] == kid && k["kty"] == "RSA")?;
    let part = |name: &str| decode_base64url(key[name].as_str()?);
    RsaPublicKeyComponents {
        n: part("n")?,
        e: part("e")?,
    }
    .verify(
        &RSA_PKCS1_2048_8192_SHA256,
        signed.as_bytes(),
        &decode_base64url(signature)?,
    )
    .ok()?;
    let audience = &claims["aud"];
    let ours = *audience == client_id
        || audience
            .as_array()
            .is_some_and(|all| all.iter().any(|a| a == client_id));
    let now = now();
    let current = claims["exp"].as_u64().is_some_and(|exp| exp + 5 > now)
        && claims["nbf"].as_u64().is_none_or(|nbf| nbf <= now + 5);
    if claims["iss"] != issuer || !ours || !current || claims["nonce"] != nonce {
        return None;
    }
    claims["sub"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub enum Refused {
    /// The token can never be used again.
    Dead,
    Offline,
    Limit,
    Other,
}

pub fn refresh(issuer: &str, client_id: &str, token: &str) -> Result<Tokens, Refused> {
    let body = form(&[
        ("grant_type", "refresh_token"),
        ("client_id", client_id),
        ("refresh_token", token),
        ("resource", RESOURCE),
    ]);
    let (status, reply) = ask(&token_address(issuer), Some(&body)).map_err(|_| Refused::Offline)?;
    if status == 200 {
        // An omitted scope retains the old grant. An explicit one replaces it.
        if let Some(scope) = reply.get("scope")
            && !scope
                .as_str()
                .is_some_and(|s| s.split(' ').any(|word| word == PLAN))
        {
            return Err(Refused::Dead);
        }
        return tokens(&reply).ok_or(Refused::Other);
    }
    let error = &reply["error"];
    let code = error
        .as_str()
        .or(error["code"].as_str())
        .or(reply["code"].as_str())
        .unwrap_or_default();
    let (dead, known) = match code {
        "invalid_grant"
        | "invalid_refresh_token"
        | "token_expired"
        | "refresh_token_expired"
        | "refresh_token_invalidated"
        | "refresh_token_reused"
        | "invalid_client" => (true, code),
        _ => (false, "other"),
    };
    eprintln!("brain: refresh refused, status {status}, code {known}");
    Err(match status {
        _ if dead => Refused::Dead,
        429 => Refused::Limit,
        500.. => Refused::Offline,
        _ => Refused::Other,
    })
}

/// Ends the session at OpenAI. It tries a few times while the network fails.
pub fn revoke(issuer: &str, client_id: &str, token: &str) -> bool {
    let body = form(&[
        ("token", token),
        ("token_type_hint", "refresh_token"),
        ("client_id", client_id),
    ]);
    for wait in [1, 4, 0] {
        let found = ask(&format!("{issuer}/.well-known/openid-configuration"), None);
        if let Ok((200, configuration)) = found {
            // The token goes to the issuer and nowhere a document may name.
            let Some(address) = configuration["revocation_endpoint"]
                .as_str()
                .filter(|a| a.starts_with(&format!("{issuer}/")))
            else {
                return false;
            };
            match ask(address, Some(&body)) {
                Ok((200, _)) => return true,
                Ok((status, _)) if status < 500 => return false,
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_secs(wait));
    }
    false
}
