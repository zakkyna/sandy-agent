//! What a person gets who wants a file they can hand on: their files are read
//! before the first question, with a prepared brain and the real tools.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use desk::{Bench, Desk};
use prepared::{Prepared, call, say};
use sandy_core::agent::{Brain, Call, Entry, Outcome, Picture, Step, ToolSpec, Trouble};
use sandy_core::ports::{Cancellation, IdSource};
use sandy_host::agent::run_until_idle;
use sandy_host::tools::Toolbox;
use serde_json::{Value, json};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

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

const LIST: &[u8] = b"item,price\nrice,62000\nsugar,18000\neggs,30000\n";
/// The list with sugar raised, as it was asked for.
const RAISED: &str = "item,price\nrice,62000\nsugar,19000\neggs,30000\n";
/// The same with the rice lost on the way.
const LOST: &str = "item,price\nsugar,19000\neggs,30000\n";
/// What the second look is told to check.
const LOOK: &str = "Every line that is gone";

fn write(id: &str, name: &str, text: &str) -> Result<Step, Trouble> {
    call(id, "write_file", json!({"name":name,"text":text}))
}

fn asked_to_raise(desk: &Desk) {
    desk.ask("Raise the sugar to 19000", &[("list.csv", LIST)]);
}

/// A brain that plays prepared steps and notes the rules and tools of each.
struct Seeing(Prepared, Mutex<Vec<(String, usize)>>);
impl Seeing {
    fn new(steps: impl IntoIterator<Item = Result<Step, Trouble>>) -> Self {
        Self(Prepared::new(steps), Mutex::default())
    }
    fn requests(&self) -> usize {
        self.1.lock().unwrap().len()
    }
}
impl Brain for Seeing {
    fn next(
        &self,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        self.1.lock().unwrap().push((rules.into(), tools.len()));
        self.0.next(rules, talk, tools, stop)
    }
    fn ready(&self) -> bool {
        true
    }
}

/// The bytes and the card of the one file of an answer.
fn handed(desk: &Desk, turn: &Value) -> (String, Value) {
    assert_eq!(turn["work"]["state"], "finished", "{turn}");
    let file = &turn["reply"]["files"][0];
    let bytes = String::from_utf8(desk.file_bytes(file)).unwrap();
    (bytes, file["changed"].clone())
}

fn raised_card() -> Value {
    json!({"against":"list.csv","changed":1,"added":0,"gone":0,
           "lines":[{"before":"sugar,18000","after":"sugar,19000"}]})
}

// Use: a person asks for one change to their list. The card says from the two
// files what changed, also after a restart, and no request is spent on it.
#[test]
fn a_changed_file_says_what_changed() {
    let mut desk = Desk::new();
    asked_to_raise(&desk);
    let more = format!("{RAISED}oil,20000\n");
    let brain = Seeing::new([write("a", "list.csv", &more), say("Changed.")]);
    work(&desk, 0, &brain);
    desk.reopen();
    let turn = desk.turn(0);
    assert_eq!(
        handed(&desk, &turn).1,
        json!({"against":"list.csv","changed":1,"added":1,"gone":0,
               "lines":[{"before":"sugar,18000","after":"sugar,19000"},{"after":"oil,20000"}]})
    );
    assert_eq!(brain.requests(), 2);
    assert_eq!(turn["reply"]["text"], "Changed.");
    assert_eq!(
        turn["reply"]["did"],
        json!([{"kind":"read","times":2,"files":["list.csv"]},{"kind":"write","times":1,"files":["list.csv"]}])
    );
}

// Use: a changed quote lost a row, and the answer said that everything else was
// as before. A fresh look is asked, which holds nothing of the talk. When it
// finds nothing wrong, the first answer goes out as it was.
#[test]
fn a_lost_line_gets_a_fresh_look_and_ok_keeps_the_answer() {
    let desk = Desk::new();
    asked_to_raise(&desk);
    let brain = Seeing::new([
        write("a", "list.csv", LOST),
        say("Changed."),
        say("**OK.**"),
    ]);
    let turn = work(&desk, 0, &brain);
    assert_eq!(turn["reply"]["text"], "Changed.");
    let (bytes, card) = handed(&desk, &turn);
    assert_eq!(
        (bytes.as_str(), &card["gone"], &card["changed"]),
        (LOST, &json!(1), &json!(1))
    );
    let requests = brain.1.lock().unwrap();
    let (rules, tools) = &requests[2];
    assert!(rules.contains(LOOK) && *tools == 0, "{tools}: {rules}");
    let shown = brain.0.shown.lock().unwrap();
    // The person's words, the answer, the comparison and the new file, as one
    // message that carries no rank of Sandy.
    let [Entry::Person { text, files }] = &shown[2][..] else {
        panic!("{:?}", shown[2]);
    };
    assert!(files.is_empty());
    for part in [
        "Raise the sugar to 19000",
        "Changed.",
        "no longer there:\nrice,62000",
        "item,price\nsugar,19000\neggs,30000",
    ] {
        assert!(text.contains(part), "{part} is not in {text}");
    }
}

// Use: the fresh look finds the lost row. The finding goes back as what came of
// the comparison, the file is mended, and there is no second look.
#[test]
fn what_the_fresh_look_finds_is_mended_once() {
    let desk = Desk::new();
    asked_to_raise(&desk);
    let brain = Seeing::new([
        write("a", "list.csv", LOST),
        say("Changed."),
        say("The rice line is missing."),
        write("b", "list.csv", RAISED),
        say("Changed, and the rice is back."),
    ]);
    let turn = work(&desk, 0, &brain);
    assert_eq!(turn["reply"]["text"], "Changed, and the rice is back.");
    assert_eq!(handed(&desk, &turn), (RAISED.into(), raised_card()));
    let shown = brain.0.shown.lock().unwrap();
    let found = last_text(&shown[3]);
    assert!(
        found.contains("rice,62000") && found.contains("The rice line is missing."),
        "{found}"
    );
    assert!(
        !shown[3]
            .iter()
            .any(|entry| matches!(entry, Entry::Sandy(_)))
    );

    // A mend that still loses the row is handed over all the same.
    let desk = Desk::new();
    asked_to_raise(&desk);
    let brain = Seeing::new([
        write("a", "list.csv", LOST),
        say("Changed."),
        say("The rice line is missing."),
        say("It was to go."),
    ]);
    let turn = work(&desk, 0, &brain);
    assert_eq!(turn["reply"]["text"], "It was to go.");
    assert_eq!(handed(&desk, &turn).1["gone"], 1);
    assert_eq!(brain.requests(), 4);
}

// Fault: the connection drops, the limit is reached or the model says nothing,
// at the fresh look or while the file is mended. The finished work is handed
// over.
#[test]
fn trouble_with_the_fresh_look_does_not_fail_the_job() {
    let limit = Trouble::Limit { until: None };
    let cases = [
        vec![Err(Trouble::Offline)],
        vec![say("")],
        vec![say("The rice line is missing."), Err(limit)],
        vec![say("The rice line is missing."), say(""), say(""), say("")],
        // The mend begins and breaks off.
        vec![
            say("The rice line is missing."),
            write("b", "list.csv", RAISED),
            Err(Trouble::Broken),
        ],
    ];
    for (number, rest) in cases.into_iter().enumerate() {
        let desk = Desk::new();
        asked_to_raise(&desk);
        let mut steps = vec![write("a", "list.csv", LOST), say("Changed.")];
        steps.extend(rest);
        let brain = Seeing::new(steps);
        let turn = work(&desk, 0, &brain);
        assert_eq!(turn["reply"]["text"], "Changed.", "{number}: {turn}");
        assert_eq!(turn["work"]["state"], "finished", "{number}");
        assert_eq!(turn["reply"]["wordsMissing"], Value::Null, "{number}");
        assert!(brain.0.shown.lock().unwrap().len() >= 3);
    }
}

// Use: a person asks for a copy under another name, for something new, or for a
// file saved with the line ends of Windows. There is nothing to say, so no call
// is made and no card says a change.
#[test]
fn a_copy_and_a_new_file_are_not_compared() {
    let copy = String::from_utf8_lossy(LIST).into_owned();
    let windows = copy.replace('\n', "\r\n");
    for text in [copy.as_str(), &windows, "name,phone\nAna,123\nBudi,456\n"] {
        let desk = Desk::new();
        asked_to_raise(&desk);
        let brain = Seeing::new([write("a", "other.csv", text), say("Here.")]);
        let turn = work(&desk, 0, &brain);
        assert_eq!(handed(&desk, &turn).1, Value::Null);
        assert_eq!(turn["reply"]["did"][0]["times"], 1);
        assert_eq!(brain.requests(), 2);
    }
}

/// A brain that goes by what it is shown, so that it can go on after a kill. It
/// writes each request into a file.
struct Mender(PathBuf);
impl Brain for Mender {
    fn next(
        &self,
        rules: &str,
        talk: &[Entry],
        _: &[ToolSpec],
        _: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        const FOUND: &str = "The rice line is missing.";
        let look = rules.contains(LOOK);
        let mut log = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.0)
            .unwrap();
        writeln!(log, "{}", if look { "look" } else { "step" }).unwrap();
        if look {
            return say(FOUND);
        }
        let writes = talk
            .iter()
            .filter(|entry| matches!(entry, Entry::Call(call) if call.tool == "write_file"))
            .count();
        let found = talk.iter().any(|entry| {
            matches!(entry, Entry::Outcome { outcome: Outcome::Done { text, .. }, .. } if text.contains(FOUND))
        });
        match (writes, found) {
            (0, _) => write("a", "list.csv", LOST),
            (1, false) => say("Changed."),
            (1, true) => write("b", "list.csv", RAISED),
            _ => say("Changed, and the rice is back."),
        }
    }
    fn ready(&self) -> bool {
        true
    }
}

// Fault, U04: the program is killed after any of the things it notes, from the
// first read to the hand over. It goes on to the same answer and file, and never
// asks again for what it had written down.
#[test]
fn the_fresh_look_survives_a_kill_at_every_point() {
    if let Ok(root) = std::env::var("SANDY_LOOK_WORKSPACE") {
        let point: usize = std::env::var("SANDY_LOOK_POINT").unwrap().parse().unwrap();
        let seen = AtomicUsize::new(0);
        let workspace = sandy_host::workspace::open_workspace_with_hook(
            std::path::Path::new(&root),
            desk::TestClock(Default::default()),
            Ids,
            move |_| {
                if seen.fetch_add(1, Ordering::SeqCst) == point {
                    std::process::abort();
                }
            },
        )
        .unwrap();
        let log = PathBuf::from(&root).with_file_name("requests");
        run_until_idle(&workspace, &Mender(log), &Toolbox::new());
        return;
    }
    let mut killed = 0;
    for point in 0.. {
        let mut desk = Desk::new();
        asked_to_raise(&desk);
        desk.close();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "the_fresh_look_survives_a_kill_at_every_point"])
            .env("SANDY_LOOK_WORKSPACE", desk.root())
            .env("SANDY_LOOK_POINT", point.to_string())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        desk.reopen();
        let log = desk.temp.path().join("requests");
        let turn = work(&desk, 0, &Mender(log.clone()));
        assert_eq!(
            turn["reply"]["text"], "Changed, and the rice is back.",
            "{point}: {turn}"
        );
        assert_eq!(handed(&desk, &turn), (RAISED.into(), raised_card()));
        assert_eq!(
            std::fs::read_to_string(log).unwrap(),
            "step\nstep\nlook\nstep\nstep\n",
            "{point}"
        );
        if status.success() {
            break;
        }
        killed += 1;
    }
    assert!(killed > 12, "{killed}");
}

/// A tool that makes as many pictures as its call asks for.
fn pictures() -> Bench {
    Bench::running(|_, call, _| {
        let many = call.arguments["many"].as_u64().unwrap();
        Some(Outcome::Done {
            text: "Looked.".into(),
            pictures: (0..many)
                .map(|at| Picture {
                    name: format!("attached/{}-{at}.jpg", call.id),
                    media_type: "image/jpeg".into(),
                    bytes: vec![1],
                })
                .collect(),
            made: Vec::new(),
            unread: Vec::new(),
        })
    })
}

fn photos(id: &str, many: u64) -> Result<Step, Trouble> {
    call(id, "run_program", json!({"many": many}))
}

/// The names of the pictures the brain is shown, and every outcome's text.
fn seen(shown: &[Entry]) -> (Vec<String>, String) {
    let (mut names, mut words) = (Vec::new(), String::new());
    for entry in shown {
        if let Entry::Outcome {
            outcome: Outcome::Done { text, pictures, .. },
            ..
        } = entry
        {
            names.extend(pictures.iter().map(|picture| picture.name.clone()));
            words.push_str(text);
        }
    }
    (names, words)
}

// Use: a job on photos looks at many of them, and every one was sent again with
// every step. Past 12 the oldest are taken out until 9 are left, for good, and a
// note says so. Seldom, so that the start of the talk stays as it was.
#[test]
fn old_pictures_are_taken_out_when_a_talk_holds_too_many() {
    let mut desk = Desk::new();
    desk.ask("Sort my photos", &[]);
    let brain = Prepared::new([
        photos("a", 5),
        photos("b", 5),
        photos("c", 3),
        photos("d", 2),
        say("Sorted."),
    ]);
    run_until_idle(desk.workspace(), &brain, &pictures());
    let shown = brain.shown.lock().unwrap();
    assert_eq!(seen(&shown[2]).0.len(), 10);
    let (names, words) = seen(&shown[3]);
    assert_eq!(names.len(), 9);
    assert_eq!(names[0], "attached/a-4.jpg");
    assert!(
        words.contains("(Picture attached/a-0.jpg was taken out to save room. Do not say anything about it from memory. Read the file again to see it.)"),
        "{words}"
    );
    assert_eq!(seen(&shown[4]).0.len(), 11);
    drop(shown);
    desk.reopen();
    desk.ask("And these", &[]);
    let brain = Prepared::new([photos("e", 2), say("Done.")]);
    run_until_idle(desk.workspace(), &brain, &pictures());
    let shown = brain.shown.lock().unwrap();
    let (names, words) = seen(&shown[0]);
    assert_eq!(names.len(), 11);
    assert!(!names.contains(&"attached/a-0.jpg".to_string()));
    assert_eq!(words.matches("attached/a-0.jpg was taken out").count(), 1);
    // The next step brings them past 12 again.
    let names = seen(&shown[1]).0;
    assert_eq!((names.len(), names[8].as_str()), (9, "attached/e-1.jpg"));
}

// Use: one step reads fourteen photos at once. The model has not seen any of
// them, so none of them is taken out before it has.
#[test]
fn pictures_the_model_has_not_seen_are_not_taken_out() {
    let desk = Desk::new();
    desk.ask("Which is sharpest?", &[]);
    let brain = Prepared::new([
        photos("a", 2),
        photos("b", 14),
        photos("c", 1),
        say("The third."),
    ]);
    run_until_idle(desk.workspace(), &brain, &pictures());
    let shown = brain.shown.lock().unwrap();
    assert_eq!(seen(&shown[2]).0.len(), 14);
    assert_eq!(seen(&shown[3]).0.len(), 9);
}

// Fault: in a real run the model compared the files itself before it answered.
// The program's own comparison was then told that it was the same call again,
// which is said to a model that goes in a circle.
#[test]
fn the_programs_comparison_is_not_taken_for_a_repeat() {
    let desk = Desk::new();
    asked_to_raise(&desk);
    let compared = json!({"original":"attached/list.csv","new":"out/list.csv"});
    let brain = Seeing::new([
        write("a", "list.csv", LOST),
        call("b", "compare_files", compared),
        say("Changed."),
        say("The rice line is missing."),
        say("It was to go."),
    ]);
    work(&desk, 0, &brain);
    let shown = brain.0.shown.lock().unwrap();
    let found = last_text(&shown[4]);
    assert!(
        found.contains("The rice line is missing.") && !found.contains("Same call"),
        "{found}"
    );
}
