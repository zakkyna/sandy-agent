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
    json!({"against":"list.csv","given":true,"changed":1,"added":0,"gone":0,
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
        json!({"against":"list.csv","given":true,"changed":1,"added":1,"gone":0,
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

/// Sends these files, lets the model write `text` as `name` and answer, and
/// gives the card of that file and the requests it cost. A second look, if one
/// is asked for, is answered with "OK".
fn card_of(files: &[(&str, &[u8])], name: &str, text: &str) -> (Value, usize) {
    let desk = Desk::new();
    desk.ask("Do it", files);
    let brain = Seeing::new([write("a", name, text), say("Done."), say("OK")]);
    let turn = work(&desk, 0, &brain);
    (handed(&desk, &turn).1, brain.requests())
}

fn table(rows: &[String]) -> String {
    format!("nr,name,price\n{}\n", rows.join("\n"))
}

fn rows(many: usize) -> Vec<String> {
    (0..many)
        .map(|n| format!("{},item {n},{}", (n * 379) % 1_000, n * 10 + 10))
        .collect()
}

// Use: a person asks to sort a list. Every line is still there, so no card says
// that one is gone, and no request is spent on a second look.
#[test]
fn a_sorted_list_has_lost_no_line() {
    let list = table(&rows(40));
    let mut sorted = rows(40);
    sorted.sort();
    assert_eq!(
        card_of(
            &[("list.csv", list.as_bytes())],
            "list.csv",
            &table(&sorted)
        ),
        (Value::Null, 2)
    );

    // Sorted, and one price raised: only that row is said to differ.
    let at = sorted.iter().position(|row| row.ends_with(",item 7,80"));
    sorted[at.unwrap()] = sorted[at.unwrap()].replace(",80", ",85");
    let (card, _) = card_of(
        &[("list.csv", list.as_bytes())],
        "list.csv",
        &table(&sorted),
    );
    let count = |key: &str| card[key].as_u64().unwrap();
    assert_eq!(
        (
            count("changed") + count("gone"),
            count("changed") + count("added")
        ),
        (1, 1),
        "{card}"
    );
    let said = card["lines"].to_string();
    assert!(
        said.contains("item 7,80") && said.contains("item 7,85") && !said.contains("item 8,"),
        "{said}"
    );
}

// Use: a shift plan has many rows that are alike, and one of them is changed.
// That is one line changed, not one gone and one new, and costs no second look.
#[test]
fn one_of_many_equal_rows_changed_is_one_line_changed() {
    let plan = "day,shift\n,free\n,free\n,free\n,free\n,free\n";
    let now = "day,shift\n,free\n,early\n,free\n,free\n,free\n";
    let (card, requests) = card_of(&[("plan.csv", plan.as_bytes())], "plan.csv", now);
    assert_eq!(
        (card, requests),
        (
            json!({"against":"plan.csv","given":true,"changed":1,"added":0,"gone":0,
                   "lines":[{"before":",free","after":",early"}]}),
            2
        )
    );
}

// Use, U44: a person adds a sales list and asks for the total in a new file. A
// shared heading does not make the total a changed copy of the list.
#[test]
fn a_total_in_a_new_file_is_not_a_changed_list() {
    let sales = table(&rows(40));
    let total = "nr,name,price\n,Total,7800\n";
    assert_eq!(
        card_of(&[("sales.csv", sales.as_bytes())], "total.csv", total),
        (Value::Null, 2)
    );
}

// Fault: every row of a list is lost and only its heading is left, under the
// same name. Nothing of its own says what it was made from; its name does.
#[test]
fn a_list_emptied_to_its_heading_says_every_row_is_gone() {
    let (card, requests) = card_of(&[("list.csv", LIST)], "list.csv", "item,price\n");
    assert_eq!(
        (&card["gone"], &card["changed"], requests),
        (&json!(3), &json!(0), 3),
        "{card}"
    );
}

/// A workbook with one sheet, "Sheet1", of one text in each cell.
fn workbook(rows: &[[&str; 2]]) -> Vec<u8> {
    const OFFICE: &str = "application/vnd.openxmlformats-officedocument.";
    let cells: String = (1..)
        .zip(rows)
        .map(|(number, row): (u32, _)| {
            let cells: String = ["A", "B"]
                .iter()
                .zip(row)
                .map(|(column, text)| {
                    format!(r#"<c r="{column}{number}" t="inlineStr"><is><t>{text}</t></is></c>"#)
                })
                .collect();
            format!(r#"<row r="{number}">{cells}</row>"#)
        })
        .collect();
    let parts = [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{OFFICE}spreadsheetml.sheet.main+xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            r#"<Relationships><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.into(),
        ),
        (
            "xl/workbook.xml",
            r#"<workbook><sheets><sheet name="Sheet1" r:id="r1"/></sheets></workbook>"#.into(),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#.into(),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!("<worksheet><sheetData>{cells}</sheetData></worksheet>"),
        ),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A script that puts `bytes` at `path`, for a file that write_file cannot make.
fn put_by_script(path: &str, bytes: &[u8]) -> Result<Step, Trouble> {
    let code: String = bytes.iter().map(|byte| format!("\\{byte:03o}")).collect();
    call(
        "p",
        "run_program",
        json!({"language":"shell","code":format!("printf '{code}' > {path}")}),
    )
}

// Use, U44: the same with Excel. The name of a sheet is the program's own line,
// and two workbooks that share only it and a heading have no cell in common.
#[cfg(target_os = "macos")]
#[test]
fn a_total_in_a_new_workbook_is_not_a_changed_list() {
    let names: Vec<String> = (0..40).map(|n| format!("item {n}")).collect();
    let mut sales = vec![["name", "price"]];
    sales.extend(names.iter().map(|name| [name.as_str(), "10"]));
    let desk = Desk::new();
    desk.ask("What is the total?", &[("sales.xlsx", &workbook(&sales))]);
    let total = workbook(&[["Total", "400"]]);
    let brain = Seeing::new([
        put_by_script("out/total.xlsx", &total),
        say("400."),
        say("OK"),
    ]);
    let turn = work(&desk, 0, &brain);
    assert_eq!(turn["reply"]["files"][0]["name"], "total.xlsx", "{turn}");
    assert_eq!(turn["reply"]["files"][0]["changed"], Value::Null, "{turn}");
    assert_eq!(brain.requests(), 2);
}

// Use: a January list and a February list that holds the January rows and more.
// A change to January is compared with January, not with the longer file.
#[test]
fn a_change_is_compared_with_the_closer_of_two_files() {
    let all = rows(90);
    let (january, february) = (table(&all[..30]), table(&all));
    let raised = january.replace("item 7,80", "item 7,85");
    for other in ["february.csv", "all prices.csv"] {
        let (card, requests) = card_of(
            &[
                (other, february.as_bytes()),
                ("january.csv", january.as_bytes()),
            ],
            "new prices.csv",
            &raised,
        );
        assert_eq!(
            (&card["against"], &card["gone"], &card["changed"], requests),
            (&json!("january.csv"), &json!(0), &json!(1), 2),
            "{card}"
        );
    }
}

// Use: a new rent is written into a letter, where a paragraph is one line. The
// card shows the words that differ, though they stand late in the line.
#[test]
fn a_change_late_in_a_long_line_is_seen() {
    let start = "The tenant pays the rent on the first day of each month. ".repeat(6);
    let letter = |rent: &str| format!("Lease\n{start}The rent is {rent} rupiah.\nSigned\n");
    let (card, _) = card_of(
        &[("lease.txt", letter("18,000").as_bytes())],
        "lease.txt",
        &letter("25,000"),
    );
    let side = |side: &str| card["lines"][0][side].as_str().unwrap().to_string();
    let (before, after) = (side("before"), side("after"));
    assert!(
        before.contains("18,000") && after.contains("25,000"),
        "{card}"
    );
    assert!(
        before.starts_with('…') && before.chars().count() <= 300,
        "{before}"
    );

    // A line that is only new is cut at its end, and that is said.
    let longer = format!("{}{start}{start}\n", letter("18,000"));
    let (card, _) = card_of(
        &[("lease.txt", letter("18,000").as_bytes())],
        "lease.txt",
        &longer,
    );
    let new = card["lines"][0]["after"].as_str().unwrap();
    assert!(new.ends_with('…') && new.chars().count() == 300, "{new}");
}

// Use: a small model puts a sentence after its OK. Nothing was found, so the
// first answer goes out and no further request is spent.
#[test]
fn a_look_that_says_ok_and_more_found_nothing() {
    for ok in [
        "OK.\n\nThe line was removed as requested.",
        "OK, all is right.",
        "Okay - the other lines are there.",
    ] {
        let desk = Desk::new();
        asked_to_raise(&desk);
        let brain = Seeing::new([write("a", "list.csv", LOST), say("Changed."), say(ok)]);
        let turn = work(&desk, 0, &brain);
        assert_eq!(turn["reply"]["text"], "Changed.", "{ok}");
        assert_eq!(brain.requests(), 3, "{ok}");
        let (rules, _) = brain.1.lock().unwrap()[2].clone();
        assert!(rules.contains("do not begin with OK"), "{rules}");
    }
}

// Fault: the free day ends or the model fails while it mends what the look
// found, after it has already spoiled or removed the file. The file from before
// the mend is handed over, which the first answer speaks of.
#[test]
fn a_mend_that_breaks_off_keeps_the_file_from_before_it() {
    let spoil = || write("b", "list.csv", "item,price\n");
    let remove = || {
        call(
            "b",
            "run_program",
            json!({"language":"shell","code":"rm out/list.csv"}),
        )
    };
    let limit = || Err(Trouble::Limit { until: None });
    let mut cases = vec![
        vec![spoil(), limit()],
        vec![spoil(), Err(Trouble::Broken)],
        vec![spoil(), say(""), say(""), say("")],
    ];
    if cfg!(target_os = "macos") {
        cases.push(vec![remove(), limit()]);
    }
    for (number, rest) in cases.into_iter().enumerate() {
        let desk = Desk::new();
        asked_to_raise(&desk);
        let mut steps = vec![
            write("a", "list.csv", LOST),
            say("Changed."),
            say("The rice line is missing."),
        ];
        steps.extend(rest);
        let brain = Seeing::new(steps);
        let turn = work(&desk, 0, &brain);
        assert_eq!(turn["reply"]["text"], "Changed.", "{number}: {turn}");
        assert_eq!(handed(&desk, &turn).0, LOST, "{number}");
        assert_eq!(handed(&desk, &turn).1["gone"], 1, "{number}");
    }
}

/// Like [`Mender`], but it spoils the file while it mends and then fails.
struct Spoiler(PathBuf);
impl Brain for Spoiler {
    fn next(
        &self,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        let writes = talk
            .iter()
            .filter(|entry| matches!(entry, Entry::Call(call) if call.tool == "write_file"))
            .count();
        match writes {
            2 => Err(Trouble::Broken),
            1 if talk.iter().any(|entry| {
                matches!(entry, Entry::Outcome { outcome: Outcome::Done { text, .. }, .. } if text.contains("rice line is missing"))
            }) =>
            {
                write("b", "list.csv", "item,price\n")
            }
            _ => Mender(self.0.clone()).next(rules, talk, tools, stop),
        }
    }
    fn ready(&self) -> bool {
        true
    }
}

// Fault, U04: the program is killed at any point of a mend that breaks off. The
// file from before the mend is still what is handed over.
#[test]
fn a_mend_that_breaks_off_survives_a_kill_at_every_point() {
    if let Ok(root) = std::env::var("SANDY_SPOIL_WORKSPACE") {
        let point: usize = std::env::var("SANDY_SPOIL_POINT").unwrap().parse().unwrap();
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
        run_until_idle(&workspace, &Spoiler(log), &Toolbox::new());
        return;
    }
    for point in 0.. {
        let mut desk = Desk::new();
        asked_to_raise(&desk);
        desk.close();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "a_mend_that_breaks_off_survives_a_kill_at_every_point",
            ])
            .env("SANDY_SPOIL_WORKSPACE", desk.root())
            .env("SANDY_SPOIL_POINT", point.to_string())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        desk.reopen();
        let turn = work(&desk, 0, &Spoiler(desk.temp.path().join("requests")));
        assert_eq!(turn["reply"]["text"], "Changed.", "{point}: {turn}");
        assert_eq!(handed(&desk, &turn).0, LOST, "{point}");
        if status.success() {
            break;
        }
    }
}

/// Puts `sandy-reader` beside this test, where the toolbox looks for it.
#[cfg(target_os = "macos")]
fn reader() {
    static BUILT: std::sync::Once = std::sync::Once::new();
    BUILT.call_once(|| {
        let here = std::env::current_exe().unwrap();
        let built = tempfile::tempdir_in(here.parent().unwrap()).unwrap();
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../native/build.sh");
        let status = std::process::Command::new(script)
            .arg(built.path())
            .status()
            .unwrap();
        assert!(status.success(), "sandy-reader did not build");
        std::fs::rename(
            built.path().join("sandy-reader"),
            here.with_file_name("sandy-reader"),
        )
        .unwrap();
    });
}

/// A one-page PDF of these paragraphs in letters of `size` points, wrapped as a
/// page of that letter size wraps them.
fn pdf(paragraphs: &[&str], size: usize) -> Vec<u8> {
    let mut lines = Vec::new();
    for paragraph in paragraphs {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            if !line.is_empty() && (line.len() + 1 + word.len()) * size > 900 {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.push(line);
    }
    let page: String = lines
        .iter()
        .enumerate()
        .map(|(at, line)| {
            format!(
                "BT /F1 {size} Tf 40 {} Td ({line}) Tj ET\n",
                1_500 - at * size * 2
            )
        })
        .collect();
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 1200 1600]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>".into(),
        format!("<</Length {}>>stream\n{page}\nendstream", page.len()),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
    ];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (at, object) in objects.iter().enumerate() {
        table.push_str(&format!("{:010} 00000 n \n", pdf.len()));
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", at + 1));
    }
    let start = pdf.len();
    pdf.push_str(&format!(
        "{table}trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n",
        objects.len() + 1
    ));
    pdf.into_bytes()
}

// Use: a person asks for larger or smaller letters in an invoice. The lines of
// a page break at other places, and every word is the same.
#[cfg(target_os = "macos")]
#[test]
fn a_page_in_other_letters_says_no_line_changed() {
    reader();
    let paragraphs = [
        "Invoice 14 for the work of October and November in the shop on Melati street",
        "Total",
        "Please pay within fourteen days to the account below and give the number of this invoice with your payment so that we can find it.",
        "Thank you for your trust.",
    ];
    for (from, to) in [(11, 18), (18, 11)] {
        let desk = Desk::new();
        desk.ask("Other letters", &[("invoice.pdf", &pdf(&paragraphs, from))]);
        let made = put_by_script("out/invoice.pdf", &pdf(&paragraphs, to));
        let brain = Seeing::new([made, say("Done."), say("OK")]);
        let turn = work(&desk, 0, &brain);
        assert_eq!(turn["reply"]["files"][0]["name"], "invoice.pdf", "{turn}");
        assert_eq!(turn["reply"]["files"][0]["changed"], Value::Null, "{turn}");
        assert_eq!(brain.requests(), 2, "{from} to {to}");
    }
}

/// The card and the requests when a PDF of `old` in letters of `from` points is
/// handed back as `new` in letters of `to` points.
#[cfg(target_os = "macos")]
fn page_card(old: &[&str], from: usize, new: &[&str], to: usize) -> (Value, usize) {
    reader();
    let desk = Desk::new();
    desk.ask("Change it", &[("invoice.pdf", &pdf(old, from))]);
    let made = put_by_script("out/invoice.pdf", &pdf(new, to));
    let brain = Seeing::new([made, say("Done."), say("OK")]);
    let turn = work(&desk, 0, &brain);
    (handed(&desk, &turn).1, brain.requests())
}

fn counts(card: &Value) -> [&Value; 3] {
    [&card["changed"], &card["added"], &card["gone"]]
}

// Use: a person asks for another payment time in a letter, and for larger or
// smaller letters. The paragraph wraps anew, one word differs and none is lost.
#[cfg(target_os = "macos")]
#[test]
fn a_changed_word_in_a_wrapped_paragraph_is_one_line_changed() {
    let old = [
        "Invoice 14 for the work of October and November",
        "Please pay within fourteen days to the account below and give the number of this invoice with your payment so that we can find it.",
        "Thank you for your trust.",
    ];
    let new = old.map(|p| p.replace("fourteen", "seven"));
    let new: Vec<&str> = new.iter().map(String::as_str).collect();
    for (from, to) in [(11, 18), (18, 11)] {
        let (card, requests) = page_card(&old, from, &new, to);
        assert_eq!(
            (counts(&card), requests),
            ([&json!(1), &json!(0), &json!(0)], 2),
            "{from} to {to}: {card}"
        );
        let said = card["lines"].to_string();
        assert!(
            said.contains("fourteen") && said.contains("seven"),
            "{said}"
        );
    }
}

// Use: a changed price list in a PDF lost a row, next to the row that was to
// change. The two look alike, and the lost one is still said to be gone.
#[cfg(target_os = "macos")]
#[test]
fn a_row_missing_from_a_table_on_a_page_is_gone() {
    let old = ["Item Price", "pen blue 10", "pen red 10", "ink black 30"];
    let new = ["Item Price", "pen red 12", "ink black 30"];
    let (card, requests) = page_card(&old, 12, &new, 12);
    assert_eq!(
        (counts(&card), requests),
        ([&json!(1), &json!(0), &json!(1)], 3),
        "{card}"
    );
}

// Use: a person asks to raise one price and sort the list by price. The row
// that moved because it changed is one line changed, and costs no second look.
#[test]
fn a_row_changed_and_moved_is_one_line_changed() {
    let list = table(&rows(40));
    let mut sorted = rows(40);
    let raised = sorted.remove(7).replace(",80", ",999");
    sorted.push(raised);
    let (card, requests) = card_of(
        &[("list.csv", list.as_bytes())],
        "list.csv",
        &table(&sorted),
    );
    assert_eq!(
        (counts(&card), requests),
        ([&json!(1), &json!(0), &json!(0)], 2),
        "{card}"
    );

    // Another thing at the same price is not the row that is gone.
    let now = "item,price\nsugar,18000\neggs,30000\noil,62000\n";
    let (card, requests) = card_of(&[("list.csv", LIST)], "list.csv", now);
    assert_eq!(
        (counts(&card), requests),
        ([&json!(0), &json!(1), &json!(1)], 3),
        "{card}"
    );
}

// Use: the same in Excel, in a list of two columns.
#[cfg(target_os = "macos")]
#[test]
fn a_row_changed_and_moved_in_a_workbook_is_one_line_changed() {
    let old = [
        ["name", "price"],
        ["rice", "10"],
        ["sugar", "20"],
        ["eggs", "30"],
    ];
    let new = [
        ["name", "price"],
        ["sugar", "20"],
        ["eggs", "30"],
        ["rice", "40"],
    ];
    let desk = Desk::new();
    desk.ask("Raise rice and sort", &[("list.xlsx", &workbook(&old))]);
    let brain = Seeing::new([
        put_by_script("out/list.xlsx", &workbook(&new)),
        say("Done."),
        say("OK"),
    ]);
    let turn = work(&desk, 0, &brain);
    let card = &turn["reply"]["files"][0]["changed"];
    assert_eq!(
        (counts(card), brain.requests()),
        ([&json!(1), &json!(0), &json!(0)], 2),
        "{turn}"
    );
}

// Use: a person saves a large file. It comes to the app in pieces, and is read
// and checked once for them all, not once for every piece.
#[test]
fn a_file_taken_in_pieces_is_read_once() {
    let desk = Desk::new();
    desk.ask("Make it", &[]);
    let long = "row of a long list\n".repeat(4_000);
    let brain = Seeing::new([write("a", "list.txt", &long), say("Made.")]);
    let turn = work(&desk, 0, &brain);
    let id = turn["reply"]["files"][0]["fileId"].clone();
    let piece = |offset: usize| {
        desk.request(
            &json!({"protocol":{"major":1,"minor":0},"operation":"ReadFile",
                             "fileId":id,"offset":offset,"length":32768}),
        )
    };
    let first = piece(0);
    assert_eq!(first["status"], "ok", "{first}");
    let objects = desk.root().join("files/objects");
    let stored = std::fs::read_dir(&objects)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.metadata().unwrap().len() == long.len() as u64)
        .unwrap();
    std::fs::remove_file(stored).unwrap();
    assert_eq!(piece(32_768)["status"], "ok");
    assert_eq!(piece(65_536)["status"], "ok");
}
