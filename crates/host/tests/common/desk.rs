//! One workspace, a prepared brain and tools that only move files around.
#[path = "upload.rs"]
pub mod upload;

use sandy_core::agent::{Call, Opened, Outcome, ToolSpec, Tools};
use sandy_core::policy::address::Address;
use sandy_core::policy::gate::Kind;
use sandy_core::policy::internet::Reach;
use sandy_core::ports::{Cancellation, Clock, Session, UnixMillis};
use sandy_host::workspace::{Workspace, open_workspace};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone)]
pub struct TestClock(pub Arc<AtomicU64>);
impl Clock for TestClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(self.0.load(Ordering::SeqCst))
    }
}

type Program = Box<dyn Fn(&Path, &Call, &dyn Cancellation) -> Option<Outcome> + Send + Sync>;

/// `read_file {path}`, `write_file {name, text}` and the others, which do what
/// the test says: `run_program {}`, `search_web {words}`, `open_address
/// {address}` and `post_form {}`, which does not say what it wants from the
/// internet. A file that starts with "damaged" does not open.
#[derive(Default)]
pub struct Bench {
    /// Every call that ran, as "tool id".
    pub ran: Mutex<Vec<String>>,
    pub program: Option<Program>,
}
impl Bench {
    pub fn running(
        program: impl Fn(&Path, &Call, &dyn Cancellation) -> Option<Outcome> + Send + Sync + 'static,
    ) -> Self {
        Self {
            ran: Mutex::default(),
            program: Some(Box::new(program)),
        }
    }
    pub fn ran(&self) -> Vec<String> {
        self.ran.lock().unwrap().clone()
    }
}
pub fn done(text: &str, made: &[&str]) -> Outcome {
    Outcome::Done {
        text: text.into(),
        pictures: Vec::new(),
        made: made.iter().map(|name| name.to_string()).collect(),
        unread: Vec::new(),
        web: None,
    }
}
impl Tools for Bench {
    fn specs(&self) -> Vec<ToolSpec> {
        [
            ("read_file", Kind::Read),
            ("write_file", Kind::Write),
            ("run_program", Kind::Run),
            ("send_mail", Kind::Send),
            ("search_web", Kind::Internet),
            ("open_address", Kind::Internet),
            ("post_form", Kind::Internet),
        ]
        .map(|(name, kind)| ToolSpec {
            name: name.into(),
            description: name.into(),
            parameters: json!({"type":"object"}),
            kind,
        })
        .into()
    }
    fn about(&self, _folder: &Path, call: &Call) -> Vec<String> {
        ["path", "name"]
            .into_iter()
            .filter_map(|key| call.arguments[key].as_str())
            // Like the real tools, a read names no draft.
            .filter(|path| {
                call.tool != "read_file" || !(path.starts_with("out/") || path.starts_with("work/"))
            })
            .map(|path| path.rsplit('/').next().unwrap_or(path).into())
            .collect()
    }
    fn reaches(&self, call: &Call) -> Result<Option<Reach>, String> {
        let text = |key: &str| call.arguments[key].as_str().unwrap_or_default();
        Ok(match call.tool.as_str() {
            "search_web" => Some(Reach::Search {
                words: text("words").into(),
            }),
            "open_address" => Some(Reach::Open(Address::parse(text("address"))?)),
            _ => None,
        })
    }
    fn run(&self, folder: &Path, call: &Call, stop: &dyn Cancellation) -> Outcome {
        self.ran
            .lock()
            .unwrap()
            .push(format!("{} {}", call.tool, call.id));
        let text = |key: &str| call.arguments[key].as_str().unwrap_or_default();
        match call.tool.as_str() {
            "read_file" => match std::fs::read_to_string(folder.join(text("path"))) {
                Ok(text) => done(&text, &[]),
                Err(_) => Outcome::Refused("There is no such file.".into()),
            },
            "write_file" => {
                std::fs::write(folder.join("out").join(text("name")), text("text")).unwrap();
                done("saved", &[text("name")])
            }
            _ => self
                .program
                .as_ref()
                .and_then(|program| program(folder, call, stop))
                .unwrap_or_else(|| done("ran", &[])),
        }
    }
    fn open(&self, file: &Path, _stop: &dyn Cancellation) -> Result<Opened, String> {
        if std::fs::read(file).unwrap().starts_with(b"damaged") {
            return Err("It is damaged.".into());
        }
        let text = file.extension().is_some_and(|end| end == "txt");
        Ok(Opened {
            media_type: if text {
                "text/plain".into()
            } else {
                "application/octet-stream".into()
            },
            pages: None,
        })
    }
}

pub struct Desk {
    pub temp: tempfile::TempDir,
    pub clock: TestClock,
    pub(super) workspace: Option<Workspace>,
    open: fn(&Path, TestClock) -> Workspace,
    sent: AtomicU64,
}
impl Desk {
    pub fn new() -> Self {
        Self::with_open(|path, clock| open_workspace(path, clock).unwrap())
    }
    pub fn with_open(open: fn(&Path, TestClock) -> Workspace) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let mut desk = Self {
            temp,
            clock: TestClock(Arc::new(AtomicU64::new(1_000_000))),
            workspace: None,
            open,
            sent: AtomicU64::new(1),
        };
        desk.reopen();
        desk
    }
    pub fn at(root: &Path) -> Workspace {
        open_workspace(root, TestClock(Arc::new(AtomicU64::new(1_000_000)))).unwrap()
    }
    pub fn root(&self) -> PathBuf {
        self.temp.path().join("workspace")
    }
    pub fn workspace(&self) -> &Workspace {
        self.workspace.as_ref().unwrap()
    }
    pub fn close(&mut self) {
        self.workspace = None;
    }
    pub fn reopen(&mut self) {
        self.workspace = None;
        self.workspace = Some((self.open)(&self.root(), self.clock.clone()));
    }
    pub fn request(&self, request: &Value) -> Value {
        exchange(self.workspace(), request)
    }
    /// Sends a message with these files and returns the reply to it.
    pub fn say(&self, text: &str, files: &[(&str, &[u8])]) -> Value {
        let number = self.sent.fetch_add(1, Ordering::SeqCst);
        self.request(&message(number, text, files))
    }
    pub fn upload(&self, name: &str, bytes: &[u8]) {
        let reply = self.request(&put(name, bytes));
        assert_eq!(reply["input"]["state"], "available", "{reply}");
    }
    /// A message whose files have arrived.
    pub fn ask(&self, text: &str, files: &[(&str, &[u8])]) -> Value {
        let number = self.sent.load(Ordering::SeqCst);
        for (at, (name, bytes)) in files.iter().enumerate() {
            let mut request = put(name, bytes);
            request["itemId"] = item(number, at).into();
            assert_eq!(self.request(&request)["status"], "ok");
        }
        let reply = self.say(text, files);
        assert_eq!(reply["status"], "ok", "{reply}");
        reply
    }
    pub fn chat(&self) -> Value {
        self.request(
            &json!({"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"}),
        )["chat"]
            .clone()
    }
    pub fn turns(&self) -> Vec<Value> {
        self.chat()["turns"].as_array().unwrap().clone()
    }
    pub fn turn(&self, number: usize) -> Value {
        self.turns()[number].clone()
    }
    pub fn control(&self, number: usize, control: &str) -> Value {
        let work = self.turn(number)["work"].clone();
        let command = self.sent.fetch_add(1, Ordering::SeqCst);
        self.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":format!("control{command}"),"authorityGeneration":"1","workId":work["workId"],"expectedRevision":work["revision"],"control":control}))
    }
    /// What the person would send to answer the open question `at` of a message.
    pub fn answer_to(&self, number: usize, at: usize, answer: &str) -> Value {
        let work = self.turn(number)["work"].clone();
        let command = self.sent.fetch_add(1, Ordering::SeqCst);
        json!({"protocol":{"major":1,"minor":0},"operation":"AnswerQuestion","commandId":format!("answer{command}"),"authorityGeneration":"1","questionId":work["questions"][at]["questionId"],"expectedRevision":work["revision"],"answer":answer})
    }
    /// Answers the first open question of a message.
    pub fn answer(&self, number: usize, answer: &str) -> Value {
        self.request(&self.answer_to(number, 0, answer))
    }
    /// Turns searching on or off in the menu.
    pub fn search(&self, allow: bool) -> Value {
        self.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ControlSearch","authorityGeneration":"1","allow":allow}))
    }
    pub fn file_bytes(&self, file: &Value) -> Vec<u8> {
        let reply = self.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ReadFile","fileId":file["fileId"],"offset":0,"length":32768}));
        decode(reply["data"].as_str().unwrap())
    }
    pub fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.root().join("state/workspace.db")).unwrap()
    }
    pub fn folders(&self) -> usize {
        std::fs::read_dir(self.root().join("jobs")).unwrap().count()
    }
}
pub fn exchange(workspace: &Workspace, request: &Value) -> Value {
    serde_json::to_value(workspace.submit(&Session::owner(), &serde_json::to_vec(request).unwrap()))
        .unwrap()
}
fn item(message: u64, file: usize) -> String {
    format!("item{message}-{file}")
}
pub fn put(name: &str, bytes: &[u8]) -> Value {
    let mut request = upload::put(name, bytes, 0, bytes.len());
    request["name"] = name.into();
    request
}
pub fn message(number: u64, text: &str, files: &[(&str, &[u8])]) -> Value {
    let mut request = upload::message(&format!("cmd{number}"), text, None);
    for (at, (name, bytes)) in files.iter().enumerate() {
        let mut part = upload::attachment(&item(number, at), bytes);
        part["name"] = (*name).into();
        request["parts"].as_array_mut().unwrap().push(part);
    }
    request
}
fn decode(text: &str) -> Vec<u8> {
    let (mut bits, mut held, mut out) = (0u32, 0, Vec::new());
    for c in text.bytes().filter(|c| *c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        bits = (bits << 6) | u32::from(value);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    out
}
