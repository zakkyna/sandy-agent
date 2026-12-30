//! The free models, through a pretend OpenRouter that behaves as its pages say.
//! Nothing here reaches OpenRouter.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[path = "common/maker.rs"]
mod maker;
#[path = "common/process.rs"]
mod process;

use desk::{Bench, Desk, upload};
use maker::{Maker, Reply, Seen};
use sandy_core::agent::{Brain, Call, Entry, Outcome, Picture, Step, ToolSpec, Trouble};
use sandy_core::policy::gate::Kind;
use sandy_core::ports::{Cancellation, UnixMillis};
use sandy_core::protocol::Pace;
use sandy_core::protocol_chat::{BrainControl, BrainMaker, BrainState, FreeSteps, SignInProblem};
use sandy_host::agent::run_until_idle;
use sandy_host::brains::{Connection, FreeModel, Simulation};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const KEY: &str = "sk-or-v1-pretend-key";
const GLM: &str = "z-ai/glm-5.3:free";
const FLINT: &str = "recursive/flint-v1.1:free";
const GEMMA: &str = "google/gemma-4-31b-it:free";
const SMALL: &str = "google/gemma-4-26b-a4b-it:free";

/// Sandy's two models that see no pictures: what is said and done when none
/// does is tried with these.
#[rustfmt::skip]
static BLIND: [FreeModel; 2] = [
    FreeModel { model: GLM, company: "Decart", slug: "decart", pictures: false, days_kept: 0, trains: false },
    FreeModel { model: FLINT, company: "Recursive", slug: "recursive", pictures: false, days_kept: 30, trains: false },
];

type Answer = Box<dyn FnMut(&Value) -> Reply + Send>;

struct World {
    challenge: String,
    /// The ids the public list names.
    listed: Vec<&'static str>,
    used: u64,
    left: u64,
    limit: Option<u64>,
    billing: Value,
    without_count: bool,
    unavailable: bool,
    /// Apart, so that an answer can wait while the rest is served.
    answer: Arc<Mutex<Answer>>,
}

struct Pretend {
    maker: Maker,
    world: Arc<Mutex<World>>,
    folder: tempfile::TempDir,
    changes: Arc<AtomicUsize>,
}

fn says(text: &str) -> Value {
    json!({"type":"message","id":"msg_1","status":"completed","role":"assistant",
        "content":[{"type":"output_text","text":text}]})
}

fn done(kind: &str, items: &[Value], cost: f64) -> Reply {
    let mut events: Vec<Value> = items
        .iter()
        .map(|item| json!({"type":"response.output_item.done","item":item}))
        .collect();
    events.push(
        json!({"type":kind,"response":{"status":"completed","output":items,
        "usage":{"input_tokens":9,"output_tokens":3,"cost":cost}}}),
    );
    Reply::Events(events)
}

fn hi() -> Reply {
    done("response.completed", &[says("hi")], 0.0)
}

/// A refusal with its headers, as OpenRouter words one.
fn refusal(status: u16, headers: &str, metadata: Value) -> Reply {
    let body = json!({"error":{"code":status,"message":"no","metadata":metadata}}).to_string();
    Reply::Raw(format!(
        "HTTP/1.1 {status} X\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    ))
}

fn now_ms() -> u64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

fn base64url(bytes: &[u8]) -> String {
    upload::base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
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

fn query(address: &str) -> HashMap<String, String> {
    let (_, query) = address.split_once('?').unwrap();
    query
        .split('&')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_owned(), unescape(v)))
        .collect()
}

/// The browser comes back to the address Sandy gave. The answer is the status
/// line.
fn visit(host: &str, port: u16, query: &str) -> String {
    let mut stream = std::net::TcpStream::connect((host, port)).unwrap();
    write!(
        stream,
        "GET /callback?{query} HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n"
    )
    .unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    reply.lines().next().unwrap().to_owned()
}

fn port(asked: &HashMap<String, String>) -> u16 {
    asked["callback_url"]
        .strip_prefix("http://localhost:")
        .and_then(|rest| rest.strip_suffix("/callback"))
        .expect("a way back to this computer")
        .parse()
        .unwrap()
}

impl Pretend {
    fn new() -> Self {
        let world = Arc::new(Mutex::new(World {
            challenge: String::new(),
            listed: vec!["someone/else:free", SMALL, GLM, GEMMA, FLINT],
            used: 3,
            left: 47,
            limit: None,
            billing: json!({"is_free_tier":true,"usage_daily":0,"byok_usage_daily":0}),
            without_count: false,
            unavailable: false,
            answer: Arc::new(Mutex::new(Box::new(|_: &Value| hi()) as Answer)),
        }));
        let shared = world.clone();
        let maker = Maker::serve(move |seen: &Seen| {
            let world = shared.lock().unwrap();
            match (seen.method.as_str(), seen.path.as_str()) {
                ("POST", "/api/v1/auth/keys") => {
                    let body = seen.json();
                    assert_eq!(body["code_challenge_method"], "S256");
                    let verifier = body["code_verifier"].as_str().unwrap();
                    if body["code"] == "the-code"
                        && base64url(&Sha256::digest(verifier.as_bytes())) == world.challenge
                    {
                        Reply::Json(200, json!({"key":KEY}))
                    } else {
                        Reply::Json(403, json!({"error":{"code":403}}))
                    }
                }
                ("GET", "/api/v1/models") => {
                    assert_eq!(seen.bearer, None, "the list is public");
                    let data: Vec<Value> = world.listed.iter().map(|id| json!({"id":id})).collect();
                    Reply::Json(200, json!({"data":data}))
                }
                ("GET", "/api/v1/key") => {
                    assert_eq!(seen.bearer.as_deref(), Some(KEY));
                    if world.unavailable {
                        return Reply::Raw(String::new());
                    }
                    if world.without_count {
                        return Reply::Json(200, json!({"data":world.billing}));
                    }
                    let mut data = world.billing.clone();
                    data["free_model_daily_requests"] = json!({
                        "used":world.used,"limit":world.limit.unwrap_or(world.used + world.left),
                        "remaining":world.left
                    });
                    Reply::Json(200, json!({"data":data}))
                }
                ("POST", "/api/v1/responses") => {
                    assert_eq!(seen.bearer.as_deref(), Some(KEY));
                    let answer = world.answer.clone();
                    drop(world);
                    (answer.lock().unwrap())(&seen.json())
                }
                // A ChatGPT account that may not be used by other apps.
                ("GET", "/v1/models") => Reply::Json(
                    403,
                    json!({"error":{"code":"subscription_sharing_user_not_eligible"}}),
                ),
                // The end of a ChatGPT session.
                ("GET", "/.well-known/openid-configuration") => Reply::Json(404, json!({})),
                other => panic!("unexpected {other:?}"),
            }
        });
        Self {
            maker,
            world,
            folder: tempfile::tempdir().unwrap(),
            changes: Arc::default(),
        }
    }

    fn private(&self) -> PathBuf {
        self.folder.path().join("brain")
    }

    fn open(&self) -> Connection {
        self.open_with_clock(now_ms)
    }

    fn open_with_clock(&self, now: impl Fn() -> u64 + Send + Sync + 'static) -> Connection {
        let changes = self.changes.clone();
        Connection::simulated_with_clock(
            &self.private(),
            Simulation::Services,
            &self.maker.url,
            Box::new(move || {
                changes.fetch_add(1, Ordering::SeqCst);
            }),
            now,
        )
        .unwrap()
    }

    /// Starts to sign in and remembers what the address asks for.
    fn begin(&self, brain: &Connection) -> HashMap<String, String> {
        let state = brain.control(BrainControl::SignIn, Some(BrainMaker::Openrouter));
        let BrainState::SigningIn { address } = state else {
            panic!("signing in, not {state:?}");
        };
        assert!(address.starts_with(&format!("{}/auth?", self.maker.url)));
        let asked = query(&address);
        self.world.lock().unwrap().challenge = asked["code_challenge"].clone();
        asked
    }

    /// A whole sign-in.
    fn signed_in(&self) -> Connection {
        let brain = self.open();
        self.connect(&brain);
        brain
    }

    /// The yes in the browser.
    fn connect(&self, brain: &Connection) {
        self.confirm(brain);
        assert!(brain.ready());
    }

    fn confirm(&self, brain: &Connection) {
        let changes = self.changes.load(Ordering::SeqCst);
        let asked = self.begin(brain);
        visit(
            "127.0.0.1",
            port(&asked),
            &format!("code=the-code&state={}", asked["state"]),
        );
        until(|| {
            !matches!(brain.state(), BrainState::SigningIn { .. })
                && self.changes.load(Ordering::SeqCst) > changes
        });
    }

    fn answer(&self, answer: impl FnMut(&Value) -> Reply + Send + 'static) {
        self.world.lock().unwrap().answer = Arc::new(Mutex::new(Box::new(answer) as Answer));
    }

    fn asked(&self, path: &str) -> Vec<Seen> {
        let all = self.maker.requests();
        all.into_iter().filter(|s| s.path == path).collect()
    }

    fn requests(&self) -> Vec<Value> {
        self.asked("/api/v1/responses")
            .iter()
            .map(Seen::json)
            .collect()
    }

    fn models_asked(&self) -> Vec<String> {
        self.requests()
            .iter()
            .map(|body| body["model"].as_str().unwrap().to_owned())
            .collect()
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

fn tool() -> ToolSpec {
    ToolSpec {
        name: "list_files".into(),
        description: "Lists files.".into(),
        parameters: json!({"type":"object","properties":{}}),
        kind: Kind::Read,
    }
}

fn person() -> Entry {
    Entry::Person {
        text: "What is in the photo?".into(),
        files: vec!["attached/photo.png".into()],
    }
}

fn next(brain: &Connection, talk: &[Entry]) -> Result<Step, Trouble> {
    brain.next("Be Sandy.", talk, &[tool()], &Never)
}

fn ask(brain: &Connection) -> Result<Step, Trouble> {
    next(brain, &[person()])
}

fn looked() -> Vec<Entry> {
    vec![
        person(),
        Entry::Call(Call {
            id: "c1".into(),
            tool: "read_file".into(),
            arguments: json!({"paths":["attached/photo.png"]}),
        }),
        Entry::Outcome {
            call: "c1".into(),
            outcome: Outcome::Done {
                text: "One picture.".into(),
                pictures: vec![Picture {
                    name: "attached/photo.png".into(),
                    media_type: "image/png".into(),
                    bytes: vec![1, 2, 3],
                }],
                made: vec![],
                unread: vec![],
                web: None,
            },
        },
    ]
}

fn ready(used: u64, left: u64) -> BrainState {
    BrainState::Ready {
        with: BrainMaker::Openrouter,
        free: Some(FreeSteps {
            used,
            left,
            limit: (used + left > 0).then_some(used + left),
        }),
    }
}

fn missing(problem: SignInProblem) -> BrainState {
    BrainState::Missing {
        problem: Some(problem),
    }
}

// Use: a person starts free: one button, a yes in the browser, and a question.
#[test]
fn start_free_signs_in_keeps_the_key_private_and_answers() {
    let openrouter = Pretend::new();
    let brain = openrouter.open();
    assert_eq!(brain.state(), BrainState::Missing { problem: None });
    let asked = openrouter.begin(&brain);
    assert_eq!(asked["code_challenge_method"], "S256");
    assert_eq!(asked["key_label"], "Sandy");
    assert!(asked["state"].len() >= 43);
    let port = port(&asked);
    // localhost is either of the two, and nothing else listens.
    visit("::1", port, "nothing=1&state=wrong");
    assert!(matches!(brain.state(), BrainState::SigningIn { .. }));
    visit(
        "::1",
        port,
        &format!("code=the-code&state={}", asked["state"]),
    );
    until(|| brain.state() == ready(3, 47));
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());

    let file = openrouter.private().join("openrouter.json");
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(std::fs::read_to_string(&file).unwrap().contains(KEY));

    // The count only changes when the request leaves. The provider may
    // still be reporting the old one on the next launch.
    let step = ask(&brain).unwrap();
    assert_eq!((step.say.as_str(), step.used.input), ("hi", 9));
    until(|| brain.state() == ready(4, 46));
    let body = openrouter.requests().remove(0);
    assert_eq!(body["model"], GLM);
    assert_eq!(body["instructions"], "Be Sandy.");
    assert_eq!(body["store"], false);
    assert_eq!(body["stream"], true);
    assert_eq!(body["tools"][0]["type"], "function");
    assert_eq!(body["tools"][0]["name"], "list_files");

    // It is still connected after the program starts again.
    let brain = openrouter.open();
    until(|| brain.state() == ready(4, 46));
    assert_eq!(ask(&brain).unwrap().say, "hi");
}

// Misuse: another page on the computer sends its own answer, or the person says
// no, or gives up.
#[test]
fn only_this_attempt_signs_in_and_no_leaves_nothing() {
    let openrouter = Pretend::new();
    let brain = openrouter.open();
    let asked = openrouter.begin(&brain);
    let first = port(&asked);
    assert!(visit("127.0.0.1", first, "code=the-code&state=guess").contains("404"));
    assert!(visit("127.0.0.1", first, "code=the-code").contains("404"));
    assert!(openrouter.asked("/api/v1/auth/keys").is_empty());
    // A refusal comes back without the state.
    visit("127.0.0.1", first, "error=access_denied");
    until(|| brain.state() == missing(SignInProblem::Declined));

    let asked = openrouter.begin(&brain);
    assert_eq!(
        brain.control(BrainControl::Cancel, None),
        BrainState::Missing { problem: None }
    );
    let gone = port(&asked);
    until(|| std::net::TcpStream::connect(("127.0.0.1", gone)).is_err());

    // A code that OpenRouter does not take.
    let asked = openrouter.begin(&brain);
    visit(
        "127.0.0.1",
        port(&asked),
        &format!("code=old&state={}", asked["state"]),
    );
    until(|| brain.state() == missing(SignInProblem::Failed));
    assert_eq!(ask(&brain), Err(Trouble::NeedsBrain));
}

// Owner: a charge must be impossible.
#[test]
fn every_request_names_a_free_model_and_allows_no_price() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|body| match body["model"].as_str() {
        Some(GLM | GEMMA) => refusal(
            429,
            "",
            json!({"limit_source":"upstream_provider_shared_pool"}),
        ),
        _ => hi(),
    });
    ask(&brain).unwrap();
    next(&brain, &looked()).unwrap();
    assert_eq!(openrouter.models_asked(), [GLM, GEMMA, FLINT, FLINT]);
    for body in openrouter.requests() {
        assert!(body["model"].as_str().unwrap().ends_with(":free"), "{body}");
        let mut provider = json!({"max_price":{"prompt":0,"completion":0,"image":0,"request":0},
            "allow_fallbacks":false,
            "data_collection":"deny","only":["decart"],"zdr":true});
        // The companies that keep what is sent for a while.
        let keeps = match body["model"].as_str() {
            Some(GEMMA) => Some("google-ai-studio"),
            Some(FLINT) => Some("recursive"),
            model => {
                assert_eq!(model, Some(GLM));
                None
            }
        };
        if let Some(company) = keeps {
            provider["only"] = json!([company]);
            provider.as_object_mut().unwrap().remove("zdr");
        }
        assert_eq!(body["provider"], provider);
        for absent in ["models", "plugins", "route"] {
            assert!(body.get(absent).is_none(), "{absent}");
        }
        for tool in body["tools"].as_array().unwrap() {
            assert_eq!(tool["type"], "function");
        }
        assert!(!body.to_string().contains("input_file"));
    }
}

// Misuse, U08: a model still appears in the list without its free variant.
#[test]
fn a_paid_model_is_never_sent_any_input() {
    static PAID: [FreeModel; 1] = [FreeModel {
        model: "z-ai/glm-5.3",
        ..BLIND[0]
    }];
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().listed = vec![PAID[0].model];
    let brain = openrouter.signed_in();
    brain.use_models(&PAID);
    assert_eq!(ask(&brain), Err(Trouble::NoModel { until: None }));
    assert!(openrouter.requests().is_empty());
}

// Owner: how long it is kept and whether a model sees pictures come from the
// list, so what the person is told changes with it.
#[test]
fn the_days_kept_and_the_sight_told_are_those_of_the_list() {
    let openrouter = Pretend::new();
    let brain = openrouter.open();
    let told = |models| {
        brain.use_models(models);
        serde_json::to_value(brain.view()).unwrap()["ways"]["openrouter"].take()
    };
    let longest = told(&BLIND);
    assert_eq!(longest["keptDays"], 30);
    assert_eq!(longest["seesPictures"], false);
    // Where nobody keeps it there are no days to tell.
    let none = told(&BLIND[..1]);
    assert_eq!(none["kept"], "no");
    assert!(none.get("keptDays").is_none(), "{none}");
}

// Owner: the names the person is told and what is promised are those the
// requests enforce.
#[test]
fn the_facts_told_are_the_ones_each_request_enforces() {
    let openrouter = Pretend::new();
    let brain = openrouter.open();
    let told = serde_json::to_value(brain.view()).unwrap();
    assert_eq!(told["state"], "missing");
    assert_eq!(
        told["ways"],
        json!({
            "openrouter":{"readers":["Decart","Google","Recursive"],"kept":"unstated",
                "learned":"no","jobsADay":7,"keptDays":55,"seesPictures":true},
        })
    );
    // The facts stay while it is connected.
    let brain = openrouter.signed_in();
    let told = serde_json::to_value(brain.view()).unwrap();
    assert_eq!(told["state"], "ready");
    assert_eq!(told["ways"]["openrouter"]["readers"][0], "Decart");
}

// Fault: a reply says that it cost money after all.
#[test]
fn a_reported_price_ends_the_connection() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|_| done("response.completed", &[says("hi")], 0.0001));
    assert_eq!(ask(&brain), Err(Trouble::Charged));
    assert_eq!(brain.state(), missing(SignInProblem::Charged));
    let kept = std::fs::read_to_string(openrouter.private().join("openrouter.json")).unwrap();
    assert!(!kept.contains(KEY));
    assert_eq!(ask(&brain), Err(Trouble::NeedsBrain));
    assert_eq!(openrouter.requests().len(), 1);
}

// Fault, U08: even a failed answer may report a cost.
#[test]
fn a_fee_on_a_failed_answer_cannot_be_followed_by_a_retry() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|_| {
        Reply::Events(vec![json!({"type":"response.failed",
        "response":{"usage":{"cost":"0.001"},"error":{"code":"server_error"}}})])
    });
    assert_eq!(ask(&brain), Err(Trouble::Charged));
    assert_eq!(brain.state(), missing(SignInProblem::Charged));
    assert_eq!(openrouter.requests().len(), 1);
}

// Owner: where no model on the list sees pictures, the picture is not sent, and
// the model is told that it could not be shown.
#[test]
fn without_a_model_that_sees_the_model_is_told_so() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    brain.use_models(&BLIND);
    next(&brain, &looked()).unwrap();
    let body = openrouter.requests().remove(0);
    assert_eq!(body["model"], GLM);
    assert!(!body.to_string().contains("input_image"), "{body}");
    let outcome = body["input"][2]["output"].as_str().unwrap();
    assert!(outcome.contains("could not be shown"), "{outcome}");
}

// Use: a person adds a photo. Only a model that takes pictures may see it.
#[test]
fn pictures_go_only_to_a_model_that_takes_them() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    next(&brain, &looked()).unwrap();
    let body = openrouter.requests().remove(0);
    assert_eq!(body["model"], GEMMA);
    let outcome = &body["input"][2];
    assert_eq!(outcome["type"], "function_call_output");
    assert_eq!(
        outcome["output"][2],
        json!({"type":"input_image","detail":"auto","image_url":"data:image/png;base64,AQID"})
    );
}

// Fault: Sandy looks at what it made, and the one model that takes pictures is
// busy or gone. The job is not lost: the text model goes on without seeing it.
#[test]
fn without_a_model_for_pictures_the_text_model_goes_on() {
    let openrouter = Pretend::new();
    openrouter.signed_in();
    let brain = openrouter.open();
    for no in [404, 429] {
        openrouter.answer(move |body| match body["model"].as_str() {
            Some(GEMMA) => refusal(
                no,
                "",
                json!({"limit_source":if no == 429 {"upstream_provider_shared_pool"} else {""}}),
            ),
            _ => hi(),
        });
        assert_eq!(next(&brain, &looked()).unwrap().say, "hi");
        let body = openrouter.requests().pop().unwrap();
        assert_eq!(body["model"], GLM);
        assert!(!body.to_string().contains("input_image"), "{body}");
        let outcome = body["input"][2]["output"].as_str().unwrap();
        assert!(outcome.starts_with("One picture.\n"), "{outcome}");
        assert!(outcome.contains("could not be shown"), "{outcome}");
    }
    // It refuses the request itself, with the picture in either place.
    for (no, kind) in [
        (400, "invalid_request"),
        (400, "invalid_image"),
        (400, "unsupported_image_format"),
        (422, "unprocessable"),
    ] {
        // A fresh account per refusal, without an earlier model or minute limit.
        let openrouter = Pretend::new();
        let brain = openrouter.signed_in();
        openrouter.answer(move |body| match body["model"].as_str() {
            Some(GEMMA) => refusal(no, "", json!({"error_type":kind})),
            _ => hi(),
        });
        assert_eq!(next(&brain, &looked()).unwrap().say, "hi", "{no} {kind}");
        assert_eq!(openrouter.models_asked().pop().unwrap(), GLM);
        // The text models refuse too: there is nothing left to ask. That the
        // first one refuses these pictures is known by now.
        openrouter.answer(move |_| refusal(no, "", json!({"error_type":kind})));
        assert_eq!(next(&brain, &looked()), Err(Trouble::Broken), "{no} {kind}");
        assert_eq!(openrouter.models_asked().pop().unwrap(), FLINT);
    }
    // It is gone from the list altogether.
    openrouter.world.lock().unwrap().listed = vec![GLM];
    let brain = openrouter.open();
    openrouter.answer(|_| hi());
    assert_eq!(next(&brain, &looked()).unwrap().say, "hi");
}

// Fault: the company behind the model takes no picture inside an outcome.
#[test]
fn a_refused_picture_goes_after_the_outcome_as_the_persons() {
    let openrouter = Pretend::new();
    openrouter.signed_in();
    for kind in ["invalid_request", "unmapped"] {
        let brain = openrouter.open();
        openrouter.answer(move |body| {
            if body["input"][2]["output"].is_array() {
                refusal(400, "", json!({"error_type":kind}))
            } else {
                hi()
            }
        });
        assert_eq!(next(&brain, &looked()).unwrap().say, "hi", "{kind}");
        let body = openrouter.requests().pop().unwrap();
        assert_eq!(body["model"], GEMMA);
        assert_eq!(body["input"][2]["output"], "One picture.");
        assert_eq!(body["input"][3]["role"], "user");
        // The name stands right before its picture, also here.
        assert_eq!(
            body["input"][3]["content"][1],
            json!({"type":"input_text","text":"Picture: attached/photo.png"})
        );
        assert_eq!(body["input"][3]["content"][2]["type"], "input_image");
    }
}

// Fault: the picture stays in the talk for every later step. A company that
// refused it once was asked twice more before each of them, out of 50 free
// requests a day.
#[test]
fn what_a_model_did_with_a_picture_is_remembered() {
    let openrouter = Pretend::new();
    openrouter.signed_in();
    // It refuses the request with the picture in either place.
    let brain = openrouter.open();
    openrouter.answer(|body| match body["model"].as_str() {
        Some(GEMMA) => refusal(400, "", json!({"error_type":"invalid_request"})),
        _ => hi(),
    });
    next(&brain, &looked()).unwrap();
    let before = openrouter.requests().len();
    next(&brain, &looked()).unwrap();
    assert_eq!(openrouter.models_asked()[before..], [GLM]);
    // It takes the picture only after the outcome.
    let brain = openrouter.open();
    openrouter.answer(|body| {
        if body["input"][2]["output"].is_array() {
            refusal(400, "", json!({"error_type":"invalid_request"}))
        } else {
            hi()
        }
    });
    next(&brain, &looked()).unwrap();
    let before = openrouter.requests().len();
    next(&brain, &looked()).unwrap();
    assert_eq!(openrouter.models_asked()[before..], [GEMMA]);
    let body = openrouter.requests().pop().unwrap();
    assert_eq!(body["input"][3]["content"][2]["type"], "input_image");
}

// Fault: one request is refused for what was in its pictures, such as too many
// or too large ones. Another picture is not held back for it.
#[test]
fn a_refusal_is_remembered_for_the_pictures_it_was_about() {
    let openrouter = Pretend::new();
    openrouter.signed_in();
    let brain = openrouter.open();
    // "AQID" is the picture of `looked`.
    openrouter.answer(|body| {
        if body["model"] == GEMMA && body.to_string().contains("AQID") {
            refusal(400, "", json!({"error_type":"invalid_request"}))
        } else {
            hi()
        }
    });
    next(&brain, &looked()).unwrap();
    let mut other = looked();
    let Entry::Outcome {
        outcome: Outcome::Done { pictures, .. },
        ..
    } = &mut other[2]
    else {
        panic!("an outcome");
    };
    pictures[0].bytes = vec![4, 5, 6];
    let before = openrouter.requests().len();
    next(&brain, &other).unwrap();
    assert_eq!(openrouter.models_asked()[before..], [GEMMA]);
    // The refused one is still not sent again.
    let before = openrouter.requests().len();
    next(&brain, &looked()).unwrap();
    assert_eq!(openrouter.models_asked()[before..], [GLM]);
}

const THIRD: &str = "pretend/third:free";
const FOURTH: &str = "pretend/fourth:free";

#[rustfmt::skip]
static FOUR: [FreeModel; 4] = [
    FreeModel { model: GLM, company: "Decart", slug: "decart", pictures: false, days_kept: 0, trains: false },
    FreeModel { model: FLINT, company: "Recursive", slug: "recursive", pictures: false, days_kept: 30, trains: false },
    FreeModel { model: THIRD, company: "Third", slug: "third", pictures: false, days_kept: 0, trains: false },
    FreeModel { model: FOURTH, company: "Fourth", slug: "fourth", pictures: false, days_kept: 0, trains: false },
];

/// The first model answers with `no`, every other says hi.
fn only_the_first_fails(openrouter: &Pretend, no: impl Fn() -> Reply + Send + 'static) {
    openrouter.answer(move |body| match body["model"].as_str() {
        Some(GLM) => no(),
        _ => hi(),
    });
}

type Faults = Vec<(&'static str, fn() -> Reply)>;

fn server_faults() -> Faults {
    vec![
        ("a server error", || refusal(500, "", json!({}))),
        ("a broken-off stream", || {
            Reply::Events(vec![json!({"type":"response.created"})])
        }),
        ("no status at all", || Reply::Raw(String::new())),
        ("an empty answer", || done("response.completed", &[], 0.0)),
        ("an empty answer of blank lines", || {
            done("response.completed", &[says("\n\n ")], 0.0)
        }),
        ("a cut-off answer", || {
            Reply::Events(vec![json!({"type":"response.incomplete","response":{}})])
        }),
    ]
}

// Fault: one company's server fails, or its answer does not arrive whole. The
// step is asked of the next model and the job goes on.
#[test]
fn a_bad_step_is_asked_of_the_next_model() {
    for (what, no) in server_faults() {
        let openrouter = Pretend::new();
        let brain = openrouter.signed_in();
        only_the_first_fails(&openrouter, no);
        let before = openrouter.requests().len();
        assert_eq!(ask(&brain).map(|step| step.say), Ok("hi".into()), "{what}");
        assert_eq!(openrouter.models_asked()[before..], [GLM, GEMMA], "{what}");
        // When the other fails too, the loop is given what arrived of an empty
        // or cut-off answer, and else the trouble.
        openrouter.answer(move |_| no());
        if what.starts_with("an empty") || what.starts_with("a cut") {
            let step = ask(&brain).unwrap();
            assert!(
                step.say.trim().is_empty() && step.calls.is_empty(),
                "{what}"
            );
        } else {
            assert_eq!(ask(&brain), Err(Trouble::Failed), "{what}");
        }
    }
}

// Fault: a model fails again and again. After the third time in a quarter of an
// hour it rests, so that it does not use up the day's requests.
#[test]
fn a_model_that_fails_three_times_rests() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    only_the_first_fails(&openrouter, || refusal(500, "", json!({})));
    for _ in 0..4 {
        ask(&brain).unwrap();
    }
    let asked = openrouter.models_asked();
    assert_eq!(asked, [GLM, GEMMA, GLM, GEMMA, GLM, GEMMA, GEMMA]);
}

// Fault: a busy company rests for the time it names. When all rest, nothing is
// sent and the wait is until the first of them is free again.
#[test]
fn resting_models_are_not_asked() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|body| {
        let seconds = if body["model"] == GLM { 300 } else { 100 };
        refusal(503, "", json!({"retry_after_seconds":seconds}))
    });
    let soonest = now_ms() + 100_000;
    for _ in 0..2 {
        let Err(Trouble::Busy { until: Some(until) }) = ask(&brain) else {
            panic!("busy");
        };
        assert!(until.0.abs_diff(soonest) < 10_000, "{until:?}");
    }
    assert_eq!(openrouter.requests().len(), 3);
}

// Fault: a model was taken away. It rests, and the public list is read again.
#[test]
fn a_model_that_is_gone_rests_and_the_list_is_read_again() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    only_the_first_fails(&openrouter, || refusal(404, "", json!({})));
    ask(&brain).unwrap();
    ask(&brain).unwrap();
    assert_eq!(openrouter.models_asked(), [GLM, GEMMA, GEMMA]);
    assert_eq!(openrouter.asked("/api/v1/models").len(), 2);
}

// Fault: a request that is refused as malformed is tried with one other model
// and no further, and one step never costs more than three requests.
#[test]
fn a_step_is_not_shopped_around() {
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().listed = vec![GLM, FLINT, THIRD, FOURTH];
    openrouter.signed_in();
    let anew = || {
        let brain = openrouter.open();
        brain.use_models(&FOUR);
        brain
    };
    openrouter.answer(|_| refusal(400, "", json!({"error_type":"invalid_request"})));
    assert_eq!(ask(&anew()), Err(Trouble::Broken));
    assert_eq!(openrouter.models_asked(), [GLM, FLINT]);
    openrouter.answer(|_| refusal(500, "", json!({})));
    assert_eq!(ask(&anew()), Err(Trouble::Failed));
    assert_eq!(openrouter.models_asked()[2..], [GLM, FLINT, THIRD]);
}

// Misuse: a company refuses what is in the request. No other company is asked
// to take it.
#[test]
fn refused_content_is_not_asked_of_another_company() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|_| refusal(403, "", json!({"error_type":"content_policy_violation"})));
    assert_eq!(ask(&brain), Err(Trouble::Blocked));
    assert_eq!(openrouter.models_asked(), [GLM]);
}

// Use: in the middle of a job the model that made the last step goes on. A new
// message starts at the top of the list again.
#[test]
fn a_job_goes_on_with_the_model_of_its_last_step() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|body| match body["model"].as_str() {
        Some(GLM) => refusal(500, "", json!({})),
        _ => done(
            "response.completed",
            &[json!({"type":"function_call","call_id":"c1","name":"list_files","arguments":"{}"})],
            0.0,
        ),
    });
    let first = ask(&brain).unwrap();
    openrouter.answer(|_| hi());
    let mut talk = vec![
        person(),
        Entry::Said {
            text: String::new(),
            files: vec![],
            keep: first.keep,
        },
        Entry::Call(first.calls[0].clone()),
        Entry::Outcome {
            call: "c1".into(),
            outcome: Outcome::Refused("No.".into()),
        },
    ];
    next(&brain, &talk).unwrap();
    assert_eq!(openrouter.models_asked().pop().unwrap(), GEMMA);
    talk.push(person());
    next(&brain, &talk).unwrap();
    assert_eq!(openrouter.models_asked().pop().unwrap(), GLM);
}

// Use: the person presses Stop while a model is answering. No other model is
// asked after that.
#[test]
fn after_stop_no_other_model_is_asked() {
    struct Pressed(std::sync::atomic::AtomicBool);
    impl Cancellation for Pressed {
        fn cancelled(&self) -> bool {
            self.0.load(Ordering::SeqCst)
        }
    }
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    let stop = Arc::new(Pressed(Default::default()));
    let press = stop.clone();
    let (left, gone) = std::sync::mpsc::channel();
    openrouter.answer(move |_| {
        press.0.store(true, Ordering::SeqCst);
        Reply::Hold(vec![json!({"type":"response.created"})], left.clone())
    });
    assert!(
        brain
            .next("Be Sandy.", &[person()], &[tool()], stop.as_ref())
            .is_err()
    );
    gone.recv_timeout(Duration::from_secs(5)).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(openrouter.requests().len(), 1);
}

// Fault: free models come and go.
#[test]
fn only_listed_models_are_asked_and_none_left_is_said() {
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().listed = vec![FLINT];
    let brain = openrouter.signed_in();
    ask(&brain).unwrap();
    assert_eq!(openrouter.models_asked(), [FLINT]);

    openrouter.world.lock().unwrap().listed = vec!["someone/else:free"];
    let brain = openrouter.open();
    assert_eq!(ask(&brain), Err(Trouble::NoModel { until: None }));
    assert_eq!(openrouter.requests().len(), 1);
}

// Fault: OpenRouter's caps: a day's, a minute's, and a busy company.
#[test]
fn each_limit_says_when_it_goes_on() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    let capped = |wait: u64| {
        let reset = now_ms() + wait;
        move |_: &Value| {
            refusal(
                429,
                &format!(
                    "X-RateLimit-Limit: 50\r\nX-RateLimit-Remaining: 0\r\nX-RateLimit-Reset: {reset}\r\n"
                ),
                json!({"error_type":"rate_limit_exceeded"}),
            )
        }
    };
    let day = now_ms() + 3_600_000;
    openrouter.answer(capped(3_600_000));
    let Err(Trouble::Limit { until: Some(until) }) = ask(&brain) else {
        panic!("the day's cap");
    };
    assert!(until.0.abs_diff(day) < 5_000);
    assert_eq!(
        ask(&openrouter.open()),
        Err(Trouble::Limit { until: Some(until) })
    );
    assert_eq!(openrouter.models_asked(), [GLM]);
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(capped(30_000));
    assert!(matches!(
        ask(&brain),
        Err(Trouble::MinuteLimit { until: Some(_) })
    ));
    // Neither is a reason to try another model.
    assert!(matches!(
        ask(&openrouter.open()),
        Err(Trouble::MinuteLimit { .. })
    ));
    assert_eq!(openrouter.models_asked(), [GLM]);

    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|body| match body["model"].as_str() {
        Some(GLM) => refusal(
            429,
            "",
            json!({"limit_source":"upstream_provider_shared_pool","retry_after_seconds":20}),
        ),
        _ => hi(),
    });
    assert_eq!(ask(&brain).unwrap().say, "hi");
    assert_eq!(openrouter.models_asked(), [GLM, GEMMA]);

    let in_20 = now_ms() + 20_000;
    openrouter.answer(|_| {
        refusal(
            429,
            "Retry-After: 20\r\n",
            json!({"limit_source":"upstream_provider_shared_pool"}),
        )
    });
    let Err(Trouble::Busy { until: Some(until) }) = ask(&brain) else {
        panic!("busy");
    };
    assert!(until.0.abs_diff(in_20) < 5_000);
}

// Fault: a cap that comes without its time, when the day's steps are used up.
#[test]
fn a_used_up_day_is_known_from_the_count() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.world.lock().unwrap().left = 0;
    openrouter.answer(|_| refusal(429, "", json!({})));
    let Err(Trouble::Limit {
        until: Some(UnixMillis(until)),
    }) = ask(&brain)
    else {
        panic!("the day's cap");
    };
    assert_eq!(until % 86_400_000, 0);
    assert!(until > now_ms() && until - now_ms() <= 86_400_000);
    assert!(openrouter.requests().is_empty());
}

// Owner, U08: the last step cannot be spent twice, even when the picture
// would normally be sent again in a different way.
#[test]
fn quota_is_checked_before_every_attempt() {
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().left = 1;
    let brain = openrouter.signed_in();
    openrouter.answer(|_| refusal(400, "", json!({})));
    let limit = next(&brain, &looked());
    assert!(
        matches!(limit, Err(Trouble::Limit { until: Some(_) })),
        "{limit:?}"
    );
    assert_eq!(openrouter.models_asked(), [GEMMA]);
    // The provider still reports the same count, even after a restart.
    drop(brain);
    let brain = openrouter.open();
    assert_eq!(ask(&brain), limit);
    assert_eq!(openrouter.models_asked(), [GEMMA]);
}

// Fault, U08: an old count cannot authorize sending a file.
#[test]
fn quota_must_be_known_when_the_request_leaves() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.world.lock().unwrap().unavailable = true;
    assert_eq!(next(&brain, &looked()), Err(Trouble::Offline));
    assert!(openrouter.requests().is_empty());
    assert_unavailable(&brain, "offline");
    openrouter.world.lock().unwrap().unavailable = false;
    assert_eq!(ask(&brain).unwrap().say, "hi");
    assert_eq!(brain.state(), ready(4, 46));
}

fn assert_unavailable(brain: &Connection, problem: &str) {
    assert_eq!(
        serde_json::to_value(brain.state()).unwrap(),
        json!({"state":"unavailable","with":"openrouter","problem":problem})
    );
    assert!(!brain.ready());
}

// Misuse, U08: a paid key without counts is still a billing problem, even
// before the first job. An answer with no billing facts proves nothing either.
#[test]
fn quota_missing_cost_evidence_stops_at_sign_in_and_does_not_retry() {
    for billing in [json!({"is_free_tier":false}), json!({})] {
        let openrouter = Pretend::new();
        {
            let mut world = openrouter.world.lock().unwrap();
            world.without_count = true;
            world.billing = billing;
        }
        let brain = openrouter.open();
        openrouter.confirm(&brain);
        assert_unavailable(&brain, "billing_unknown");
        let mut desk = Desk::new();
        desk.ask("Private list", &[]);
        let tools = Bench::default();
        run_until_idle(desk.workspace(), &brain, &tools);
        let work = &desk.turn(0)["work"];
        assert_eq!(work["trouble"]["code"], "billing_unknown");
        assert!(work["trouble"]["until"].is_null());
        let checked = openrouter.asked("/api/v1/key").len();
        desk.clock.0.fetch_add(10 * 60_000, Ordering::SeqCst);
        desk.reopen();
        run_until_idle(desk.workspace(), &brain, &tools);
        assert_eq!(openrouter.asked("/api/v1/key").len(), checked);
        assert!(openrouter.requests().is_empty());
        assert_eq!(
            brain.control(BrainControl::SignOut, None),
            missing(SignInProblem::KeyRemains)
        );
    }
}

// Fault, U08: a changed plan is noticed both before sending the next
// attachment and on opening the same folder again.
#[test]
fn quota_changed_billing_without_usage_is_not_a_connection_failure() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    {
        let mut world = openrouter.world.lock().unwrap();
        world.without_count = true;
        world.billing = json!({"is_free_tier":false});
    }
    assert_eq!(next(&brain, &looked()), Err(Trouble::BillingUnknown));
    assert_unavailable(&brain, "billing_unknown");
    assert!(openrouter.requests().is_empty());
    drop(brain);
    let reopened = openrouter.open();
    assert_unavailable(&reopened, "billing_unknown");
}

// Fault, U08: a background check cannot leave a paid account looking ready.
#[test]
fn quota_background_check_notifies_the_person_of_changed_billing() {
    let openrouter = Pretend::new();
    drop(openrouter.signed_in());
    openrouter.world.lock().unwrap().billing = json!({"is_free_tier":false});
    let changes = openrouter.changes.load(Ordering::SeqCst);
    let brain = openrouter.open();
    until(|| openrouter.changes.load(Ordering::SeqCst) > changes);
    assert_unavailable(&brain, "billing_unknown");
    assert!(openrouter.requests().is_empty());
}

// Fault, U08: the key check after a refusal sees a changed plan. Trying
// another model or waiting for a minute cannot make it safe.
#[test]
fn quota_a_cost_change_after_a_refusal_stops_model_fallback() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    let world = Arc::downgrade(&openrouter.world);
    openrouter.answer(move |_| {
        world.upgrade().unwrap().lock().unwrap().billing = json!({"is_free_tier":false});
        refusal(429, "", json!({}))
    });
    assert_eq!(ask(&brain), Err(Trouble::BillingUnknown));
    assert_unavailable(&brain, "billing_unknown");
    assert_eq!(openrouter.models_asked(), [GLM]);
}

// Fault, U08: a late startup check cannot clear a newer refusal.
#[test]
fn quota_a_late_startup_check_does_not_clear_a_cost_block() {
    let openrouter = Pretend::new();
    drop(openrouter.signed_in());
    let free = openrouter.world.lock().unwrap().billing.clone();
    let started = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(false));
    let (waiting, proceed) = (started.clone(), release.clone());
    let brain = openrouter.open_with_clock(move || {
        if !waiting.swap(true, Ordering::SeqCst) {
            until(|| proceed.load(Ordering::SeqCst));
        }
        now_ms()
    });
    until(|| started.load(Ordering::SeqCst));
    openrouter.world.lock().unwrap().billing = json!({"is_free_tier":false});
    assert_eq!(ask(&brain), Err(Trouble::BillingUnknown));
    assert_unavailable(&brain, "billing_unknown");
    let changes = openrouter.changes.load(Ordering::SeqCst);
    drop(brain);
    openrouter.world.lock().unwrap().billing = free;
    release.store(true, Ordering::SeqCst);
    // The connection holds the callback until its last thread exits.
    until(|| Arc::strong_count(&openrouter.changes) == 1);
    assert_eq!(openrouter.changes.load(Ordering::SeqCst), changes);
    assert!(openrouter.requests().is_empty());
}

// Fault, U08: no reply at sign-in leaves the account connected, so a
// later check can recover. It is not evidence that the account costs money.
#[test]
fn quota_no_reply_at_sign_in_allows_a_later_check() {
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().unavailable = true;
    let brain = openrouter.open();
    openrouter.confirm(&brain);
    assert_unavailable(&brain, "offline");
    assert_eq!(ask(&brain), Err(Trouble::Offline));
    assert!(openrouter.requests().is_empty());
    openrouter.world.lock().unwrap().unavailable = false;
    assert_eq!(ask(&brain).unwrap().say, "hi");
    assert_eq!(brain.state(), ready(4, 46));
}

// Fault, U04: a full disk would lose the reservation on a restart.
#[test]
fn quota_cannot_be_spent_when_its_reservation_cannot_be_saved() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    let usage = openrouter.private().join("usage.json");
    if usage.is_file() {
        std::fs::rename(&usage, usage.with_extension("old")).unwrap();
    }
    std::fs::create_dir(usage).unwrap();
    assert_eq!(ask(&brain), Err(Trouble::Broken));
    assert!(openrouter.requests().is_empty());
}

// Fault, U08: a stale remaining count cannot override a lower service limit.
#[test]
fn quota_obeys_the_lower_of_the_two_counts() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.world.lock().unwrap().limit = Some(3);
    assert!(matches!(ask(&brain), Err(Trouble::Limit { .. })));
    assert!(openrouter.requests().is_empty());
}

// Misuse, U08: a free model name is not enough on an account that can
// spend credits or charge a provider directly. Recheck after sign-in.
#[test]
fn quota_requires_free_billing_before_sending_the_request() {
    for billing in [
        json!({"is_free_tier":false,"usage_daily":0,"byok_usage_daily":0}),
        json!({"is_free_tier":true,"usage_daily":0.01,"byok_usage_daily":0}),
        json!({"is_free_tier":true,"usage_daily":0,"byok_usage_daily":0.01}),
        json!({"is_free_tier":true,"usage_daily":0}),
        json!({}),
    ] {
        let openrouter = Pretend::new();
        let brain = openrouter.signed_in();
        openrouter.world.lock().unwrap().billing = billing.clone();
        let mut desk = Desk::new();
        desk.ask("Private list", &[]);
        let tools = Bench::default();
        run_until_idle(desk.workspace(), &brain, &tools);
        assert!(openrouter.requests().is_empty(), "{billing}");
        assert_unavailable(&brain, "billing_unknown");
        let work = desk.turn(0)["work"].clone();
        assert_eq!(work["state"], "needs_review");
        assert_eq!(work["trouble"]["code"], "billing_unknown");
        assert!(work["trouble"]["until"].is_null());
        desk.reopen();
        run_until_idle(desk.workspace(), &brain, &tools);
        assert_eq!(desk.turn(0)["work"]["trouble"], work["trouble"]);
        assert!(openrouter.requests().is_empty());
    }
}

// Fault, U04: a damaged count bars free calls but leaves the desk accessible.
#[test]
fn quota_damage_neither_resets_the_count_nor_prevents_opening() {
    let openrouter = Pretend::new();
    drop(openrouter.signed_in());
    let usage = openrouter.private().join("usage.json");
    std::fs::write(&usage, b"{").unwrap();
    let brain = openrouter.open();
    assert_eq!(ask(&brain), Err(Trouble::Broken));
    assert!(openrouter.requests().is_empty());
    assert_eq!(std::fs::read(usage).unwrap(), b"{");
}

// Owner, U08: an empty answer still used tokens, even if another model
// answered the same step.
#[test]
fn quota_counts_the_tokens_of_more_than_one_attempt() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|body| {
        if body["model"] == GLM {
            done("response.completed", &[], 0.0)
        } else {
            hi()
        }
    });
    let step = ask(&brain).unwrap();
    assert_eq!(step.say, "hi");
    assert_eq!(openrouter.models_asked(), [GLM, GEMMA]);
    assert_eq!((step.used.input, step.used.output), (18, 6));
}

// Fault, U04: a file was made before the last step ran out. A restart doesn't
// lose the file or run its tool again. Work continues when the limit ends.
#[test]
fn quota_preserves_the_file_and_the_job_across_a_restart() {
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().left = 1;
    let mut desk = Desk::new();
    let clock = desk.clock.0.clone();
    let open = || {
        let now = clock.clone();
        openrouter.open_with_clock(move || now.load(Ordering::SeqCst))
    };
    let brain = open();
    openrouter.connect(&brain);
    desk.ask("Make a list", &[]);
    openrouter.answer(|_| {
        done(
            "response.completed",
            &[json!({
                "type":"function_call","call_id":"c1","name":"write_file",
                "arguments":r#"{"name":"list.txt","text":"rice"}"#
            })],
            0.0,
        )
    });
    let tools = Bench::default();
    run_until_idle(desk.workspace(), &brain, &tools);
    let work = desk.turn(0)["work"].clone();
    assert_eq!(work["state"], "needs_review", "{work}");
    assert_eq!(work["trouble"]["code"], "limit");
    assert_eq!(tools.ran().len(), 1);
    let until = work["trouble"]["until"].as_u64().unwrap();
    drop(brain);
    desk.reopen();
    run_until_idle(desk.workspace(), &open(), &tools);
    assert_eq!(desk.turn(0)["work"]["trouble"], work["trouble"]);
    assert_eq!(openrouter.models_asked(), [GLM]);
    // The same folder and account still report yesterday's zero at midnight.
    {
        let mut world = openrouter.world.lock().unwrap();
        (world.used, world.left) = (4, 0);
    }
    desk.clock.0.store(until, Ordering::SeqCst);
    run_until_idle(desk.workspace(), &open(), &tools);
    assert_eq!(openrouter.models_asked(), [GLM]);
    assert_eq!(tools.ran().len(), 1);
    let retry = desk.turn(0)["work"]["trouble"]["until"].as_u64().unwrap();
    assert!(retry > until && retry <= until + 60_000);
    {
        let mut world = openrouter.world.lock().unwrap();
        (world.used, world.left) = (0, 4);
    }
    openrouter.answer(|_| hi());
    desk.reopen();
    desk.clock.0.store(retry, Ordering::SeqCst);
    run_until_idle(desk.workspace(), &open(), &tools);
    assert_eq!(openrouter.models_asked(), [GLM, GLM]);
    assert_eq!(tools.ran().len(), 1);
    let turn = desk.turn(0);
    assert_eq!(turn["work"]["state"], "finished", "{turn}");
    assert_eq!(desk.file_bytes(&turn["reply"]["files"][0]), b"rice");
}

// Fault, U08: leaving the app open overnight showed yesterday's count under
// today's reset time, even before the provider had reported a new allowance.
#[test]
fn quota_yesterdays_count_is_not_shown_as_todays_allowance() {
    let openrouter = Pretend::new();
    let day = 86_400_000;
    let clock = Arc::new(std::sync::atomic::AtomicU64::new(day - 1));
    let now = clock.clone();
    let brain = openrouter.open_with_clock(move || now.load(Ordering::SeqCst));
    openrouter.connect(&brain);
    assert_eq!(brain.state(), ready(3, 47));
    clock.store(day, Ordering::SeqCst);
    assert_eq!(
        brain.state(),
        BrainState::Ready {
            with: BrainMaker::Openrouter,
            free: None
        }
    );
    assert!(openrouter.requests().is_empty());
    openrouter.answer(|_| hi());
    ask(&brain).unwrap();
    assert_eq!(brain.state(), ready(4, 46));
}

// Fault, U04: an answer that did not arrive still used a request. Two jobs
// cannot both take the last one, including after a sign-out and sign-in.
#[test]
fn quota_is_reserved_before_the_answer_arrives() {
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().left = 1;
    let brain = openrouter.signed_in();
    let (arrived, seen) = std::sync::mpsc::channel();
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let mut first = true;
    openrouter.answer(move |_| {
        if std::mem::take(&mut first) {
            arrived.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        hi()
    });
    std::thread::scope(|scope| {
        let first = scope.spawn(|| ask(&brain));
        seen.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = scope.spawn(|| ask(&brain));
        for _ in 0..100 {
            if second.is_finished() || openrouter.requests().len() > 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        done.send(()).unwrap();
        assert!(first.join().unwrap().is_ok());
        assert!(matches!(second.join().unwrap(), Err(Trouble::Limit { .. })));
    });
    brain.control(BrainControl::SignOut, None);
    openrouter.connect(&brain);
    assert!(matches!(ask(&brain), Err(Trouble::Limit { .. })));
    assert_eq!(openrouter.models_asked(), [GLM]);
}

// Fault: each other way OpenRouter says no.
#[test]
fn every_refusal_has_its_own_word() {
    let openrouter = Pretend::new();
    openrouter.signed_in();
    // Each is asked of a brain that remembers no resting model.
    let ask_anew = |_: ()| ask(&openrouter.open());
    openrouter.answer(|_| refusal(402, "", json!({"error_type":"payment_required"})));
    assert_eq!(ask_anew(()), Err(Trouble::NoCredit));
    openrouter.answer(|_| refusal(403, "", json!({"error_type":"permission_denied"})));
    assert_eq!(ask_anew(()), Err(Trouble::Blocked));
    openrouter.answer(|_| refusal(503, "", json!({})));
    assert!(matches!(
        ask_anew(()),
        Err(Trouble::Busy { until: Some(_) })
    ));
    // No company takes the request under Sandy's rules: asking again by itself
    // every minute would never end.
    openrouter.answer(|_| refusal(404, "", json!({})));
    let in_an_hour = now_ms() + 3_600_000;
    let Err(Trouble::NoModel { until: Some(until) }) = ask_anew(()) else {
        panic!("gone");
    };
    assert!(until.0.abs_diff(in_an_hour) < 10_000);
    openrouter.answer(|_| refusal(400, "", json!({"error_type":"context_length_exceeded"})));
    assert_eq!(ask_anew(()), Err(Trouble::TooLong));
    openrouter.answer(|_| refusal(500, "", json!({"error_type":"server"})));
    assert_eq!(ask_anew(()), Err(Trouble::Failed));
    // The other documented types, by their type alone.
    for (kind, trouble) in [
        ("timeout", Trouble::Failed),
        // With this status the request itself is refused.
        ("unmapped", Trouble::Broken),
        ("content_policy_violation", Trouble::Blocked),
        ("refusal", Trouble::Blocked),
        ("max_tokens_exceeded", Trouble::TooLong),
        ("token_limit_exceeded", Trouble::TooLong),
        ("string_too_long", Trouble::TooLong),
    ] {
        let openrouter = Pretend::new();
        let brain = openrouter.signed_in();
        openrouter.answer(move |_| refusal(400, "", json!({"error_type":kind})));
        assert_eq!(ask(&brain), Err(trouble), "{kind}");
    }
}

// Fault: an error after the answer began arrives inside a stream that said 200.
// The pages name two ends and two ways to fail.
#[test]
fn both_ends_and_errors_inside_the_stream_are_read() {
    let openrouter = Pretend::new();
    openrouter.signed_in();
    let ask_anew = || ask(&openrouter.open());
    openrouter.answer(|_| done("response.done", &[says("hi")], 0.0));
    assert_eq!(ask_anew().unwrap().say, "hi");
    openrouter.answer(|_| {
        Reply::Events(vec![json!({"type":"response.failed","response":{
            "error_type":"payment_required",
            "error":{"code":"server_error","message":"no"}}})])
    });
    assert_eq!(ask_anew(), Err(Trouble::NoCredit));
    openrouter.answer(|_| {
        Reply::Events(vec![json!({"type":"error","code":"server_error",
            "error_type":"provider_overloaded","message":"no"})])
    });
    assert!(matches!(ask_anew(), Err(Trouble::Busy { .. })));
    // A plain error says no more than its code, and so may a failed answer.
    openrouter.answer(|_| {
        Reply::Events(vec![
            json!({"type":"error","code":"rate_limit_exceeded","message":"no"}),
        ])
    });
    // Without a time it ends, it is not taken for the person's own cap.
    assert!(matches!(ask_anew(), Err(Trouble::Busy { .. })));
    openrouter.answer(|_| {
        Reply::Events(vec![json!({"type":"response.failed","response":{
            "error":{"code":"server_error","message":"no"}}})])
    });
    assert_eq!(ask_anew(), Err(Trouble::Failed));
    openrouter.answer(|_| {
        Reply::Events(vec![
            json!({"type":"error","error_type":"unmapped","message":"no"}),
        ])
    });
    assert_eq!(ask_anew(), Err(Trouble::Failed));
}

// Fault: the person deleted the key on OpenRouter.
#[test]
fn a_dead_key_asks_to_sign_in_again() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|_| refusal(401, "", json!({})));
    assert_eq!(ask(&brain), Err(Trouble::SignedOut));
    assert_eq!(
        brain.state(),
        BrainState::SignedOut {
            with: BrainMaker::Openrouter,
            problem: None
        }
    );
    assert_eq!(openrouter.open().state(), brain.state());
}

// Use: a later step of a job: what was said and called goes back with the ids
// and states the format asks for, and Sandy speaks as the person.
#[test]
fn a_replayed_talk_has_ids_and_keeps_reasoning_for_the_same_model_only() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|_| {
        done(
            "response.completed",
            &[
                json!({"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"x"}),
                json!({"type":"function_call","id":"fc_1","call_id":"c1","name":"list_files","arguments":"{}"}),
            ],
            0.0,
        )
    });
    let first = ask(&brain).unwrap();
    openrouter.answer(|_| hi());
    let talk = [
        Entry::Said {
            text: "Before.".into(),
            files: vec![],
            keep: None,
        },
        Entry::Call(Call {
            id: "c0".into(),
            tool: "list_files".into(),
            arguments: json!({}),
        }),
        Entry::Outcome {
            call: "c0".into(),
            outcome: Outcome::Refused("No.".into()),
        },
        Entry::Sandy("This was stopped.".into()),
        person(),
        Entry::Said {
            text: String::new(),
            files: vec![],
            keep: first.keep.clone(),
        },
        Entry::Call(first.calls[0].clone()),
        Entry::Outcome {
            call: "c1".into(),
            outcome: Outcome::Refused("No.".into()),
        },
    ];
    next(&brain, &talk).unwrap();
    let input = openrouter.requests()[1]["input"].clone();
    assert_eq!(input[0]["role"], "assistant");
    assert_eq!(input[0]["status"], "completed");
    assert!(input[0]["id"].as_str().is_some_and(|id| !id.is_empty()));
    assert_eq!(input[1]["status"], "completed");
    assert!(input[1]["id"].as_str().is_some_and(|id| !id.is_empty()));
    assert!(input[1].get("namespace").is_none());
    assert_eq!(input[3]["role"], "user");
    assert_eq!(input[5]["type"], "reasoning");
    assert_eq!(input[6]["id"], "fc_1");
    assert_eq!(input[6]["status"], "completed");

    // Another model cannot read it.
    openrouter.answer(|body| match body["model"].as_str() {
        Some(GLM) => refusal(503, "", json!({})),
        _ => hi(),
    });
    next(&brain, &talk).unwrap();
    let body = openrouter.requests().pop().unwrap();
    assert_eq!(body["model"], GEMMA);
    assert!(!body.to_string().contains("encrypted_content"), "{body}");
}

// Use: the person signs out, and is told where the key still is.
#[test]
fn signing_out_forgets_the_key_and_says_where_to_delete_it() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    assert_eq!(
        brain.control(BrainControl::SignOut, None),
        missing(SignInProblem::KeyRemains)
    );
    let kept = std::fs::read_to_string(openrouter.private().join("openrouter.json")).unwrap();
    assert!(!kept.contains(KEY));
    assert_eq!(
        openrouter.open().state(),
        BrainState::Missing { problem: None }
    );
}

// Use: someone whose ChatGPT asks to sign in again starts free instead. One way
// is connected at a time.
#[test]
fn starting_free_leaves_chatgpt() {
    let openrouter = Pretend::new();
    std::fs::create_dir_all(openrouter.private()).unwrap();
    std::fs::write(
        openrouter.private().join("account.json"),
        json!({"host_id":"urn:uuid:x","client_id":"c","subject":"s","access_token":null,
            "refresh_token":null,"expires_at":0,"signed_out":true,"ask_consent":false,"model":null})
        .to_string(),
    )
    .unwrap();
    let brain = openrouter.signed_in();
    assert_eq!(
        brain.control(BrainControl::SignOut, None),
        missing(SignInProblem::KeyRemains)
    );
}

// Fault, U23: cancelling an alternative sign-in never unblocks a saved plan.
#[test]
fn quota_chatgpt_stays_blocked_when_a_free_sign_in_is_cancelled() {
    let openrouter = Pretend::new();
    std::fs::create_dir_all(openrouter.private()).unwrap();
    std::fs::write(
        openrouter.private().join("account.json"),
        json!({"host_id":"urn:uuid:x","client_id":"c","subject":"s","access_token":"a",
            "refresh_token":"r","expires_at":u64::MAX,"signed_out":false,"ask_consent":false,
            "model":null})
        .to_string(),
    )
    .unwrap();
    let brain = openrouter.open();
    assert_eq!(ask(&brain), Err(Trouble::BillingUnknown));
    let blocked = brain.state();
    assert!(!brain.ready());
    openrouter.begin(&brain);
    assert_eq!(brain.control(BrainControl::Cancel, None), blocked);
    let asked = openrouter.begin(&brain);
    visit("127.0.0.1", port(&asked), "error=access_denied");
    until(|| brain.state() == blocked);
    assert_eq!(ask(&brain), Err(Trouble::BillingUnknown));
    assert!(openrouter.maker.requests().is_empty());
}

// Misuse, U23: an old client cannot replace an active free connection with a
// plan that may use purchased credits.
#[test]
fn quota_chatgpt_sign_in_does_not_displace_a_free_connection() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    let before = brain.state();
    let epoch = brain.connection();
    let sent = openrouter.maker.requests().len();
    for with in [None, Some(BrainMaker::Chatgpt), Some(BrainMaker::Test)] {
        assert_eq!(brain.control(BrainControl::SignIn, with), before);
    }
    assert_eq!(brain.connection(), epoch);
    assert_eq!(openrouter.maker.requests().len(), sent);
    assert_eq!(ask(&brain).unwrap().say, "hi");
}

/// The program as the app starts it, told where the pretend OpenRouter is.
struct Host {
    child: std::process::Child,
    socket: String,
}
impl Host {
    fn send(&self, request: &Value) -> Value {
        let mut stream = std::os::unix::net::UnixStream::connect(&self.socket).unwrap();
        writeln!(stream, "{request}").unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Use: a person writes first, then starts free, in the real program. The key
// stands in no message, log or database.
#[test]
fn the_program_signs_in_and_answers_without_showing_the_key() {
    use std::process::Command;
    let openrouter = Pretend::new();
    let workspace = openrouter.folder.path().join("workspace");
    // A socket path has to be short.
    let runtime = tempfile::tempdir_in("/tmp").unwrap();
    std::fs::set_permissions(runtime.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let log = openrouter.folder.path().join("log");
    let (child, socket) = process::start(
        Command::new(std::env::current_exe().unwrap()).stderr(std::fs::File::create(&log).unwrap()),
        &workspace,
        runtime.path(),
        Simulation::Services,
        &openrouter.maker.url,
    );
    let host = Host { child, socket };
    let protocol = json!({"major":1,"minor":0});
    let mut replies = vec![host.send(&upload::message("cmd1", "Hello", None))];
    let signing = host.send(&json!({"protocol":protocol,"operation":"ControlBrain",
        "authorityGeneration":"1","control":"sign_in","with":"openrouter"}));
    let address = signing["brain"]["address"].as_str().expect("an address");
    let asked = query(address);
    openrouter.world.lock().unwrap().challenge = asked["code_challenge"].clone();
    visit(
        "127.0.0.1",
        port(&asked),
        &format!("code=the-code&state={}", asked["state"]),
    );
    let get = json!({"protocol":protocol,"operation":"GetChat","channelId":"general"});
    until(|| {
        let chat = host.send(&get);
        let answered = chat["chat"]["turns"][0]["reply"]["text"] == "hi"
            && chat["chat"]["brain"]["free"]["left"] == 46;
        replies.push(chat);
        answered
    });
    assert_eq!(
        replies.last().unwrap()["chat"]["brain"],
        json!({"state":"ready","with":"openrouter","free":{"used":4,"left":46,"limit":50},
            "ways":openrouter.open().view().ways})
    );
    // Fault, U23: the remaining requests were used elsewhere. The running
    // host reports when this message can go on without sending its text.
    openrouter.world.lock().unwrap().left = 0;
    replies.push(host.send(&upload::message("cmd2", "Wait until tomorrow.", None)));
    until(|| {
        let chat = host.send(&get);
        let waiting = chat["chat"]["turns"][1]["work"]["trouble"]["code"] == "limit";
        replies.push(chat);
        waiting
    });
    let chat = &replies.last().unwrap()["chat"];
    let work = &chat["turns"][1]["work"];
    assert_eq!(work["state"], "needs_review");
    assert!(work["trouble"]["until"].as_u64().unwrap() > now_ms());
    assert_eq!(chat["brain"]["free"]["left"], 0);
    assert_eq!(openrouter.models_asked(), [GLM]);
    replies.push(signing.clone());
    drop(host);
    assert!(!json!(replies).to_string().contains(KEY));
    assert!(!std::fs::read_to_string(&log).unwrap().contains(KEY));
    let state = workspace.join("state");
    for file in std::fs::read_dir(state).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!bytes.windows(KEY.len()).any(|w| w == KEY.as_bytes()));
    }
}

// Fault: the company behind one model is rate limited, and says so only as a
// provider's limit does: no time at which a cap of the person ends. The model
// rests and the next one is asked.
#[test]
fn a_company_rate_limit_without_a_reset_time_rests_that_model() {
    let openrouter = Pretend::new();
    openrouter.signed_in();
    let forms: Faults = vec![
        ("a provider's code", || {
            refusal(
                429,
                "",
                json!({"error_type":"rate_limit_exceeded","provider_code":429}),
            )
        }),
        ("a failed answer", || {
            Reply::Events(vec![json!({"type":"response.failed","response":{
                "error_type":"rate_limit_exceeded",
                "error":{"code":"rate_limit_exceeded","message":"no"}}})])
        }),
    ];
    for (what, no) in forms {
        let brain = openrouter.open();
        only_the_first_fails(&openrouter, no);
        let before = openrouter.requests().len();
        assert_eq!(ask(&brain).map(|step| step.say), Ok("hi".into()), "{what}");
        ask(&brain).unwrap();
        assert_eq!(
            openrouter.models_asked()[before..],
            [GLM, GEMMA, GEMMA],
            "{what}"
        );
    }
}

fn calls(arguments: &str) -> Reply {
    done(
        "response.completed",
        &[json!({"type":"function_call","call_id":"c1","name":"list_files","arguments":arguments})],
        0.0,
    )
}

// Fault: a weak model writes a regular expression with single backslashes
// inside its arguments. A backspace or a form feed is never meant there.
#[test]
fn a_single_backslash_b_or_f_stays_a_backslash() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    for (sent, meant) in [
        // Cannot be read as it is, because of the \s.
        (r#"{"code":"/\bTotal\b\s\d+\f/"}"#, r"/\bTotal\b\s\d+\f/"),
        // Can be read as it is, and would mean a backspace.
        (r#"{"code":"/\bTotal\b/\n"}"#, "/\\bTotal\\b/\n"),
        // Written right.
        (r#"{"code":"/\\bTotal/"}"#, r"/\bTotal/"),
    ] {
        openrouter.answer(move |_| calls(sent));
        let step = ask(&brain).unwrap();
        assert_eq!(step.calls[0].arguments["code"], meant, "{sent}");
        assert!(!step.cut);
    }
}

// Fault: a model forgets to escape the quotes in its code. A server that reads
// the arguments of earlier calls would refuse the whole talk for good.
#[test]
fn arguments_that_cannot_be_read_are_not_sent_back() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|_| calls(r#"{"code":"console.log("hi")"}"#));
    let first = ask(&brain).unwrap();
    assert!(first.calls[0].arguments.is_string());
    openrouter.answer(|_| hi());
    // With what the maker kept, and from the journal's call alone.
    for keep in [first.keep.clone(), None] {
        let talk = [
            person(),
            Entry::Said {
                text: String::new(),
                files: vec![],
                keep,
            },
            Entry::Call(first.calls[0].clone()),
            Entry::Outcome {
                call: "c1".into(),
                outcome: Outcome::Refused("Not an object.".into()),
            },
        ];
        next(&brain, &talk).unwrap();
        let body = openrouter.requests().pop().unwrap();
        assert_eq!(body["input"][1]["type"], "function_call", "{body}");
        assert_eq!(body["input"][1]["arguments"], "{}", "{body}");
    }
}

// Fault: the model with the larger memory is busy for a moment, and the other
// cannot take a long job. It is said as such, so that a shorter talk is tried
// before the job waits for the first one.
#[test]
fn too_long_for_one_model_waits_for_the_one_that_rests() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|body| match body["model"].as_str() {
        Some(GLM) => refusal(503, "Retry-After: 20\r\n", json!({})),
        _ => refusal(400, "", json!({"error_type":"context_length_exceeded"})),
    });
    let soon = now_ms() + 20_000;
    // In the step in which it was busy, and in the next, while it rests.
    for _ in 0..2 {
        let Err(Trouble::Crowded { until: Some(until) }) = ask(&brain) else {
            panic!("busy, and too long for the other");
        };
        assert!(until.0.abs_diff(soon) < 10_000, "{until:?}");
    }
}

// Fault: the model that made the last step cannot take what the job has become.
// The one with more memory can.
#[test]
fn too_long_for_one_model_is_asked_of_the_other() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|body| match body["model"].as_str() {
        Some(FLINT) => refusal(400, "", json!({"error_type":"context_length_exceeded"})),
        _ => hi(),
    });
    let talk = [
        person(),
        Entry::Said {
            text: "So far.".into(),
            files: vec![],
            keep: Some(json!({"model":FLINT}).to_string()),
        },
    ];
    assert_eq!(next(&brain, &talk).unwrap().say, "hi");
    assert_eq!(openrouter.models_asked(), [FLINT, GLM]);
}

// Misuse: the person disconnects the free AI while a request is under way. The
// talk goes to no other company with the old key.
#[test]
fn after_sign_out_nothing_more_is_sent() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    let (arrived, seen) = std::sync::mpsc::channel();
    let (signed_out, wait) = std::sync::mpsc::channel::<()>();
    openrouter.answer(move |body| {
        if body["model"] != GLM {
            return hi();
        }
        arrived.send(()).unwrap();
        wait.recv_timeout(Duration::from_secs(5)).unwrap();
        refusal(500, "", json!({}))
    });
    let result = std::thread::scope(|scope| {
        let asking = scope.spawn(|| ask(&brain));
        seen.recv_timeout(Duration::from_secs(5)).unwrap();
        brain.control(BrainControl::SignOut, None);
        signed_out.send(()).unwrap();
        asking.join().unwrap()
    });
    assert_eq!(result, Err(Trouble::NeedsBrain));
    assert_eq!(openrouter.requests().len(), 1);
}

// Fault: the person disconnects and connects again while a request is under way,
// and that request then fails. What it says is about a connection that is gone,
// also a used-up day, missing credit or a block: the job goes on with the
// present one.
#[test]
fn a_job_goes_on_with_a_connection_made_while_it_was_asking() {
    // The last: no other model is left to be asked after the one that failed.
    let all = vec![GLM, GEMMA, FLINT];
    for (status, listed) in [
        (500, all.clone()),
        (401, all.clone()),
        (429, all.clone()),
        (402, all.clone()),
        (403, all),
        (500, vec![GLM]),
    ] {
        let openrouter = Pretend::new();
        openrouter.world.lock().unwrap().listed = listed.clone();
        let brain = openrouter.signed_in();
        let desk = Desk::new();
        desk.ask("Hello", &[]);
        let (arrived, seen) = std::sync::mpsc::channel();
        let (connected, wait) = std::sync::mpsc::channel::<()>();
        let mut first = true;
        openrouter.answer(move |_| {
            if !std::mem::take(&mut first) {
                return hi();
            }
            arrived.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(20)).unwrap();
            // The day's cap of the account that was left ends in ten hours.
            let cap = if status == 429 {
                format!("X-RateLimit-Reset: {}\r\n", now_ms() + 36_000_000)
            } else {
                String::new()
            };
            refusal(status, &cap, json!({}))
        });
        std::thread::scope(|scope| {
            scope.spawn(|| run_until_idle(desk.workspace(), &brain, &Bench::default()));
            seen.recv_timeout(Duration::from_secs(10)).unwrap();
            brain.control(BrainControl::SignOut, None);
            openrouter.connect(&brain);
            connected.send(()).unwrap();
        });
        let turn = desk.turn(0);
        assert_eq!(turn["reply"]["text"], "hi", "{status} {listed:?} {turn}");
        assert_eq!(openrouter.requests().len(), 2, "{status} {listed:?}");
    }
}

/// A file made in one job, so that the talk of the next one has a shorter form.
fn after_a_long_job(openrouter: &Pretend, brain: &Connection) -> Desk {
    let desk = Desk::new();
    desk.ask("A list", &[]);
    let mut first = true;
    openrouter.answer(move |_| {
        if !std::mem::take(&mut first) {
            return hi();
        }
        done(
            "response.completed",
            &[
                json!({"type":"function_call","call_id":"c1","name":"write_file",
                "arguments":r#"{"name":"list.txt","text":"rice"}"#}),
            ],
            0.0,
        )
    });
    run_until_idle(desk.workspace(), brain, &Bench::default());
    assert_eq!(desk.turn(0)["work"]["state"], "finished");
    desk.ask("And now?", &[]);
    desk
}

// Fault: the first model is busy or failing and the talk is too long for the
// others, or all of them find the whole talk too long and the first is busy or
// failing for the shorter one. The shorter talk is asked before anything is
// waited for, and when that is refused too the job waits and goes on by itself.
#[test]
fn the_shorter_talk_is_tried_before_waiting() {
    let full = |body: &Value| body.to_string().contains("function_call_output");
    for (status, code) in [(503, "busy"), (500, "offline")] {
        for (takes_short, long_for_all) in
            [(true, false), (false, false), (true, true), (false, true)]
        {
            let what = format!("{code} {takes_short} {long_for_all}");
            let openrouter = Pretend::new();
            let brain = openrouter.signed_in();
            let desk = after_a_long_job(&openrouter, &brain);
            openrouter.answer(move |body| match body["model"].as_str() {
                Some(GLM) if !(long_for_all && full(body)) => {
                    refusal(status, "Retry-After: 1\r\n", json!({}))
                }
                _ if takes_short && !full(body) => hi(),
                _ => refusal(400, "", json!({"error_type":"context_length_exceeded"})),
            });
            let before = openrouter.requests().len();
            run_until_idle(desk.workspace(), &brain, &Bench::default());
            let turn = desk.turn(1);
            let asked = openrouter.requests().split_off(before);
            assert!(full(&asked[0]) && !full(asked.last().unwrap()), "{what}");
            if takes_short {
                assert_eq!(turn["reply"]["text"], "hi", "{what}");
                continue;
            }
            assert_eq!(turn["work"]["trouble"]["code"], code, "{what} {turn}");
            // Hours later, with room again, nobody has to press anything.
            openrouter.answer(|_| hi());
            desk.clock.0.store(now_ms() + 36_000_000, Ordering::SeqCst);
            run_until_idle(desk.workspace(), &brain, &Bench::default());
            assert_eq!(desk.turn(1)["reply"]["text"], "hi", "{what}");
        }
    }
}

// Fault: the first message of a chat has grown too long for two models and the
// third is busy, failing or finds it too long as well. There is nothing to leave
// out, so no model is sent the same talk again: each request is one of the day's
// few.
#[test]
fn a_talk_with_nothing_to_leave_out_is_sent_once() {
    for (status, code) in [(503, "busy"), (500, "offline"), (413, "too_long")] {
        let openrouter = Pretend::new();
        let brain = openrouter.signed_in();
        let desk = Desk::new();
        desk.ask("Hello", &[]);
        openrouter.answer(move |body| match body["model"].as_str() {
            Some(GLM) => refusal(status, "Retry-After: 1\r\n", json!({})),
            _ => refusal(400, "", json!({"error_type":"context_length_exceeded"})),
        });
        run_until_idle(desk.workspace(), &brain, &Bench::default());
        let turn = desk.turn(0);
        assert_eq!(turn["work"]["trouble"]["code"], code, "{turn}");
        assert_eq!(openrouter.models_asked(), [GLM, GEMMA, FLINT], "{code}");
    }
}

/// The silences that are waited for, short here: of a model another can stand
/// in for, and of the last one.
const NEXT: Duration = Duration::from_millis(600);
const LAST: Duration = Duration::from_secs(3);
const BEAT: Duration = Duration::from_millis(100);
const REST: u64 = 10 * 60_000;

fn impatient(openrouter: &Pretend) -> Connection {
    let brain = openrouter.signed_in();
    brain.wait_for(NEXT, LAST);
    brain
}

/// Word that the request was taken and signs of life, and never an answer.
fn not_begun() -> Reply {
    let events = [
        json!({"type":"response.created"}),
        json!({"type":"response.queued"}),
        json!({"type":"response.in_progress"}),
        Value::Null,
    ];
    Reply::Paced(events.into_iter().cycle().take(200).collect(), BEAT)
}

/// An answer that comes after `beats` of `meanwhile`, longer than the shorter
/// silence.
fn late(meanwhile: Value) -> Reply {
    after(meanwhile, hi())
}

fn after(meanwhile: Value, reply: Reply) -> Reply {
    let Reply::Events(answer) = reply else {
        panic!("events");
    };
    let mut events = vec![meanwhile; 12];
    events.extend(answer);
    Reply::Paced(events, BEAT)
}

fn busy_for_ten_minutes(result: Result<Step, Trouble>, since: u64) {
    let Err(Trouble::Busy { until: Some(until) }) = result else {
        panic!("busy, not {result:?}");
    };
    assert!(until.0.abs_diff(since + REST) < 3_000, "{until:?}");
}

// Use: "lama sekali ya pakai openrouter free?" A model that says it took the
// request and then only that it is there is left for the next one, and is not
// waited for again in the steps after.
#[test]
fn a_model_that_does_not_begin_is_left_for_the_next_one() {
    for silent in [not_begun as fn() -> Reply, || Reply::Mute] {
        let openrouter = Pretend::new();
        let brain = impatient(&openrouter);
        openrouter.answer(move |body| match body["model"].as_str() {
            Some(GLM) => silent(),
            _ => hi(),
        });
        let started = Instant::now();
        assert_eq!(ask(&brain).unwrap().say, "hi");
        assert!(started.elapsed() >= NEXT && started.elapsed() < LAST);
        ask(&brain).unwrap();
        assert_eq!(openrouter.models_asked(), [GLM, GEMMA, GEMMA]);
    }
}

// Use: the same owner. A model that is reasoning is at work and is let go on.
#[test]
fn a_model_that_is_reasoning_is_waited_for() {
    let openrouter = Pretend::new();
    let brain = impatient(&openrouter);
    openrouter.answer(|_| late(json!({"type":"response.reasoning_text.delta","delta":"a"})));
    assert_eq!(ask(&brain).unwrap().say, "hi");
    assert_eq!(openrouter.models_asked(), [GLM]);
}

// Use: a slow day with free models. The last one that can do the job is given
// longer, so that the job can finish.
#[test]
fn the_last_model_is_waited_for_longer() {
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().listed = vec![FLINT];
    let brain = impatient(&openrouter);
    openrouter.answer(|_| late(Value::Null));
    assert_eq!(ask(&brain).unwrap().say, "hi");
}

// Use: the same day, when no model begins at all. Signs of life do not make the
// wait endless: each is left, then waited for longer once, and then the job
// waits until the first of them has rested.
#[test]
fn models_that_never_begin_end_the_step_as_busy() {
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().listed = vec![GLM, FLINT];
    let brain = impatient(&openrouter);
    openrouter.answer(|_| not_begun());
    let (before, started) = (now_ms(), Instant::now());
    assert_eq!(ask(&brain), Err(Trouble::Busy { until: None }));
    let took = started.elapsed();
    assert!(took >= NEXT + LAST && took < LAST * 2, "{took:?}");
    let last = before + (NEXT + LAST).as_millis() as u64;
    busy_for_ten_minutes(ask(&brain), last);
    assert_eq!(openrouter.models_asked(), [GLM, FLINT, GLM]);
    busy_for_ten_minutes(ask(&brain), last);
    assert_eq!(openrouter.requests().len(), 3);
}

/// A job through the loop, going on by itself as time passes. How it ended, and
/// the minutes it waited.
fn in_time(brain: &Connection, minutes: u64) -> (Desk, u64) {
    let desk = Desk::new();
    let begun = now_ms();
    desk.clock.0.store(begun, Ordering::SeqCst);
    desk.ask("Hello", &[]);
    let mut waited = 0;
    loop {
        run_until_idle(desk.workspace(), brain, &Bench::default());
        if waited == minutes || desk.turn(0)["work"]["trouble"].is_null() {
            return (desk, waited);
        }
        waited += 1;
        let now = begun + waited * 60_000 + 1;
        desk.clock.0.store(now, Ordering::SeqCst);
    }
}

// Use: "lama sekali ya pakai openrouter free?", on a day when the first model is
// slow and no other can do the job. The slow one is asked again a minute later
// and waited for, as when it is the only one.
#[test]
fn a_slow_model_does_the_job_when_no_other_can() {
    let others: Faults = vec![
        ("busy", || {
            refusal(
                429,
                "",
                json!({"limit_source":"upstream_provider_shared_pool"}),
            )
        }),
        ("too long", || {
            refusal(400, "", json!({"error_type":"context_length_exceeded"}))
        }),
        ("blocked", || {
            refusal(403, "", json!({"error_type":"content_policy_violation"}))
        }),
        ("a request it does not take", || refusal(400, "", json!({}))),
        ("gone", || refusal(404, "", json!({}))),
        ("a server error", || refusal(500, "", json!({}))),
        ("an empty answer", || done("response.completed", &[], 0.0)),
    ];
    let through = |what: &str, no: fn() -> Reply| {
        let openrouter = Pretend::new();
        let brain = impatient(&openrouter);
        openrouter.answer(move |body| match body["model"].as_str() {
            Some(GLM) => late(Value::Null),
            _ => no(),
        });
        let (desk, waited) = in_time(&brain, 40);
        let turn = desk.turn(0);
        assert_eq!(turn["reply"]["text"], "hi", "{what} {turn}");
        assert!(waited <= 1, "{what}: {waited} minutes");
        let asked = openrouter.models_asked();
        assert!(asked.len() <= 4, "{what}: {asked:?}");
        // It goes on with the one that did it, and is not left again.
        let before = asked.len();
        assert_eq!(ask(&brain).unwrap().say, "hi", "{what}");
        assert_eq!(openrouter.models_asked()[before..], [GLM], "{what}");
    };
    // Side by side, as each waits most of its time.
    std::thread::scope(|scope| {
        for (what, no) in others {
            scope.spawn(move || through(what, no));
        }
    });
}

// Use: the same day. Another model stood in for the slow one, and later in the
// job it cannot. The slow one goes on, and does not rest for ten minutes first.
#[test]
fn a_slow_model_goes_on_when_the_one_that_stood_in_cannot() {
    let openrouter = Pretend::new();
    let brain = impatient(&openrouter);
    let mut first = true;
    openrouter.answer(move |body| match body["model"].as_str() {
        Some(GLM) => late(Value::Null),
        Some(GEMMA) if std::mem::take(&mut first) => calls("{}"),
        _ => refusal(503, "", json!({"retry_after_seconds":3000})),
    });
    let (desk, waited) = in_time(&brain, 40);
    let turn = desk.turn(0);
    assert_eq!(
        (&turn["reply"]["text"], waited),
        (&json!("hi"), 1),
        "{turn}"
    );
    assert_eq!(openrouter.models_asked(), [GLM, GEMMA, GEMMA, FLINT, GLM]);
}

/// The one job of this desk, when no model could do it, and once more a minute
/// later, when those that had no room have rested.
fn a_minute_later(desk: &Desk, brain: &Connection, meanwhile: impl FnOnce()) -> Value {
    run_until_idle(desk.workspace(), brain, &Bench::default());
    let turn = desk.turn(0);
    assert_eq!(turn["work"]["trouble"]["code"], "busy", "{turn}");
    meanwhile();
    brain.end_rests();
    desk.clock.0.fetch_add(60_001, Ordering::SeqCst);
    run_until_idle(desk.workspace(), brain, &Bench::default());
    desk.turn(0)
}

// Use: the same day. The first model does not begin, and the others have no room
// for a moment. They say at once whether they have room again, so they are asked
// before anybody waits minutes for the silent one.
#[test]
fn who_had_no_room_is_asked_before_the_long_wait() {
    for (pace, began, order) in [
        ("careful", false, vec![GLM, GEMMA, FLINT, GEMMA]),
        ("quick", false, vec![SMALL, GEMMA, GLM, GEMMA]),
        // Another one stood in for a step, and then had no more room.
        ("careful", true, vec![GLM, GEMMA, GEMMA, FLINT, GEMMA]),
    ] {
        let openrouter = Pretend::new();
        let brain = impatient(&openrouter);
        let full = Arc::new(AtomicBool::new(true));
        let (silent, is_full, mut began) = (order[0], full.clone(), began);
        openrouter.answer(move |body| match body["model"].as_str() {
            Some(model) if model == silent => not_begun(),
            _ if std::mem::take(&mut began) => calls("{}"),
            _ if is_full.load(Ordering::SeqCst) => no_room(),
            _ => hi(),
        });
        let desk = Desk::new();
        send(&desk, 1, Some(pace));
        let turn = a_minute_later(&desk, &brain, || full.store(false, Ordering::SeqCst));
        assert_eq!(turn["reply"]["text"], "hi", "{turn}");
        assert_eq!(openrouter.models_asked(), order, "{pace}");
    }
}

// Use: the same day, and the others still have no room a minute later. The slow
// model is asked after them, within the requests of one step, and does the job.
// Its next step is asked of it first.
#[test]
fn a_slow_model_does_the_job_at_both_paces() {
    for (pace, order) in [
        ("careful", [GLM, GEMMA, FLINT, GEMMA, FLINT, GLM, GLM]),
        ("quick", [SMALL, GEMMA, GLM, GEMMA, GLM, SMALL, SMALL]),
    ] {
        let openrouter = Pretend::new();
        let brain = Arc::new(impatient(&openrouter));
        let (slow, rested, mut asked) = (order[0], brain.clone(), 0);
        openrouter.answer(move |body| {
            if body["model"] != slow {
                return no_room();
            }
            asked += 1;
            // Its steps take longer than the others rest.
            rested.end_rests();
            after(Value::Null, if asked < 3 { calls("{}") } else { hi() })
        });
        let desk = Desk::new();
        send(&desk, 1, Some(pace));
        let turn = a_minute_later(&desk, &brain, || {});
        assert_eq!(turn["reply"]["text"], "hi", "{turn}");
        assert_eq!(openrouter.models_asked(), order, "{pace}");
    }
}

// Use: the same day. A careful request left the silent model. A quick one finds
// no room for a moment, and is then answered by a quick model.
#[test]
fn a_quick_request_does_not_wait_for_a_model_that_a_careful_one_left() {
    let openrouter = Pretend::new();
    let brain = impatient(&openrouter);
    let full = Arc::new(AtomicBool::new(false));
    let is_full = full.clone();
    openrouter.answer(move |body| match body["model"].as_str() {
        Some(GLM) => not_begun(),
        _ if is_full.load(Ordering::SeqCst) => no_room(),
        _ => hi(),
    });
    assert_eq!(ask(&brain).unwrap().say, "hi");
    let desk = Desk::new();
    send(&desk, 1, Some("quick"));
    full.store(true, Ordering::SeqCst);
    let turn = a_minute_later(&desk, &brain, || full.store(false, Ordering::SeqCst));
    assert_eq!(turn["reply"]["text"], "hi", "{turn}");
    assert_eq!(
        openrouter.models_asked(),
        [GLM, GEMMA, SMALL, GEMMA, FLINT, SMALL]
    );
}

// Use: the same day. The first model stays silent for the long wait too. When it
// has rested it is left early again, as another does the job.
#[test]
fn a_model_that_stayed_silent_is_not_given_the_long_wait_again() {
    let openrouter = Pretend::new();
    let brain = impatient(&openrouter);
    let failing = Arc::new(AtomicBool::new(true));
    let fails = failing.clone();
    openrouter.answer(move |body| match body["model"].as_str() {
        Some(GLM) => not_begun(),
        _ if fails.load(Ordering::SeqCst) => refusal(500, "", json!({})),
        _ => hi(),
    });
    assert_eq!(ask(&brain), Err(Trouble::Failed));
    failing.store(false, Ordering::SeqCst);
    assert_eq!(ask(&brain).unwrap().say, "hi");
    brain.end_rests();
    let started = Instant::now();
    assert_eq!(ask(&brain).unwrap().say, "hi");
    assert!(started.elapsed() < LAST, "{:?}", started.elapsed());
    assert_eq!(
        openrouter.models_asked(),
        [GLM, GEMMA, FLINT, GLM, GEMMA, GLM, GEMMA]
    );
}

// Use: the last free requests of a day, with a slow first model. Leaving it
// would use up what is left without an answer.
#[test]
fn a_slow_model_is_not_left_with_the_last_requests_of_the_day() {
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().left = 2;
    let brain = impatient(&openrouter);
    openrouter.answer(|_| late(Value::Null));
    assert_eq!(ask(&brain).unwrap().say, "hi");
    assert_eq!(openrouter.models_asked(), [GLM]);
}

// Use: a person asks for a file. The model began and writes the file as one
// call, during which only signs of life come. It is at work and is not left.
#[test]
fn a_model_that_has_begun_is_waited_for_longer() {
    let openrouter = Pretend::new();
    let brain = impatient(&openrouter);
    let begun = [
        json!({"type":"response.created"}),
        json!({"type":"response.reasoning_text.delta","delta":"a"}),
        json!({"type":"response.output_item.added","item":{"type":"function_call"}}),
    ];
    let writing = begun.clone();
    openrouter.answer(move |_| {
        let Reply::Events(answer) = calls("{}") else {
            panic!("events");
        };
        let mut events = writing.to_vec();
        events.extend(vec![Value::Null; 10]);
        events.extend(answer);
        Reply::Paced(events, BEAT)
    });
    assert_eq!(ask(&brain).unwrap().calls.len(), 1);
    assert_eq!(openrouter.models_asked(), [GLM]);

    // One that never goes on is left all the same.
    openrouter.answer(move |body| match body["model"].as_str() {
        Some(GLM) => Reply::Paced([begun.to_vec(), vec![Value::Null; 100]].concat(), BEAT),
        _ => hi(),
    });
    let started = Instant::now();
    assert_eq!(ask(&brain).unwrap().say, "hi");
    assert!(started.elapsed() >= LAST && started.elapsed() < LAST * 2);
    assert_eq!(openrouter.models_asked(), [GLM, GLM, GEMMA]);
}

// Use: a slow day, with a photo to look at. The one model that sees it is the
// last that can do the job.
#[test]
fn the_only_model_that_sees_the_pictures_is_waited_for_longer() {
    let openrouter = Pretend::new();
    let brain = impatient(&openrouter);
    openrouter.answer(|_| late(Value::Null));
    assert_eq!(next(&brain, &looked()).unwrap().say, "hi");
    assert_eq!(openrouter.models_asked(), [GEMMA]);
}

// Use: a slow day. The last request a step may send is given longer, although
// a model is left.
#[test]
fn the_last_request_of_a_step_is_waited_for_longer() {
    let openrouter = Pretend::new();
    openrouter.world.lock().unwrap().listed = vec![GLM, FLINT, THIRD, FOURTH];
    let brain = impatient(&openrouter);
    brain.use_models(&FOUR);
    openrouter.answer(|body| match body["model"].as_str() {
        Some(THIRD) => late(Value::Null),
        _ => not_begun(),
    });
    assert_eq!(ask(&brain).unwrap().say, "hi");
    assert_eq!(openrouter.models_asked(), [GLM, FLINT, THIRD]);
}

/// Sends a message at this pace, or without one as an older app does.
fn send(desk: &Desk, number: u64, pace: Option<&str>) {
    let mut request = desk::message(number, "Hello", &[]);
    if let Some(pace) = pace {
        request["pace"] = pace.into();
    }
    let reply = desk.request(&request);
    assert_eq!(reply["status"], "ok", "{reply}");
}

fn no_room() -> Reply {
    refusal(
        429,
        "",
        json!({"limit_source":"upstream_provider_shared_pool"}),
    )
}

// Use: "lama sekali ya pakai openrouter free?" Whoever chooses Quick is answered
// by the quick models first. Careful, and an app that sends no pace, get the
// order there was. No step costs more requests than before.
#[test]
fn a_quick_request_asks_the_quick_models_first() {
    for (pace, order) in [
        (Some("quick"), [SMALL, GEMMA, GLM]),
        (Some("careful"), [GLM, GEMMA, FLINT]),
        (None, [GLM, GEMMA, FLINT]),
    ] {
        let openrouter = Pretend::new();
        let brain = openrouter.signed_in();
        openrouter.answer(|_| no_room());
        let desk = Desk::new();
        send(&desk, 1, pace);
        run_until_idle(desk.workspace(), &brain, &Bench::default());
        assert_eq!(openrouter.models_asked(), order, "{pace:?}");
        // The two of Google are run by the company the person was told of.
        for body in openrouter.requests() {
            let model = body["model"].as_str().unwrap();
            if [SMALL, GEMMA].contains(&model) {
                assert_eq!(body["provider"]["only"], json!(["google-ai-studio"]));
                assert_eq!(body["provider"]["data_collection"], "deny");
                assert_eq!(body["provider"]["max_price"]["prompt"], 0);
            }
        }
    }
}

// Use: the program ends between the message and the work on it, and the next
// message is sent at another pace. Each job has the pace of its own message.
#[test]
fn the_pace_is_that_of_the_message_also_after_a_restart() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    let mut desk = Desk::new();
    send(&desk, 1, Some("quick"));
    send(&desk, 2, None);
    desk.reopen();
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert_eq!(openrouter.models_asked(), [SMALL, GLM]);
}

/// A step, with what was given of its words: a null where they were taken back.
fn written(brain: &Connection) -> (Result<Step, Trouble>, Value) {
    let given = Mutex::new(Vec::new());
    let note = |words: Option<&str>| {
        let mut given = given.lock().unwrap();
        // Taking back nothing says nothing.
        if words.is_some() || given.last().is_some_and(|last| *last != Value::Null) {
            given.push(json!(words));
        }
    };
    let talk = [person()];
    let step = brain.next_at(Pace::Careful, "Be Sandy.", &talk, &[tool()], &Never, &note);
    (step, given.into_inner().unwrap().into())
}

fn delta(item: u8, text: &str) -> Value {
    json!({"type":"response.output_text.delta","output_index":item,"delta":text})
}

// Use: "lama sekali ya pakai openrouter free?" The words of the answer are given
// as they come, and nothing else of the reply: not what the model thinks, and
// not what it says on the way to its answer.
#[test]
fn the_words_of_an_answer_are_given_as_they_come() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|_| {
        let item = |phase: &str| {
            json!({"type":"response.output_item.added","item":
                {"type":"message","phase":phase}})
        };
        let Reply::Events(end) = done("response.completed", &[says("Rice is"), says("out")], 0.0)
        else {
            panic!("events");
        };
        let mut events = vec![
            json!({"type":"response.created"}),
            json!({"type":"response.reasoning_text.delta","delta":"THINKS"}),
            json!({"type":"response.reasoning_summary_text.delta","delta":"THINKS"}),
            item("commentary"),
            delta(1, "LOOKING"),
            item("final_answer"),
            delta(2, "Rice"),
            delta(2, " is"),
            delta(3, "out"),
        ];
        events.extend(end);
        Reply::Events(events)
    });
    let (step, given) = written(&brain);
    assert_eq!(step.unwrap().say, "Rice is\n\nout");
    assert_eq!(given, json!(["Rice", " is", "\n\n", "out"]));
}

// Fault: a model stops in the middle of its answer, or asks for a tool after
// some words. What it said is taken back, before another one is heard.
#[test]
fn words_that_are_no_answer_are_taken_back() {
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|body| match body["model"].as_str() {
        // The stream ends without its closing event.
        Some(GLM) => Reply::Events(vec![delta(0, "Rice")]),
        Some(GEMMA) => Reply::Events(vec![
            delta(0, "Tea"),
            json!({"type":"response.failed","response":{"error":{"code":"server_error"}}}),
        ]),
        _ => {
            let call = json!({"type":"function_call","call_id":"c1","name":"list_files","arguments":"{}"});
            let mut events = vec![
                delta(0, "Let me look."),
                json!({"type":"response.output_item.added","item":{"type":"function_call","name":"list_files"}}),
                delta(2, "LATE"),
            ];
            let Reply::Events(end) = done("response.completed", &[call], 0.0) else {
                panic!("events");
            };
            events.extend(end);
            Reply::Events(events)
        }
    });
    let (step, given) = written(&brain);
    assert_eq!(step.unwrap().calls.len(), 1);
    assert_eq!(
        given,
        json!(["Rice", null, "Tea", null, "Let me look.", null])
    );
    // And when none of them gives a step.
    openrouter.answer(|_| Reply::Events(vec![delta(0, "Rice")]));
    let (step, given) = written(&brain);
    assert!(step.is_err());
    assert_eq!(given.as_array().unwrap().last(), Some(&Value::Null));
}

// Use: the person presses Stop while words come without a pause.
#[test]
fn stop_is_heard_while_words_come() {
    struct Pressed(Instant);
    impl Cancellation for Pressed {
        fn cancelled(&self) -> bool {
            self.0.elapsed() > Duration::from_millis(500)
        }
    }
    let openrouter = Pretend::new();
    let brain = openrouter.signed_in();
    openrouter.answer(|_| Reply::Paced(vec![delta(0, "la "); 3_000], Duration::from_millis(2)));
    let words = AtomicUsize::new(0);
    let note = |given: Option<&str>| {
        words.fetch_add(given.map_or(0, str::len), Ordering::SeqCst);
    };
    let begun = Instant::now();
    let step = brain.next_at(
        Pace::Careful,
        "Be Sandy.",
        &[person()],
        &[tool()],
        &Pressed(begun),
        &note,
    );
    assert!(step.is_err());
    assert!(begun.elapsed() < Duration::from_millis(1_500));
    assert!(words.load(Ordering::SeqCst) > 0);
}
