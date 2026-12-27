//! Adapter tests only. The unit-test build injects a simulated included plan
//! on loopback. Nothing here reaches OpenAI or proves a real plan is covered.
#[allow(dead_code)]
#[path = "desk.rs"]
mod desk;
#[path = "maker.rs"]
mod maker;

use maker::{Maker, Reply, Seen, events};
use sandy_core::agent::{Brain, Entry, Step, ToolSpec, Trouble};
use sandy_core::policy::gate::Kind;
use sandy_core::ports::Cancellation;
use sandy_core::protocol_chat::{BrainControl, BrainMaker, BrainState, SignInProblem};
use sandy_host::brains::{Connection, Simulation};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn base64url(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut n = 0u32;
        for i in 0..3 {
            n = (n << 8) | u32::from(*chunk.get(i).unwrap_or(&0));
        }
        for i in 0..=chunk.len() {
            out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

fn openssl(args: &[&str], input: &[u8]) -> Vec<u8> {
    let mut child = Command::new("openssl")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("openssl makes the test key");
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "openssl {args:?}");
    out.stdout
}

/// A signing key made for this run.
struct Key(PathBuf);

impl Key {
    fn new(folder: &Path, name: &str) -> Self {
        let path = folder.join(name);
        openssl(&["genrsa", "-out", path.to_str().unwrap(), "2048"], b"");
        Self(path)
    }
    fn jwks(&self) -> Value {
        let text = openssl(
            &["rsa", "-in", self.0.to_str().unwrap(), "-noout", "-modulus"],
            b"",
        );
        let hex = String::from_utf8(text).unwrap();
        let hex = hex.trim().strip_prefix("Modulus=").unwrap();
        let n: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        json!({"keys":[{"kty":"RSA","use":"sig","alg":"RS256","kid":"k1",
            "n":base64url(&n),"e":"AQAB"}]})
    }
    fn token(&self, claims: &Value) -> String {
        let head = base64url(br#"{"alg":"RS256","kid":"k1"}"#);
        let signed = format!("{head}.{}", base64url(claims.to_string().as_bytes()));
        let signature = openssl(
            &["dgst", "-sha256", "-sign", self.0.to_str().unwrap()],
            signed.as_bytes(),
        );
        format!("{signed}.{}", base64url(&signature))
    }
}

#[derive(Default)]
struct World {
    /// From the address of the attempt under way.
    nonce: String,
    challenge: String,
    redirect: String,
    client: String,
    /// What is wrong with the next ID token.
    forged: bool,
    claims: Value,
    scope: String,
    expires_in: u64,
    refreshes: usize,
    refresh_error: Option<&'static str>,
    models: Vec<(&'static str, &'static str)>,
    answer: Option<(u16, &'static str)>,
    retry_after: Option<u64>,
    revoked: Vec<String>,
    /// OpenAI cannot take a sign-out just now.
    no_revoke: bool,
    /// How long the next code or question waits for its reply.
    slow: u64,
}

struct Pretend {
    maker: Maker,
    world: Arc<Mutex<World>>,
    folder: tempfile::TempDir,
    changes: Arc<AtomicUsize>,
}

fn form(body: &str) -> HashMap<String, String> {
    body.split('&')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_owned(), unescape(v)))
        .collect()
}

fn unescape(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let hex = [bytes.next().unwrap(), bytes.next().unwrap()];
            u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).unwrap()
        } else {
            b
        });
    }
    String::from_utf8(out).unwrap()
}

impl Pretend {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let real = Key::new(folder.path(), "real.pem");
        let other = Key::new(folder.path(), "other.pem");
        let world = Arc::new(Mutex::new(World {
            scope: "chatgpt.tokens.use.direct email offline_access openid profile resource.invoke"
                .into(),
            expires_in: 3600,
            models: vec![("hidden", "hide"), ("first", "list"), ("second", "list")],
            ..World::default()
        }));
        let issuer: Arc<Mutex<String>> = Arc::default();
        let (shared, known) = (world.clone(), issuer.clone());
        let maker = Maker::serve(move |seen: &Seen| {
            let issuer = known.lock().unwrap().clone();
            let slow = match seen.path.as_str() {
                "/v1/responses" | "/api/accounts/oauth/token" => {
                    std::mem::take(&mut shared.lock().unwrap().slow)
                }
                _ => 0,
            };
            // What this request is answered with was decided when it came.
            let answer = shared.lock().unwrap().answer;
            std::thread::sleep(Duration::from_millis(slow));
            let mut world = shared.lock().unwrap();
            match (seen.method.as_str(), seen.path.as_str()) {
                ("GET", "/.well-known/jwks.json") => Reply::Json(200, real.jwks()),
                ("GET", "/.well-known/openid-configuration") => Reply::Json(
                    200,
                    json!({"revocation_endpoint":format!("{issuer}/revoke")}),
                ),
                ("POST", "/revoke") if world.no_revoke => Reply::Json(503, json!({})),
                ("POST", "/revoke") => {
                    world.revoked.push(form(&seen.body)["token"].clone());
                    Reply::Raw("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".into())
                }
                ("POST", "/api/accounts/oauth/token") => {
                    let form = form(&seen.body);
                    assert_eq!(form["resource"], "https://api.openai.com/v1");
                    assert_eq!(form["client_id"], world.client);
                    assert!(!form.contains_key("client_secret"));
                    if form["grant_type"] == "refresh_token" {
                        assert_eq!(form["refresh_token"], format!("r{}", world.refreshes));
                        if let Some(code) = world.refresh_error {
                            return Reply::Json(400, json!({"error":code}));
                        }
                        world.refreshes += 1;
                        world.expires_in = 3600;
                    } else {
                        assert_eq!(form["code"], "the-code");
                        assert_eq!(form["redirect_uri"], world.redirect);
                        assert_eq!(
                            base64url(&Sha256::digest(form["code_verifier"].as_bytes())),
                            world.challenge
                        );
                        world.refreshes = 0;
                    }
                    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
                    let mut claims = json!({"iss":issuer,"aud":world.client,"sub":"person-1",
                        "exp":now + 600,"nonce":world.nonce});
                    for (name, value) in world.claims.as_object().into_iter().flatten() {
                        claims[name] = value.clone();
                    }
                    let key = if world.forged { &other } else { &real };
                    Reply::Json(
                        200,
                        json!({"access_token":format!("a{}", world.refreshes),
                            "refresh_token":format!("r{}", world.refreshes),
                            "id_token":key.token(&claims),"token_type":"Bearer",
                            "expires_in":world.expires_in,"scope":world.scope}),
                    )
                }
                ("GET", "/v1/models") => {
                    let models: Vec<Value> = world
                        .models
                        .iter()
                        .map(|(slug, visibility)| json!({"slug":slug,"visibility":visibility}))
                        .collect();
                    Reply::Json(200, json!({"models":models}))
                }
                ("POST", "/v1/responses") => match answer {
                    Some((200, code)) if let Some(seconds) = world.retry_after => {
                        let event =
                            json!({"type":"response.failed", "response":{"error":{"code":code}}});
                        let body = format!("data: {event}\n\n");
                        Reply::Raw(format!(
                            "HTTP/1.1 200 OK\r\nRetry-After: {seconds}\r\nContent-Length: {}\r\n\r\n{body}",
                            body.len()
                        ))
                    }
                    Some((429, code)) if let Some(seconds) = world.retry_after => {
                        Reply::Later(seconds, json!({"error":{"code":code}}))
                    }
                    Some((200, code)) => Reply::Events(vec![json!({
                        "type":"response.failed", "response":{"error":{"code":code}}
                    })]),
                    Some((status, code)) => Reply::Json(status, json!({"error":{"code":code}})),
                    None => Reply::Events(events(
                        &[json!({"type":"message","content":[{"type":"output_text","text":"hi"}]})],
                        1,
                        1,
                    )),
                },
                other => panic!("unexpected {other:?}"),
            }
        });
        *issuer.lock().unwrap() = maker.url.clone();
        Self {
            maker,
            world,
            folder,
            changes: Arc::default(),
        }
    }

    fn private(&self) -> PathBuf {
        self.folder.path().join("brain")
    }

    fn open(&self) -> Connection {
        self.open_with_clock(|| std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64)
    }

    fn open_with_clock(&self, now: impl Fn() -> u64 + Send + Sync + 'static) -> Connection {
        let changes = self.changes.clone();
        Connection::simulated_with_clock(
            &self.private(),
            Simulation::IncludedPlan,
            &self.maker.url,
            Box::new(move || {
                changes.fetch_add(1, Ordering::SeqCst);
            }),
            now,
        )
        .unwrap()
    }

    fn account(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.private().join("account.json")).unwrap())
            .unwrap()
    }

    /// Starts to sign in and remembers what the address asks for.
    fn begin(&self, brain: &Connection) -> HashMap<String, String> {
        let BrainState::SigningIn { address } =
            brain.control(BrainControl::SignIn, Some(BrainMaker::Chatgpt))
        else {
            panic!("signing in");
        };
        let (start, query) = address.split_once('?').unwrap();
        assert_eq!(start, format!("{}/api/accounts/authorize", self.maker.url));
        let query = form(query);
        let mut world = self.world.lock().unwrap();
        world.nonce = query["nonce"].clone();
        world.challenge = query["code_challenge"].clone();
        world.redirect = query["redirect_uri"].clone();
        world.client = match query["client_id"].as_str() {
            "dynamic_agent_client" => "oaiapp_1".into(),
            issued => issued.into(),
        };
        query
    }

    /// The browser comes back with these parameters. The answer is the status line.
    fn back(&self, query: &str) -> String {
        let redirect = self.world.lock().unwrap().redirect.clone();
        let (authority, path) = redirect
            .strip_prefix("http://")
            .unwrap()
            .split_once('/')
            .unwrap();
        let mut stream = std::net::TcpStream::connect(authority).unwrap();
        write!(
            stream,
            "GET /{path}?{query} HTTP/1.1\r\nHost: {authority}\r\n\r\n"
        )
        .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply.lines().next().unwrap().to_owned()
    }

    /// A whole sign-in, and the state it ends in.
    fn sign_in(&self, brain: &Connection) -> BrainState {
        let asked = self.begin(brain);
        let client = self.world.lock().unwrap().client.clone();
        self.back(&format!(
            "code=the-code&state={}&client_id={client}",
            asked["state"]
        ));
        // Not the next change: that can be the end of an earlier sign-out.
        until(|| !matches!(brain.state(), BrainState::SigningIn { .. }));
        brain.state()
    }

    fn asked(&self, path: &str) -> Vec<Seen> {
        let all = self.maker.requests();
        all.into_iter().filter(|s| s.path == path).collect()
    }
}

fn until(mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "waited too long"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

struct Never;
impl Cancellation for Never {
    fn cancelled(&self) -> bool {
        false
    }
}

fn ask(brain: &Connection) -> Result<Step, Trouble> {
    let tool = ToolSpec {
        name: "list_files".into(),
        description: "Lists files.".into(),
        parameters: json!({"type":"object","properties":{}}),
        kind: Kind::Read,
    };
    let talk = [Entry::Person {
        text: "Hi".into(),
        files: vec![],
    }];
    brain.next("Be Sandy.", &talk, &[tool], &Never)
}

const READY: BrainState = BrainState::Ready {
    with: BrainMaker::Chatgpt,
    free: None,
};

fn missing(problem: SignInProblem) -> BrainState {
    BrainState::Missing {
        problem: Some(problem),
    }
}

// Fault: a job was stopped and Sandy tells the model so.
#[test]
fn chatgpt_hears_sandy_as_the_developer() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.sign_in(&brain);
    let talk = [Entry::Sandy("This was stopped.".into())];
    brain.next("Be Sandy.", &talk, &[], &Never).unwrap();
    let body = openai.asked("/v1/responses")[0].json();
    assert_eq!(body["input"][0]["role"], "developer");
    assert!(body.get("tools").is_none());
}

// Use: a person signs in once, asks, closes the program and asks again.
#[test]
fn signing_in_once_is_enough() {
    let openai = Pretend::new();
    let brain = openai.open();
    assert_eq!(brain.state(), BrainState::Missing { problem: None });
    assert!(!brain.ready());
    assert_eq!(ask(&brain), Err(Trouble::NeedsBrain));

    let asked = openai.begin(&brain);
    assert_eq!(asked["client_id"], "dynamic_agent_client");
    assert_eq!(asked["agent_name_hint"], "Sandy");
    assert!(asked["ext_agent_host_id"].starts_with("urn:uuid:"));
    assert_eq!(asked["response_type"], "code");
    assert_eq!(asked["code_challenge_method"], "S256");
    assert_eq!(asked["resource"], "https://api.openai.com/v1");
    assert_eq!(
        asked["scope"],
        "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct"
    );
    assert!(asked["redirect_uri"].starts_with("http://127.0.0.1:"));
    assert!(asked["redirect_uri"].ends_with("/auth/callback"));
    assert!(!asked.contains_key("id_token_hint") && !asked.contains_key("login_hint"));
    // A second press gives the attempt under way.
    let BrainState::SigningIn { address } =
        brain.control(BrainControl::SignIn, Some(BrainMaker::Chatgpt))
    else {
        panic!("signing in");
    };
    assert!(address.contains(&asked["state"]));
    openai.back(&format!(
        "code=the-code&state={}&client_id=oaiapp_1",
        asked["state"]
    ));
    until(|| openai.changes.load(Ordering::SeqCst) == 1);
    assert_eq!(brain.state(), READY);

    let file = openai.private().join("account.json");
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let folder = std::fs::metadata(openai.private()).unwrap();
    assert_eq!(folder.permissions().mode() & 0o777, 0o700);
    assert_eq!(std::fs::read_dir(openai.private()).unwrap().count(), 1);

    assert_eq!(ask(&brain).unwrap().say, "hi");
    let sent = openai.asked("/v1/responses").remove(0);
    assert_eq!(sent.bearer.as_deref(), Some("a0"));
    let body = sent.json();
    assert_eq!(body["model"], "first");
    // ChatGPT takes function tools only in a group.
    assert_eq!(body["tools"][0]["type"], "namespace");
    assert_eq!(body["tools"][0]["tools"][0]["name"], "list_files");
    assert_eq!(body["tools"].as_array().unwrap().len(), 1);

    let brain = openai.open();
    assert_eq!(brain.state(), READY);
    assert_eq!(ask(&brain).unwrap().say, "hi");
}

// Use: OpenAI changes which models an account has.
#[test]
fn the_model_stays_until_the_list_drops_it() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.sign_in(&brain);
    ask(&brain).unwrap();
    openai.world.lock().unwrap().models = vec![("newer", "list"), ("first", "list")];
    ask(&openai.open()).unwrap();
    openai.world.lock().unwrap().models = vec![("newer", "list"), ("first", "hide")];
    ask(&openai.open()).unwrap();
    let models: Vec<_> = openai
        .asked("/v1/responses")
        .iter()
        .map(|s| s.json()["model"].clone())
        .collect();
    assert_eq!(models, ["first", "first", "newer"]);
}

// Misuse: another program on the computer, or a forged answer, tries to put its
// own account in place.
#[test]
fn only_the_answer_to_this_attempt_signs_in() {
    let openai = Pretend::new();
    let brain = openai.open();
    let asked = openai.begin(&brain);
    assert!(
        openai
            .back("code=x&state=guess&client_id=oaiapp_9")
            .contains("404")
    );
    assert!(matches!(brain.state(), BrainState::SigningIn { .. }));
    assert!(openai.asked("/api/accounts/oauth/token").is_empty());
    brain.control(BrainControl::Cancel, None);
    assert_ne!(asked["state"], openai.begin(&brain)["state"]);
    brain.control(BrainControl::Cancel, None);

    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let wrong = [
        json!({"nonce":"old"}),
        json!({"aud":"oaiapp_other"}),
        json!({"iss":"https://elsewhere.example"}),
        json!({"exp":now - 60}),
        json!({"sub":""}),
    ];
    for claims in wrong {
        openai.world.lock().unwrap().claims = claims.clone();
        assert_eq!(
            openai.sign_in(&brain),
            missing(SignInProblem::Failed),
            "{claims}"
        );
    }
    openai.world.lock().unwrap().claims = Value::Null;
    openai.world.lock().unwrap().forged = true;
    assert_eq!(openai.sign_in(&brain), missing(SignInProblem::Failed));
    assert!(openai.account()["access_token"].is_null());
}

// Use: the person says no in the browser, or yes to signing in and no to the
// use of their plan, and may change their mind.
#[test]
fn saying_no_leaves_no_brain() {
    let openai = Pretend::new();
    let brain = openai.open();
    let asked = openai.begin(&brain);
    openai.back(&format!("error=access_denied&state={}", asked["state"]));
    until(|| openai.changes.load(Ordering::SeqCst) == 1);
    assert_eq!(brain.state(), missing(SignInProblem::Declined));

    openai.world.lock().unwrap().scope = "email offline_access openid profile".into();
    assert_eq!(openai.sign_in(&brain), missing(SignInProblem::Declined));
    assert!(openai.account()["access_token"].is_null());
    openai.world.lock().unwrap().scope = "chatgpt.tokens.use.direct".into();
    let again = openai.begin(&brain);
    assert_eq!(again["client_id"], "oaiapp_1");
    assert_eq!(again["prompt"], "consent");
    brain.control(BrainControl::Cancel, None);
    assert_eq!(openai.sign_in(&brain), READY);
}

// Fault: the hour of the token is over while two things ask at once. A refresh
// token works only once.
#[test]
fn an_old_token_is_refreshed_once_and_the_new_one_kept() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.world.lock().unwrap().expires_in = 1;
    openai.sign_in(&brain);
    std::thread::scope(|scope| {
        let both = [scope.spawn(|| ask(&brain)), scope.spawn(|| ask(&brain))];
        for one in both {
            assert_eq!(one.join().unwrap().unwrap().say, "hi");
        }
    });
    assert_eq!(openai.world.lock().unwrap().refreshes, 1);
    assert_eq!(openai.account()["refresh_token"], "r1");
    ask(&openai.open()).unwrap();
    assert!(
        openai
            .asked("/v1/responses")
            .iter()
            .all(|s| s.bearer.as_deref() == Some("a1"))
    );
}

// Fault, U22: a renewal explicitly lacks permission to use the plan.
#[test]
fn a_narrower_grant_cannot_be_used_for_ai() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.world.lock().unwrap().expires_in = 1;
    openai.sign_in(&brain);
    openai.world.lock().unwrap().scope = "openid".into();
    assert_eq!(ask(&brain), Err(Trouble::SignedOut));
    assert!(openai.asked("/v1/responses").is_empty());
}

// Fault, U23: this account signed in and worked on a simulated included plan.
// The next build cannot prove the same terms. It must not even refresh it.
#[test]
fn quota_chatgpt_a_previous_sign_in_is_not_a_cost_guarantee() {
    use sandy_host::agent::run_until_idle;
    let openai = Pretend::new();
    let brain = openai.open();
    assert_eq!(openai.sign_in(&brain), READY);
    assert_eq!(ask(&brain).unwrap().say, "hi");
    drop(brain);
    let before = openai.maker.requests().len();
    let reopen = || {
        Connection::simulated(
            &openai.private(),
            Simulation::Services,
            &openai.maker.url,
            Box::new(|| {}),
        )
        .unwrap()
    };
    let mut desk = desk::Desk::new();
    desk.ask("Read the bill.", &[("bill.csv", b"amount\n4815\n")]);
    let tools = desk::Bench::default();
    let brain = reopen();
    assert!(!brain.ready());
    run_until_idle(desk.workspace(), &brain, &tools);
    let work = desk.turn(0)["work"].clone();
    assert_eq!(work["state"], "needs_review");
    assert_eq!(work["trouble"]["code"], "billing_unknown");
    drop(brain);
    desk.reopen();
    let brain = reopen();
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(desk.turn(0)["work"], work);
    assert_eq!(desk.control(0, "resume")["status"], "ok");
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(desk.turn(0)["work"]["trouble"]["code"], "billing_unknown");
    assert_eq!(openai.maker.requests().len(), before);
    assert_eq!(
        brain.control(BrainControl::SignOut, None),
        BrainState::Missing { problem: None }
    );
    until(|| openai.world.lock().unwrap().revoked == ["r0"]);
    assert_eq!(openai.asked("/v1/models").len(), 1);
    assert_eq!(openai.asked("/v1/responses").len(), 1);
}

// Misuse, U23: the simulated contract never applies to a remote address,
// even in a test build. A normal connection has no simulated plan.
#[test]
fn quota_chatgpt_included_plans_only_exist_in_a_local_fixture() {
    let folder = tempfile::tempdir().unwrap();
    assert!(
        Connection::simulated(
            folder.path(),
            Simulation::IncludedPlan,
            "https://example.invalid",
            Box::new(|| {})
        )
        .is_err()
    );
    let ordinary = Connection::open(folder.path(), Box::new(|| {})).unwrap();
    assert!(!ordinary.view().ways.contains_key(&BrainMaker::Chatgpt));
}

// Misuse, U23: opening a saved session cannot override an unresolved cost
// check. The person can still disconnect without sending a prompt.
#[test]
fn quota_chatgpt_keeps_an_unverified_cost_block_across_restarts() {
    let openai = Pretend::new();
    let brain = openai.open();
    assert_eq!(openai.sign_in(&brain), READY);
    drop(brain);
    let mut saved = openai.account();
    saved["unavailable"] = json!("billing_unknown");
    std::fs::write(
        openai.private().join("account.json"),
        serde_json::to_vec(&saved).unwrap(),
    )
    .unwrap();
    let brain = openai.open();
    assert_eq!(
        serde_json::to_value(brain.state()).unwrap(),
        json!({"state":"unavailable","with":"chatgpt","problem":"billing_unknown"})
    );
    assert!(!brain.ready());
    assert_eq!(ask(&brain), Err(Trouble::BillingUnknown));
    assert!(openai.asked("/v1/responses").is_empty());
    brain.control(BrainControl::SignOut, None);
    assert!(openai.account()["unavailable"].is_null());
}

// Owner, U23: the service did not give a reset time. A new request or a
// restart does not ask it again by itself.
#[test]
fn a_plan_limit_applies_to_the_next_request_too() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.sign_in(&brain);
    openai.world.lock().unwrap().answer = Some((429, "subscription_sharing_usage_limit_exceeded"));
    assert_eq!(ask(&brain), Err(Trouble::Limit { until: None }));
    openai.world.lock().unwrap().answer = None;
    assert_eq!(ask(&openai.open()), Err(Trouble::Limit { until: None }));
    assert_eq!(openai.asked("/v1/responses").len(), 1);
    brain.control(BrainControl::SignOut, None);
    assert_eq!(openai.sign_in(&brain), READY);
    assert_eq!(ask(&brain).unwrap().say, "hi");
}

// Fault, U23: a temporary limit has no reset time, either as HTTP 429 or as
// a failure in a stream. Restarting must not resend work; Resume can try later.
#[test]
fn a_limit_without_a_reset_allows_a_later_manual_resume() {
    use sandy_host::agent::run_until_idle;
    for status in [429, 200] {
        let openai = Pretend::new();
        let mut desk = desk::Desk::new();
        let tools = desk::Bench::default();
        let clock = desk.clock.0.clone();
        let open = || {
            let now = clock.clone();
            openai.open_with_clock(move || now.load(Ordering::SeqCst))
        };
        let brain = open();
        openai.sign_in(&brain);
        openai.world.lock().unwrap().answer = Some((status, "rate_limit_exceeded"));
        desk.ask("Hi", &[]);
        run_until_idle(desk.workspace(), &brain, &tools);
        let work = desk.turn(0)["work"].clone();
        assert_eq!(work["state"], "needs_review");
        assert_eq!(work["trouble"]["code"], "limit");
        assert!(work["trouble"].get("until").is_none());
        drop(brain);
        openai.world.lock().unwrap().answer = None;
        desk.reopen();
        let brain = open();
        assert_eq!(ask(&brain), Err(Trouble::Limit { until: None }));
        clock.fetch_add(15 * 60_000, Ordering::SeqCst);
        run_until_idle(desk.workspace(), &brain, &tools);
        assert_eq!(openai.asked("/v1/responses").len(), 1);
        assert_eq!(desk.control(0, "resume")["status"], "ok");
        run_until_idle(desk.workspace(), &brain, &tools);
        assert_eq!(desk.turn(0)["work"]["state"], "finished", "{status}");
        assert_eq!(openai.asked("/v1/responses").len(), 2);
    }
}

// Fault, U23: a service deadline applies even when it comes with a stream
// and extends beyond the local wait for an untimed refusal.
#[test]
fn a_timed_limit_keeps_the_provider_deadline() {
    use sandy_core::ports::UnixMillis;
    for status in [429, 200] {
        let openai = Pretend::new();
        let brain = openai.open_with_clock(|| 1_000_000);
        openai.sign_in(&brain);
        {
            let mut world = openai.world.lock().unwrap();
            world.answer = Some((status, "rate_limit_exceeded"));
            world.retry_after = Some(1800);
        }
        let expected = Err(Trouble::Limit {
            until: Some(UnixMillis(2_800_000)),
        });
        assert_eq!(ask(&brain), expected);
        drop(brain);
        openai.world.lock().unwrap().answer = None;
        assert_eq!(ask(&openai.open_with_clock(|| 2_799_999)), expected);
        assert_eq!(openai.asked("/v1/responses").len(), 1);
        assert_eq!(
            ask(&openai.open_with_clock(|| 2_800_000)).unwrap().say,
            "hi"
        );
    }
}

// Fault: the person disconnected Sandy in ChatGPT, or was away for a month.
#[test]
fn a_dead_token_asks_to_sign_in_again() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.sign_in(&brain);
    {
        let mut world = openai.world.lock().unwrap();
        world.answer = Some((401, "subscription_sharing_invalid_user"));
        world.refresh_error = Some("invalid_grant");
    }
    assert_eq!(ask(&brain), Err(Trouble::SignedOut));
    assert!(!brain.ready());
    let brain = openai.open();
    assert_eq!(
        brain.state(),
        BrainState::SignedOut {
            with: BrainMaker::Chatgpt,
            problem: None
        }
    );
    assert!(openai.account()["refresh_token"].is_null());
    assert_eq!(ask(&brain), Err(Trouble::SignedOut));
    {
        let mut world = openai.world.lock().unwrap();
        world.answer = None;
        world.refresh_error = None;
    }
    // The same registration on the same computer.
    let host = openai.account()["host_id"].clone();
    let asked = openai.begin(&brain);
    assert_eq!(asked["client_id"], "oaiapp_1");
    assert_eq!(asked["ext_agent_host_id"], host);
    assert!(!asked.contains_key("agent_name_hint"));
    brain.control(BrainControl::Cancel, None);
    assert_eq!(openai.sign_in(&brain), READY);
}

// Fault: a request is refused although the token looked good.
#[test]
fn a_refused_token_is_refreshed_once_before_giving_up() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.sign_in(&brain);
    openai.world.lock().unwrap().answer = Some((401, "invalid_token"));
    assert_eq!(ask(&brain), Err(Trouble::SignedOut));
    assert_eq!(openai.world.lock().unwrap().refreshes, 1);
    assert_eq!(openai.asked("/v1/responses").len(), 2);
}

// Use: the account may not let other apps use its plan.
#[test]
fn an_account_that_is_not_eligible_is_said_so() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.sign_in(&brain);
    openai.world.lock().unwrap().answer = Some((403, "subscription_sharing_user_not_eligible"));
    assert_eq!(ask(&brain), Err(Trouble::NeedsBrain));
    assert_eq!(brain.state(), missing(SignInProblem::NotAllowed));
    assert_eq!(ask(&brain), Err(Trouble::NeedsBrain));
    assert_eq!(openai.asked("/v1/responses").len(), 1);
    // Fault: a person then tries free instead, but cancels or declines.
    // The newer refusal is the one they see.
    let start_free = || {
        let BrainState::SigningIn { address } =
            brain.control(BrainControl::SignIn, Some(BrainMaker::Openrouter))
        else {
            panic!("the alternative sign-in did not start")
        };
        let query = form(address.split_once('?').unwrap().1);
        query["callback_url"]
            .strip_prefix("http://localhost:")
            .unwrap()
            .strip_suffix("/callback")
            .unwrap()
            .parse::<u16>()
            .unwrap()
    };
    start_free();
    assert_eq!(
        brain.control(BrainControl::Cancel, None),
        missing(SignInProblem::NotAllowed)
    );
    let port = start_free();
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "GET /callback?error=access_denied HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n"
    )
    .unwrap();
    until(|| brain.state() == missing(SignInProblem::Declined));
}

// Use: the person signs out.
#[test]
fn signing_out_ends_the_session_at_openai_and_here() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.sign_in(&brain);
    assert_eq!(
        brain.control(BrainControl::SignOut, None),
        BrainState::Missing { problem: None }
    );
    let account = openai.account();
    for gone in ["access_token", "refresh_token"] {
        assert!(account[gone].is_null(), "{gone}");
    }
    assert_eq!(account["client_id"], "oaiapp_1");
    until(|| openai.world.lock().unwrap().revoked == ["r0"]);
    assert_eq!(ask(&openai.open()), Err(Trouble::NeedsBrain));
}

// Fault: the browser never comes back and the person gives up.
#[test]
fn cancel_stops_listening() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.begin(&brain);
    let redirect = openai.world.lock().unwrap().redirect.clone();
    assert_eq!(
        brain.control(BrainControl::Cancel, None),
        BrainState::Missing { problem: None }
    );
    let address = redirect
        .strip_prefix("http://")
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    until(|| std::net::TcpStream::connect(&address).is_err());
}

// Fault: the person signs out while OpenAI cannot be reached. The session is
// ended later, and the person is told that it is still open.
#[test]
fn a_sign_out_openai_did_not_confirm_is_said_and_tried_again() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.sign_in(&brain);
    openai.world.lock().unwrap().no_revoke = true;
    brain.control(BrainControl::SignOut, None);
    let problem =
        |brain: &Connection| serde_json::to_value(brain.state()).unwrap()["problem"].clone();
    until(|| problem(&brain) == "sign_out_unconfirmed");
    assert!(openai.account()["refresh_token"].is_null());
    openai.world.lock().unwrap().no_revoke = false;
    let brain = openai.open();
    until(|| openai.world.lock().unwrap().revoked == ["r0"]);
    until(|| problem(&brain).is_null());
    until(|| {
        openai.account()["to_revoke"]
            .as_array()
            .is_none_or(Vec::is_empty)
    });
}

// Use: the person says yes to signing in and no to the use of their plan. Nothing
// stays open at OpenAI.
#[test]
fn tokens_that_are_not_kept_are_revoked() {
    let openai = Pretend::new();
    let brain = openai.open();
    openai.world.lock().unwrap().scope = "openid".into();
    openai.sign_in(&brain);
    until(|| openai.world.lock().unwrap().revoked == ["r0"]);
}

// Use: the person presses Cancel while the sign-in is being finished.
#[test]
fn a_sign_in_cancelled_on_the_way_leaves_no_session() {
    let openai = Pretend::new();
    let brain = openai.open();
    let asked = openai.begin(&brain);
    let client = openai.world.lock().unwrap().client.clone();
    openai.world.lock().unwrap().slow = 500;
    let state = asked["state"].clone();
    std::thread::scope(|scope| {
        scope.spawn(|| openai.back(&format!("code=the-code&state={state}&client_id={client}")));
        until(|| !openai.asked("/api/accounts/oauth/token").is_empty());
        brain.control(BrainControl::Cancel, None);
    });
    until(|| openai.world.lock().unwrap().revoked == ["r0"]);
}

// Use: a person signs out of an account that may not be used, or whose limit is
// used up, and signs in with another while the old question is still on its way.
// The job then goes on with the new account.
#[test]
fn a_late_refusal_of_the_old_account_does_not_touch_the_new_one() {
    for answer in [
        (403, "subscription_sharing_user_not_eligible"),
        (429, "subscription_sharing_usage_limit_exceeded"),
    ] {
        let openai = Pretend::new();
        let brain = openai.open();
        openai.sign_in(&brain);
        {
            let mut world = openai.world.lock().unwrap();
            world.answer = Some(answer);
            world.slow = 3000;
        }
        std::thread::scope(|scope| {
            let old = scope.spawn(|| ask(&brain));
            until(|| !openai.asked("/v1/responses").is_empty());
            brain.control(BrainControl::SignOut, None);
            openai.world.lock().unwrap().answer = None;
            assert_eq!(openai.sign_in(&brain), READY);
            let old = old.join().unwrap();
            assert_eq!(old, Err(Trouble::NeedsBrain), "{answer:?}");
        });
        assert_eq!(brain.state(), READY);
    }
}
