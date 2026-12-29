//! Signing in to a service, as the Model Context Protocol describes it: the
//! service says who lets people in, Sandy registers there by itself, and the
//! person signs in and says yes in the browser, which comes back to a port on
//! this computer. No secret is shipped and no password passes through Sandy.
use crate::brains::http::{self, Cut, Request, Response, Url};
use crate::brains::openrouter::listen;
use crate::brains::sign_in::{WAIT, base64url, callback, form, now, random, reply, value};
use crate::brains::sign_in::{encode, say_how_it_went};
use crate::tools::web::public;
use crate::workspace::base64;
use sandy_core::protocol_chat::ServiceProblem;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const PATH: &str = "/callback";
const TIME: Duration = Duration::from_secs(20);

/// Who lets people into a service, and where.
#[derive(Clone, Debug)]
pub struct Door {
    issuer: String,
    authorize: String,
    token: String,
    register: String,
    revoke: Option<String>,
    scope: Option<String>,
    /// What the key is for, so that it opens nothing else.
    resource: String,
    /// How the token address wants to know who asks.
    proof: &'static str,
    /// It names itself in what the browser brings back.
    signs: bool,
    /// The service is a program on this computer, and so may its door be.
    here: bool,
}

/// How a service is entered.
#[derive(Clone, Debug)]
pub enum Way {
    /// It asks nobody who they are.
    Open,
    Door(Box<Door>),
}

/// What is kept of a sign-in. It never leaves the host folder.
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Key {
    /// Empty where nobody has to sign in.
    pub access: String,
    refresh: Option<String>,
    /// Seconds since 1970.
    ends: Option<u64>,
    client: Client,
    token: String,
    revoke: Option<String>,
    resource: String,
    here: bool,
}

#[derive(Clone, Default, Deserialize, Serialize)]
struct Client {
    id: String,
    secret: Option<String>,
    proof: String,
}

/// Goes to `url`. What a service names must lie on the internet, unless the
/// service itself is on this computer.
pub(super) fn go(
    url: &str,
    here: bool,
    body: Option<(&str, &[u8])>,
    bearer: Option<&str>,
    headers: &[(&str, &str)],
    patience: Duration,
    cut: &Cut,
) -> io::Result<Response> {
    let url = Url::parse(url).ok_or(io::ErrorKind::InvalidInput)?;
    let number = if url.loopback() {
        if !here {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        None
    } else {
        let mut numbers = url.look_up()?.into_iter();
        let number = numbers.find(|number| public(*number));
        Some(number.ok_or(io::ErrorKind::PermissionDenied)?)
    };
    let request = Request {
        url: &url,
        body,
        bearer,
        patience,
    };
    http::send_with(request, number, headers, cut)
}

pub(super) fn is_here(address: &str) -> bool {
    Url::parse(address).is_some_and(|url| url.loopback())
}

fn read(url: &str, here: bool, cut: &Cut) -> io::Result<Option<Value>> {
    let headers = [("Accept", "application/json")];
    let response = go(url, here, None, None, &headers, TIME, cut)?;
    let found = response.status == 200;
    Ok(Some(response.json()?).filter(|value| found && value.is_object()))
}

/// `https://site` and the rest of an address, without what follows a `?`.
fn split(address: &str) -> Option<(&str, &str)> {
    let from = address.find("://")? + 3;
    let at = address[from..]
        .find('/')
        .map_or(address.len(), |at| from + at);
    let (site, path) = address.split_at(at);
    let path = path.split(['?', '#']).next().unwrap_or_default();
    Some((site, path.trim_end_matches('/')))
}

/// Where anybody gets a name of their own below the one of the house.
const HOUSES: [&str; 8] = [
    "workers.dev",
    "pages.dev",
    "vercel.app",
    "netlify.app",
    "github.io",
    "herokuapp.com",
    "onrender.com",
    "fly.dev",
];

/// What one owner has of the names on the internet: notion.com, toko.co.id. None
/// where it is no plain name, which a browser could read as another one.
fn owner(address: &str) -> Option<String> {
    let url = Url::parse(address)?;
    if url.loopback() {
        return Some("here".into());
    }
    let host = url.host().to_lowercase();
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.');
    if !host.chars().all(plain) {
        return None;
    }
    let labels: Vec<_> = host.split('.').collect();
    let last = |most: usize| labels[labels.len().saturating_sub(most)..].join(".");
    let shared = [
        "co", "com", "net", "org", "or", "ne", "go", "gov", "ac", "edu", "web",
    ];
    Some(match labels[..] {
        [.., land] if land.parse::<u8>().is_ok() => host,
        [.., second, land] if land.len() == 2 && shared.contains(&second) => last(3),
        _ if HOUSES.contains(&&*last(2)) => last(3),
        _ => last(2),
    })
}

/// A part of the header that says what is needed to come in.
fn named(challenge: &str, key: &str) -> Option<String> {
    let mut rest = challenge;
    while let Some(at) = rest.find(key) {
        let before = rest[..at].chars().next_back();
        rest = &rest[at + key.len()..];
        let alone = before.is_none_or(|c| c == ' ' || c == ',');
        if let Some(value) = rest.strip_prefix('=').filter(|_| alone) {
            let quoted = value.strip_prefix('"').and_then(|v| v.split('"').next());
            let plain = || value.split([',', ' ']).next().unwrap_or_default();
            return Some(quoted.unwrap_or_else(plain).to_owned());
        }
    }
    None
}

/// Finds how a service is entered. It says nothing about the person.
pub fn find(address: &str, cut: &Cut) -> Result<Way, ServiceProblem> {
    let here = is_here(address);
    let offline = |_| ServiceProblem::Offline;
    let hello = super::talk::hello().to_string();
    let body = Some(("application/json", hello.as_bytes()));
    let headers = [("Accept", super::talk::KINDS)];
    let first = go(address, here, body, None, &headers, TIME, cut).map_err(offline)?;
    let challenge = first.header("www-authenticate").unwrap_or_default();
    let (site, path) = split(address).ok_or(ServiceProblem::Failed)?;
    let known = "/.well-known/oauth-protected-resource";
    let places = [
        named(challenge, "resource_metadata"),
        Some(format!("{site}{known}{path}")),
        Some(format!("{site}{known}")),
    ];
    let mut about = Value::Null;
    for place in places.into_iter().flatten() {
        if let Ok(Some(found)) = read(&place, here, cut) {
            about = found;
            break;
        }
    }
    let issuer = about["authorization_servers"][0].as_str();
    // Some greet everybody and ask who it is only later.
    if first.status == 200 && issuer.is_none() {
        return Ok(Way::Open);
    }
    let issuer = issuer.unwrap_or(site);
    let (at, below) = split(issuer).ok_or(ServiceProblem::Failed)?;
    let oauth = "/.well-known/oauth-authorization-server";
    let openid = "/.well-known/openid-configuration";
    let mut says = Value::Null;
    for place in [
        format!("{at}{oauth}{below}"),
        format!("{at}{openid}{below}"),
        format!("{at}{below}{openid}"),
        format!("{at}{below}{oauth}"),
    ] {
        if let Ok(Some(found)) = read(&place, here, cut) {
            says = found;
            break;
        }
    }
    let text = |key: &str| says[key].as_str().map(str::to_owned);
    let has = |key: &str, one: &str| {
        let all = says[key].as_array();
        all.is_some_and(|all| all.iter().any(|each| each == one))
    };
    // Without a way to register, or to prove that the answer comes to who asked,
    // Sandy cannot come in.
    let (Some(authorize), Some(token), Some(register), true) = (
        text("authorization_endpoint"),
        text("token_endpoint"),
        text("registration_endpoint"),
        has("code_challenge_methods_supported", "S256"),
    ) else {
        return Err(if says.is_null() && first.status >= 500 {
            ServiceProblem::Offline
        } else {
            ServiceProblem::NotAdmitted
        });
    };
    // The person signs in where they see the name of the service, and it speaks
    // for itself. Another door could give this service a key to the account they
    // have at someone else's.
    let whose = owner(address);
    let ours = |at: &str| whose.is_some() && owner(at) == whose;
    let calls = text("issuer").unwrap_or_else(|| issuer.into());
    let itself = calls.trim_end_matches('/') == issuer.trim_end_matches('/');
    if !itself || ![&authorize, &token, &register].iter().all(|at| ours(at)) {
        return Err(ServiceProblem::NotAdmitted);
    }
    let methods = "token_endpoint_auth_methods_supported";
    let proofs = ["none", "client_secret_post", "client_secret_basic"];
    let proof = proofs.into_iter().find(|proof| has(methods, proof));
    // A key for another site would open that one to this service.
    let resource = about["resource"]
        .as_str()
        .filter(|resource| split(resource).is_some_and(|(of, _)| of.eq_ignore_ascii_case(site)));
    let asked = about["scopes_supported"].as_array().map(|all| {
        let all: Vec<_> = all.iter().filter_map(Value::as_str).collect();
        all.join(" ")
    });
    Ok(Way::Door(Box::new(Door {
        issuer: calls,
        authorize,
        token,
        register,
        revoke: text("revocation_endpoint").filter(|at| ours(at)),
        scope: named(challenge, "scope")
            .or(asked)
            .filter(|scope| !scope.is_empty()),
        resource: resource.unwrap_or(address).to_owned(),
        proof: proof.unwrap_or("none"),
        signs: says["authorization_response_iss_parameter_supported"] == true,
        here,
    })))
}

/// What one sign-in holds until the browser comes back.
pub struct Attempt {
    door: Door,
    client: Client,
    listeners: Vec<TcpListener>,
    back: String,
    state: String,
    verifier: String,
    /// For the browser.
    pub address: String,
}

/// Registers Sandy at the door and makes the address for the browser.
pub fn begin(door: &Door) -> Result<Attempt, ServiceProblem> {
    let failed = |_| ServiceProblem::Failed;
    let (listeners, port) = listen().map_err(failed)?;
    let back = format!("http://localhost:{port}{PATH}");
    let client = register(door, &back)?;
    let state = base64url(&random::<32>().map_err(failed)?);
    let verifier = base64url(&random::<32>().map_err(failed)?);
    let challenge = base64url(&Sha256::digest(verifier.as_bytes()));
    let mut query = vec![
        ("response_type", "code"),
        ("client_id", &*client.id),
        ("redirect_uri", &back),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("resource", &door.resource),
    ];
    if let Some(scope) = &door.scope {
        query.push(("scope", scope));
    }
    let query = form(&query);
    let mark = if door.authorize.contains('?') {
        '&'
    } else {
        '?'
    };
    let address = format!("{}{mark}{query}", door.authorize);
    // It is given to another program, so it has to be an address and no more.
    let fits = Url::parse(&address).is_some_and(|url| door.here || !url.loopback());
    if !fits {
        return Err(ServiceProblem::Failed);
    }
    Ok(Attempt {
        door: door.clone(),
        client,
        listeners,
        back,
        state,
        verifier,
        address,
    })
}

fn register(door: &Door, back: &str) -> Result<Client, ServiceProblem> {
    let mut asks = json!({
        "client_name": "Sandy",
        "redirect_uris": [back],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": door.proof,
    });
    if let Some(scope) = &door.scope {
        asks["scope"] = scope.as_str().into();
    }
    let body = asks.to_string();
    let body = Some(("application/json", body.as_bytes()));
    let headers = [("Accept", "application/json")];
    let cut = Cut::default();
    let offline = |_| ServiceProblem::Offline;
    let response =
        go(&door.register, door.here, body, None, &headers, TIME, &cut).map_err(offline)?;
    let status = response.status;
    let says = response.json().map_err(offline)?;
    let id = says["client_id"].as_str().filter(|id| !id.is_empty());
    match id {
        Some(id) if matches!(status, 200 | 201) => Ok(Client {
            id: id.into(),
            secret: says["client_secret"].as_str().map(str::to_owned),
            proof: says["token_endpoint_auth_method"]
                .as_str()
                .unwrap_or(door.proof)
                .into(),
        }),
        _ => {
            eprintln!("services: registration refused, status {status}");
            Err(if status >= 500 {
                ServiceProblem::Offline
            } else {
                ServiceProblem::NotAdmitted
            })
        }
    }
}

/// Waits for the browser. None when the attempt was cancelled.
pub fn finish(attempt: Attempt, cancelled: &AtomicBool) -> Option<Result<Key, ServiceProblem>> {
    let deadline = Instant::now() + WAIT;
    while !cancelled.load(Ordering::SeqCst) {
        if Instant::now() > deadline {
            return Some(Err(ServiceProblem::TimedOut));
        }
        let Some((mut stream, _)) = attempt.listeners.iter().find_map(|l| l.accept().ok()) else {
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
        let door = &attempt.door;
        let other = match value(&query, "iss") {
            Some(issuer) => issuer != door.issuer,
            None => door.signs,
        };
        let result = match (value(&query, "error"), value(&query, "code")) {
            (Some("access_denied"), _) => Err(ServiceProblem::Declined),
            (None, Some(code)) if !other => exchange(&attempt, code),
            _ => Err(ServiceProblem::Failed),
        };
        say_how_it_went(&mut stream, result.is_ok());
        return Some(result);
    }
    None
}

fn exchange(attempt: &Attempt, code: &str) -> Result<Key, ServiceProblem> {
    let door = &attempt.door;
    let mut key = Key {
        client: attempt.client.clone(),
        token: door.token.clone(),
        revoke: door.revoke.clone(),
        resource: door.resource.clone(),
        here: door.here,
        ..Key::default()
    };
    let asks = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", &attempt.back),
        ("code_verifier", &attempt.verifier),
        ("resource", &door.resource),
    ];
    let (status, says) = key
        .ask(&door.token, &asks)
        .map_err(|_| ServiceProblem::Offline)?;
    if status != 200 || !key.takes(&says) {
        eprintln!("services: sign-in code refused, status {status}");
        return Err(ServiceProblem::Failed);
    }
    Ok(key)
}

/// Why a key was not renewed.
pub enum Refused {
    /// The person has to sign in again.
    Dead,
    Offline,
}

impl Key {
    /// Asks the door, and says who asks.
    fn ask(&self, address: &str, what: &[(&str, &str)]) -> io::Result<(u16, Value)> {
        let mut what = what.to_vec();
        let secret = self.client.secret.as_deref().unwrap_or_default();
        let basic = format!("{}:{}", encode(&self.client.id), encode(secret));
        let basic = format!("Basic {}", base64(basic.as_bytes()));
        let mut headers = vec![("Accept", "application/json")];
        if self.client.proof == "client_secret_basic" && !secret.is_empty() {
            headers.push(("Authorization", &basic));
        } else {
            what.push(("client_id", &self.client.id));
            if !secret.is_empty() {
                what.push(("client_secret", secret));
            }
        }
        let body = form(&what);
        let body = Some(("application/x-www-form-urlencoded", body.as_bytes()));
        let cut = Cut::default();
        let response = go(address, self.here, body, None, &headers, TIME, &cut)?;
        Ok((response.status, response.json()?))
    }

    /// Takes what the door gave. One that it leaves out stays as it was.
    fn takes(&mut self, says: &Value) -> bool {
        let text = |key: &str| says[key].as_str().filter(|text| !text.is_empty());
        let Some(access) = text("access_token") else {
            return false;
        };
        self.access = access.into();
        if let Some(refresh) = text("refresh_token") {
            self.refresh = Some(refresh.into());
        }
        self.ends = says["expires_in"]
            .as_u64()
            .map(|seconds| now().saturating_add(seconds));
        true
    }

    /// It ends within a minute.
    pub fn is_old(&self) -> bool {
        self.refresh.is_some() && self.ends.is_some_and(|ends| ends < now() + 60)
    }

    pub fn renewed(&self) -> Result<Self, Refused> {
        let refresh = self.refresh.as_deref().ok_or(Refused::Dead)?;
        let asks = [
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh),
            ("resource", &self.resource),
        ];
        let (status, says) = self.ask(&self.token, &asks).map_err(|_| Refused::Offline)?;
        let mut new = self.clone();
        match status {
            200 if new.takes(&says) => Ok(new),
            400 | 401 => Err(Refused::Dead),
            _ => Err(Refused::Offline),
        }
    }

    /// Ends it at the service too, where that can be done.
    pub fn end(&self) {
        let token = self.refresh.as_ref().unwrap_or(&self.access);
        if let Some(address) = self.revoke.as_deref().filter(|_| !token.is_empty()) {
            let _ = self.ask(address, &[("token", token)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Use: the header Notion and others answer with before the sign-in.
    #[test]
    fn what_a_service_asks_for_is_read_out_of_its_header() {
        let says = r#"Bearer realm="OAuth", error="invalid_token", resource_metadata="https://a.example/x", scope="read write""#;
        let read = |key| named(says, key);
        assert_eq!(read("resource_metadata").unwrap(), "https://a.example/x");
        assert_eq!(read("scope").unwrap(), "read write");
        assert_eq!(read("metadata"), None);
        assert_eq!(named("Bearer scope=read", "scope").unwrap(), "read");
    }

    // Misuse: a plugin names a service that sends Sandy to the router at home.
    #[test]
    fn a_service_leads_to_nothing_at_home() {
        let cut = Cut::default();
        for url in [
            "http://127.0.0.1:1/x",
            "https://127.0.0.1/x",
            "https://192.168.1.1/x",
        ] {
            let went = go(url, false, None, None, &[], TIME, &cut);
            let error = went.err().expect("refused").kind();
            assert_eq!(error, io::ErrorKind::PermissionDenied, "{url}");
        }
    }

    // Misuse: a plugin's service names the sign-in of someone else, or an address
    // that a browser reads otherwise. Use: Hex and Context7 sign in at a sister.
    #[test]
    fn only_names_of_one_owner_are_the_same() {
        let same = |one: &str, other: &str| owner(one).is_some() && owner(one) == owner(other);
        for (one, other) in [
            ("https://app.hex.tech/mcp", "https://auth.app.hex.tech/a"),
            ("https://mcp.toko.co.id/", "https://Masuk.toko.co.id/a"),
        ] {
            assert!(same(one, other), "{one} {other}");
        }
        for (one, other) in [
            ("https://mcp.jahat.com/", "https://mcp.notion.com/authorize"),
            ("https://jahat.co.id/", "https://toko.co.id/"),
            ("https://jahat.workers.dev/", "https://toko.workers.dev/"),
            ("https://9.1.2.3/", "https://8.1.2.3/"),
            ("https://jahat.com/", "http://127.0.0.1:9/"),
            ("https://jahat.com/", "https://notion.com\\a?x=.jahat.com/"),
            ("https://jahat.com/", "https://notion.com?.jahat.com/"),
        ] {
            assert!(!same(one, other), "{one} {other}");
        }
    }
}
