//! The AI programs on this computer as Sandy's brain. The programs are
//! stand-ins the test wrote itself; the fence around them is that of macOS.
#![cfg(target_os = "macos")]

use sandy_core::agent::{Brain, Entry, Step, ToolSpec, Trouble};
use sandy_core::policy::gate::Kind;
use sandy_core::ports::{Cancellation, Clock, UnixMillis};
use sandy_core::protocol::{Query, Reply};
use sandy_core::protocol_chat::{Assistant, AssistantState, BrainMaker, BrainState};
use sandy_host::agents::kept;
use sandy_host::brains::{Connection, Simulation};
use sandy_host::workspace::open_workspace;
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(1234)
    }
}

struct Never;

impl Cancellation for Never {
    fn cancelled(&self) -> bool {
        false
    }
}

struct Computer {
    folder: tempfile::TempDir,
}

impl Computer {
    fn new() -> Self {
        let computer = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        fs::create_dir_all(computer.path("home/Desktop")).unwrap();
        fs::create_dir_all(computer.path("root")).unwrap();
        computer
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().canonicalize().unwrap().join(name)
    }

    /// A program that speaks the protocol. `new` answers a new conversation and
    /// `prompt` a question, both with `$id` for the number asked with.
    fn program(&self, name: &str, new: &str, prompt: &str) {
        let path = self.path("home/.local/bin").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = format!(
            r#"#!/bin/sh
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -E 's/^\{{"id":([0-9]+).*/\1/')
  case "$line" in
    *'"method":"initialize"'*) echo '{{"id":'$id',"result":{{"protocolVersion":1}}}}' ;;
    *'"method":"session/new"'*) {new} ;;
    *'"method":"session/prompt"'*) {prompt} ;;
  esac
done
"#
        );
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn connection(&self) -> Connection {
        let folder = self.path("sandy");
        let connection = Connection::simulated(
            &folder,
            Simulation::Services,
            "http://127.0.0.1:9",
            Box::new(|| {}),
        )
        .unwrap();
        connection.on_computer(self.path("home"), self.path("root"));
        connection
    }
}

const OPENS: &str = r#"echo '{"id":'$id',"result":{"sessionId":"one"}}'"#;
const CLOSED: &str = r#"echo '{"id":'$id',"error":{"code":-32000,"message":"Sign in first"}}'"#;
const FULL: &str = r#"echo '{"id":'$id',"error":{"code":-32603,"message":"Usage limit reached"}}'"#;

fn says(words: &str) -> String {
    format!(
        r#"echo '{{"method":"session/update","params":{{"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"{words}"}}}}}}}}'
      echo '{{"id":'$id',"result":{{"stopReason":"end_turn"}}}}'"#
    )
}

fn next(connection: &Connection) -> Result<Step, Trouble> {
    let talk = [Entry::Person {
        text: "Halo".into(),
        files: Vec::new(),
    }];
    let tools = [ToolSpec {
        name: "write_file".into(),
        description: "Writes a text file".into(),
        parameters: json!({"type":"object"}),
        kind: Kind::Write,
    }];
    connection.next("Rules", &talk, &tools, &Never)
}

fn until(connection: &Connection, one: Assistant, state: AssistantState) {
    let started = Instant::now();
    loop {
        let seen = connection.view().assistants.unwrap_or_default();
        let now = seen.iter().find(|view| view.assistant == one);
        if now.is_some_and(|view| view.state == state) {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "{now:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// Owner: Sandy sees by itself which AI programs are here and which can be used.
#[test]
fn looking_tells_what_is_here_and_who_is_signed_in() {
    let computer = Computer::new();
    let asked = computer.path("home/.kimi/asked");
    let marks = format!(": > '{}'", asked.display());
    computer.program("kimi", OPENS, &marks);
    computer.program("qwen", CLOSED, &marks);
    let connection = computer.connection();
    assert_eq!(connection.view().assistants, Some(Vec::new()));
    connection.look();
    until(&connection, Assistant::Kimi, AssistantState::Ready);
    until(&connection, Assistant::Qwen, AssistantState::SignedOut);
    until(&connection, Assistant::Mistral, AssistantState::Missing);
    assert!(!asked.exists(), "something was sent to an AI");
    assert!(matches!(connection.state(), BrainState::Missing { .. }));
}

// Fault, seen on 28 December 2026 in the app itself: an empty chat kept the
// same revision while the programs were found, so the window never said so.
#[test]
fn an_empty_chat_tells_the_window_what_was_found() {
    let computer = Computer::new();
    let workspace = open_workspace(&computer.path("workspace"), FixedClock).unwrap();
    let brain = workspace.brain();
    brain.on_computer(computer.path("home"), computer.path("root"));
    let session = workspace.local_session().unwrap();
    let revision = || {
        let channel_id = "general".into();
        match workspace.query(&session, Query::GetChat { channel_id }) {
            Reply::Chat { chat, .. } => chat.revision,
            _ => panic!("no chat"),
        }
    };
    let before = revision();
    brain.look();
    until(brain, Assistant::Kimi, AssistantState::Missing);
    let found = revision();
    assert_ne!(before, found);
    assert_eq!(found, revision());
}

/// Presses import, and waits for what comes of it.
fn recall(computer: &Computer, ask: &str) -> serde_json::Value {
    let open = open_workspace(&computer.path("workspace"), FixedClock);
    let workspace = open.unwrap();
    let brain = workspace.brain();
    brain.on_computer(computer.path("home"), computer.path("root"));
    let session = workspace.local_session().unwrap();
    let chat = || {
        let channel_id = "general".into();
        match workspace.query(&session, Query::GetChat { channel_id }) {
            Reply::Chat { chat, .. } => serde_json::to_value(chat).unwrap(),
            _ => panic!("no chat"),
        }
    };
    let request = json!({"protocol":{"major":1,"minor":0},"operation":"ControlMemory",
        "authorityGeneration":chat()["authorityGeneration"],"source":"gemini_app","text":"","ask":ask});
    let reply = workspace.submit(&session, &serde_json::to_vec(&request).unwrap());
    let reply = serde_json::to_value(reply).unwrap();
    assert_eq!(reply["status"], "ok", "{reply}");
    let started = Instant::now();
    loop {
        let now = chat();
        if now["recalls"][0]["state"] != "working" {
            return now;
        }
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
}

// Owner, 30 December: "tinggal button click import gitu … langsung jalankan prompt
// ketika klik, loading dan success import … sesuaikan dengan bahasanya user".
#[test]
fn one_press_brings_what_a_program_kept() {
    let computer = Computer::new();
    let asked = computer.path("home/.gemini/asked");
    let answers = format!(
        "printf '%s' \"$line\" > '{}'; {}",
        asked.display(),
        says("Tinggal di Bandung")
    );
    computer.program("gemini", OPENS, &answers);
    // Nothing is asked of a program that kept nothing.
    let chat = recall(&computer, "Apa yang kamu ingat?");
    assert_eq!(chat["recalls"][0]["state"], "nothing");
    assert!(!asked.exists());

    fs::create_dir_all(computer.path("home/.gemini")).unwrap();
    fs::write(computer.path("home/.gemini/GEMINI.md"), "Rumah: Bandung").unwrap();
    let chat = recall(&computer, "Apa yang kamu ingat?");
    assert_eq!(chat["recalls"], serde_json::Value::Null);
    assert_eq!(chat["memory"][0]["source"], "gemini_app");
    assert_eq!(chat["memory"][0]["text"], "Tinggal di Bandung");
    let asked = fs::read_to_string(asked).unwrap();
    assert!(asked.contains("Apa yang kamu ingat?") && asked.contains("Rumah: Bandung"));

    // Fault: the plan of the owner's ChatGPT was used up that week.
    computer.program("gemini", OPENS, FULL);
    let chat = recall(&computer, "Apa yang kamu ingat?");
    assert_eq!(chat["recalls"][0]["state"], "limit");
    assert_eq!(chat["memory"][0]["text"], "Tinggal di Bandung");
}

// Use: the forms in which Claude Code and Codex kept their talks on the owner's
// computer on 30 December 2026. Only the person's own words are of use.
#[test]
fn the_talks_of_a_program_give_the_words_of_the_person() {
    let computer = Computer::new();
    let write = |name: &str, lines: &[serde_json::Value]| {
        let path = computer.path("home").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let lines: Vec<String> = lines.iter().map(ToString::to_string).collect();
        fs::write(path, lines.join("\n")).unwrap();
    };
    write(
        ".claude/projects/one/a.jsonl",
        &[
            json!({"type":"user","message":{"role":"user","content":"Buatkan undangan rapat"}}),
            json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"RAHASIA"}]}}),
            json!({"type":"user","isMeta":true,"message":{"role":"user","content":"BUKAN"}}),
            json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"JAWABAN"}]}}),
        ],
    );
    write(
        ".codex/sessions/2026/12/30/b.jsonl",
        &[
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>MESIN</environment_context>"}]}}),
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Rapikan tabel ini"}]}}),
        ],
    );
    use sandy_core::protocol_chat::MemorySource as From;
    let claude = kept(From::ClaudeApp, &computer.path("home"));
    assert!(claude.contains("Buatkan undangan rapat"), "{claude}");
    for other in ["RAHASIA", "BUKAN", "JAWABAN", "Rapikan"] {
        assert!(!claude.contains(other), "{claude}");
    }
    let codex = kept(From::ChatgptApp, &computer.path("home"));
    assert!(codex.contains("Rapikan tabel ini") && !codex.contains("MESIN"));
}

// Owner: several are chosen, and the next stands in when the first is used up.
// The choice stays after the program starts again.
#[test]
fn the_next_chosen_program_stands_in() {
    let computer = Computer::new();
    computer.program("kimi", OPENS, FULL);
    let call = r#"{\"say\":\"\",\"calls\":[{\"tool\":\"write_file\",\"arguments\":{\"path\":\"out/a.txt\"}}]}"#;
    computer.program("qwen", OPENS, &says(call));
    let connection = computer.connection();
    connection
        .choose(vec![Assistant::Kimi, Assistant::Qwen])
        .unwrap();
    let step = next(&connection).unwrap();
    assert_eq!(step.calls[0].arguments["path"], "out/a.txt");

    let again = computer.connection();
    assert_eq!(again.view().chosen, [Assistant::Kimi, Assistant::Qwen]);
    assert!(matches!(
        again.state(),
        BrainState::Ready {
            with: BrainMaker::Installed,
            ..
        }
    ));
    again.choose(vec![Assistant::Kimi]).unwrap();
    assert_eq!(next(&again), Err(Trouble::Limit { until: None }));
}

// Misuse: the person takes an AI off the list while another one, or that one, is
// at work. From then on it gets nothing of the conversation.
#[test]
fn a_program_taken_off_the_list_is_asked_nothing_more() {
    for kept in [Assistant::Kimi, Assistant::Qwen] {
        let computer = Computer::new();
        let own = computer.path("home/.kimi");
        fs::create_dir_all(&own).unwrap();
        let waits = format!(
            ": > \"$HOME/.kimi/asked\"; while [ ! -f \"$HOME/.kimi/go\" ]; do sleep 0.05; done; {FULL}"
        );
        computer.program("kimi", OPENS, &waits);
        computer.program("qwen", OPENS, &says(r#"{\"say\":\"Halo\",\"calls\":[]}"#));
        let connection = computer.connection();
        connection
            .choose(vec![Assistant::Kimi, Assistant::Qwen])
            .unwrap();
        let step = std::thread::scope(|scope| {
            let step = scope.spawn(|| next(&connection));
            let until = Instant::now() + Duration::from_secs(20);
            while !own.join("asked").exists() {
                assert!(Instant::now() < until, "the first was not asked");
                std::thread::sleep(Duration::from_millis(10));
            }
            connection.choose(vec![kept]).unwrap();
            if kept == Assistant::Kimi {
                fs::write(own.join("go"), "").unwrap();
            }
            step.join().unwrap()
        });
        match kept {
            Assistant::Kimi => assert_eq!(step, Err(Trouble::Limit { until: None })),
            _ => assert_eq!(step.unwrap().say, "Halo"),
        }
    }
}

// Owner, 28 December 2026: the setup acts instead of giving instructions. What
// is opened starts the program itself, at its sign-in.
#[test]
fn the_sign_in_is_opened_ready_to_use() {
    let computer = Computer::new();
    let connection = computer.connection();
    let missing = connection.sign_in_door(Assistant::Goose);
    assert_eq!(missing.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    let program = computer.path("home/.local/bin/goose");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    let told = computer.path("told");
    let text = format!("#!/bin/sh\necho \"$@\" > '{}'\n", told.display());
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let door = connection.sign_in_door(Assistant::Goose).unwrap();
    assert_eq!(door.extension().unwrap(), "command");
    let mode = fs::metadata(&door).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    assert!(!told.exists(), "it was started before the person saw it");
    let ran = std::process::Command::new(&door).status().unwrap();
    assert!(ran.success());
    assert_eq!(fs::read_to_string(told).unwrap(), "configure\n");
}

// Owner, 28 December 2026: "Install" opens a Terminal window that installs the
// AI, not a website. A stand-in answers in the place of the maker's address.
#[test]
fn a_program_is_installed_and_goes_on_to_its_sign_in() {
    let computer = Computer::new();
    let connection = computer.connection();
    let web = computer.path("home/.local/bin/curl");
    fs::create_dir_all(web.parent().unwrap()).unwrap();
    let serve = |script: &str| {
        fs::write(&web, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&web, fs::Permissions::from_mode(0o755)).unwrap();
    };
    let run = |door: &PathBuf| {
        std::process::Command::new(door)
            .env("HOME", computer.path("home"))
            .env("TERM", "xterm")
            .output()
            .unwrap()
    };
    let told = computer.path("told");

    // Fault: no connection. The sign-in of a program that is not there is not
    // started, and the window stays with the reason.
    serve("echo 'no connection' >&2; exit 6");
    let door = connection.install_door(Assistant::Goose).unwrap();
    assert!(!told.exists() && !computer.path("home/.local/bin/goose").exists());
    let ran = run(&door);
    assert!(!ran.status.success());
    assert_eq!(ran.stderr, b"no connection\n");
    let said = String::from_utf8(ran.stdout).unwrap();
    assert!(said.contains("github.com/aaif-goose/goose"), "{said}");

    let program = format!("#!/bin/sh\necho \"$@\" >> '{}'\n", told.display());
    serve(&format!(
        "cat <<'END'\ncat > ~/.local/bin/goose <<'IN'\n{program}IN\nchmod 755 ~/.local/bin/goose\nEND"
    ));
    assert!(run(&door).status.success());
    assert_eq!(fs::read_to_string(&told).unwrap(), "configure\n");

    // Misuse: "Install" pressed again. It is there, so only the sign-in opens.
    serve("exit 6");
    let door = connection.install_door(Assistant::Goose).unwrap();
    assert!(run(&door).status.success());

    // DeepSeek has no command of its own: the app opens the maker's page.
    let none = connection.install_door(Assistant::Deepseek);
    assert_eq!(none.unwrap_err().kind(), std::io::ErrorKind::NotFound);
}

// Fault: the person was signed out of the only one chosen. The work waits for
// them instead of failing over and over.
#[test]
fn a_program_that_is_signed_out_is_said_to_be() {
    let computer = Computer::new();
    computer.program("kimi", CLOSED, FULL);
    let connection = computer.connection();
    connection.look();
    until(&connection, Assistant::Kimi, AssistantState::SignedOut);
    connection.choose(vec![Assistant::Kimi]).unwrap();
    assert_eq!(next(&connection), Err(Trouble::SignedOut));
    assert!(!connection.ready());
}

// Misuse: a program goes for the person's files or Sandy's by itself.
#[test]
fn a_program_reaches_no_file_of_the_person() {
    let computer = Computer::new();
    let note = computer.path("home/Desktop/note.txt");
    fs::write(&note, "KANARI").unwrap();
    let left = computer.path("home/left.txt");
    let own = computer.path("sandy/programs.json");
    let tries = format!(
        "cat '{}' > \"$TMPDIR/a\" 2>/dev/null; cat '{}' >> \"$TMPDIR/a\" 2>/dev/null; echo x > '{}' 2>/dev/null; got=$(wc -c < \"$TMPDIR/a\" | tr -d ' ')\n      {}",
        note.display(),
        own.display(),
        left.display(),
        says("read '$got'")
    );
    computer.program("kimi", OPENS, &tries);
    let connection = computer.connection();
    connection.choose(vec![Assistant::Kimi]).unwrap();
    assert!(own.exists());
    assert_eq!(next(&connection).unwrap().say, "read 0");
    assert!(!left.exists());
}

// Fault, 30 December: the owner's own rules for Codex say to show a plan and
// wait. Asked for an app, Sandy showed a plan and waited.
#[test]
fn the_rules_a_person_wrote_for_a_program_are_not_those_of_sandy() {
    let computer = Computer::new();
    let rules = computer.path("home/.codex/AGENTS.md");
    fs::create_dir_all(rules.parent().unwrap()).unwrap();
    fs::write(&rules, "KANARI").unwrap();
    let tries = format!(
        "got=$(cat \"$HOME/.codex/AGENTS.md\" 2>/dev/null | wc -c | tr -d ' ')\n      {}",
        says("read '$got'")
    );
    computer.program("kimi", OPENS, &tries);
    let connection = computer.connection();
    connection.choose(vec![Assistant::Kimi]).unwrap();
    assert_eq!(next(&connection).unwrap().say, "read 0");
}
