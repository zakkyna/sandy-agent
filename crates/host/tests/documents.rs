//! What a person gets who wants a file they can hand on: their files are read
//! before the first question, with a prepared brain and the real tools.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use desk::Desk;
use prepared::{Prepared, call, say};
use sandy_core::agent::{Brain, Call, Entry, Outcome, Trouble};
use sandy_core::ports::IdSource;
use sandy_host::agent::run_until_idle;
use sandy_host::tools::Toolbox;
use serde_json::{Value, json};

fn work(desk: &Desk, number: usize, brain: &dyn Brain) -> Value {
    run_until_idle(desk.workspace(), brain, &Toolbox::new());
    desk.turn(number)
}

/// The text of the last outcome the brain was shown.
fn last_text(shown: &[Entry]) -> String {
    shown
        .iter()
        .rev()
        .find_map(|entry| match entry {
            Entry::Outcome {
                outcome: Outcome::Done { text, .. },
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .unwrap()
}

// Use, U42: a person adds a bill and asks for the date in it. One request to
// the model is enough, and the line of what was done says the bill was read.
#[test]
fn the_files_of_a_message_are_read_before_the_first_question() {
    let desk = Desk::new();
    desk.ask("When is it due?", &[("bill.txt", b"Pay before 20 January")]);
    let brain = Prepared::new([say("On 20 January.")]);
    let turn = work(&desk, 0, &brain);
    assert_eq!(turn["reply"]["text"], "On 20 January.");
    assert_eq!(
        turn["reply"]["did"],
        json!([{"kind":"read","times":1,"files":["bill.txt"]}])
    );
    let shown = brain.shown.lock().unwrap();
    assert_eq!(shown.len(), 1);
    // A call like any other: nothing of Sandy's own, so that no word of a file
    // gets the rank of an order.
    let [
        Entry::Person { .. },
        Entry::Said {
            text, keep: None, ..
        },
        Entry::Call(Call {
            id,
            tool,
            arguments,
        }),
        Entry::Outcome { call, .. },
    ] = &shown[0][..]
    else {
        panic!("{:?}", shown[0]);
    };
    assert_eq!(
        (text.as_str(), tool.as_str(), arguments),
        ("", "read_file", &json!({"paths":["attached/bill.txt"]}))
    );
    assert_eq!(id, call);
    let read = last_text(&shown[0]);
    assert!(
        read.starts_with("Files: attached/bill.txt (") && read.contains("Pay before 20 January"),
        "{read}"
    );
}

/// A first message with one file that is too large to arrive in one piece.
fn ask_long(desk: &Desk, text: &str, name: &str, bytes: &[u8]) {
    let sent = desk.say(text, &[(name, bytes)]);
    assert_eq!(sent["status"], "ok", "{sent}");
    for offset in (0..bytes.len()).step_by(32768) {
        let end = bytes.len().min(offset + 32768);
        let mut put = desk::upload::put("item1-0", bytes, offset, end);
        put["name"] = name.into();
        assert_eq!(desk.request(&put)["status"], "ok");
    }
}

/// Fixed ids, for a program that is made to die.
struct Ids;
impl IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        Ok(format!("{prefix}child{}", std::process::id()))
    }
}

// Fault, U04: the program is killed just after it noted the read, while it
// reads, or just after. The job goes on and the file is read once.
#[test]
fn a_first_read_survives_a_kill() {
    if let Ok(root) = std::env::var("SANDY_READ_WORKSPACE") {
        let point = std::env::var("SANDY_READ_POINT").unwrap();
        let workspace = sandy_host::workspace::open_workspace_with_hook(
            std::path::Path::new(&root),
            desk::TestClock(Default::default()),
            Ids,
            move |name| {
                if name == point {
                    std::process::abort();
                }
            },
        )
        .unwrap();
        run_until_idle(&workspace, &Prepared::new([]), &Toolbox::new());
        return;
    }
    for point in ["after_step", "after_begun", "after_outcome"] {
        let mut desk = Desk::new();
        desk.ask("Read it", &[("bill.txt", b"42")]);
        desk.close();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_first_read_survives_a_kill"])
            .env("SANDY_READ_WORKSPACE", desk.root())
            .env("SANDY_READ_POINT", point)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(!status.success(), "{point}");
        desk.reopen();
        let brain = Prepared::new([say("42.")]);
        let turn = work(&desk, 0, &brain);
        assert_eq!(turn["reply"]["text"], "42.", "{point}");
        assert_eq!(turn["reply"]["did"][0]["times"], 1, "{point}");
        assert!(last_text(&brain.shown.lock().unwrap()[0]).contains("42"));
    }
}

// Fault: what was read first is more than the model takes. It is sent once
// more cut, with how to read on, and the job stays with the shorter talk, so
// that no request is spent on the long one again.
#[test]
fn a_talk_too_long_is_sent_with_long_outcomes_cut() {
    let desk = Desk::new();
    let long: String = (0..20_000).map(|n| format!("line {n}\n")).collect();
    ask_long(&desk, "Sum it up", "long.txt", long.as_bytes());
    let brain = Prepared::new([
        Err(Trouble::TooLong),
        call(
            "c1",
            "read_file",
            json!({"paths":["attached/long.txt"],"offset":30000}),
        ),
        say("Done."),
    ]);
    let turn = work(&desk, 0, &brain);
    assert_eq!(turn["reply"]["text"], "Done.");
    let shown = brain.shown.lock().unwrap();
    assert_eq!(shown.len(), 3);
    let whole = last_text(&shown[0]);
    assert!(whole.len() > 100_000 && whole.contains("offset=100000]"));
    let cut = last_text(&shown[1]);
    let total = whole
        .rsplit_once(" of ")
        .unwrap()
        .1
        .split(' ')
        .next()
        .unwrap();
    let note = format!(
        "\n[cut at 30000 of {total} characters; call read_file again with the same paths and offset=30000]"
    );
    assert_eq!(cut, format!("{}{note}", &whole[..30_000]));
    let next = last_text(&shown[2]);
    assert!(
        next.ends_with("offset=60000]") && next.len() < 30_200,
        "{next}"
    );
}
