//! What the person sees of a job while Sandy works on it.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use desk::{Bench, Desk, TestClock, done};
use prepared::{Prepared, call, say};
use sandy_core::agent::{Brain, Call, Entry, Opened, Outcome, Step, ToolSpec, Tools, Trouble, Web};
use sandy_core::ports::Cancellation;
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::Ordering;

/// A brain that thinks for four seconds.
struct Thinks(TestClock, Prepared);
impl Thinks {
    fn of(
        desk: &Desk,
        steps: impl IntoIterator<Item = Result<Step, Trouble>, IntoIter: 'static>,
    ) -> Self {
        Self(desk.clock.clone(), Prepared::new(steps))
    }
}
impl Brain for Thinks {
    fn ready(&self) -> bool {
        true
    }
    fn next(
        &self,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        self.0.0.fetch_add(4_000, Ordering::SeqCst);
        self.1.next(rules, talk, tools, stop)
    }
}

/// Programs, searches and pages that take three seconds. Those whose id says so
/// come to nothing.
fn takes_three_seconds(desk: &Desk) -> Bench {
    let clock = desk.clock.clone();
    Bench::running(move |_, call, _| {
        clock.0.fetch_add(3_000, Ordering::SeqCst);
        let failed = call.id.starts_with("bad");
        let mut outcome = done(if failed { "exit: 1\n" } else { "exit: 0\n" }, &[]);
        if let Outcome::Done { web, .. } = &mut outcome
            && call.tool != "run_program"
        {
            *web = Some(Web {
                words: call.arguments["words"].as_str().map(String::from),
                failed,
                ..Web::default()
            });
        }
        Some(outcome)
    })
}

fn both(first: Result<Step, Trouble>, second: Result<Step, Trouble>) -> Result<Step, Trouble> {
    let mut step = first?;
    step.calls.extend(second?.calls);
    Ok(step)
}

// Use: "lama sekali ya pakai openrouter free?" The person sees each finished
// step with the time it took, the thinking before it included. What did not work
// says so. The program ends in the middle, and the list is the same after it.
#[test]
fn finished_steps_are_told_with_their_time() {
    let mut desk = Desk::new();
    desk.search(true);
    desk.ask(
        "Add these up, see https://example.com/rates",
        &[("a.txt", b"1"), ("b.txt", b"2")],
    );
    // It waited for its turn before it was begun.
    desk.clock.0.store(1_060_000, Ordering::SeqCst);
    let read = |id, path| call(id, "read_file", json!({"path":path}));
    let run = |id| call(id, "run_program", json!({}));
    let brain = Thinks::of(
        &desk,
        [
            both(read("r1", "attached/a.txt"), read("r2", "attached/b.txt")),
            read("r3", "attached/a.txt"),
            // Not allowed, so nothing is done. The time goes to what follows.
            call("mail", "send_mail", json!({})),
            run("bad1"),
            run("bad2"),
            run("good"),
            read("r4", "out/none.txt"),
            call("w", "write_file", json!({"name":"sum.txt","text":"3"})),
            call("s", "search_web", json!({"words":"kurs dolar"})),
            call(
                "bad3",
                "open_address",
                json!({"address":"https://example.com/rates"}),
            ),
            Err(Trouble::Offline),
        ],
    );
    run_until_idle(desk.workspace(), &brain, &takes_three_seconds(&desk));
    let work = desk.turn(0)["work"].clone();
    assert_eq!(work["state"], "needs_review", "{work}");
    assert_eq!(work["began"], 1_060_000);
    let mut steps = json!([
        {"kind":"read","file":"a.txt","count":2,"millis":8_000},
        {"kind":"run","millis":18_000,"failed":true},
        {"kind":"run","millis":7_000},
        {"kind":"read","millis":4_000,"failed":true},
        {"kind":"write","file":"sum.txt","millis":4_000},
        {"kind":"internet","words":"kurs dolar","millis":7_000},
        {"kind":"internet","site":"example.com","millis":7_000,"failed":true},
    ]);
    assert_eq!(work["steps"], steps);
    desk.reopen();
    let again = desk.turn(0)["work"].clone();
    assert_eq!((&again["began"], &again["steps"]), (&work["began"], &steps));

    // An hour without a connection is no part of any step.
    desk.clock.0.fetch_add(3_600_000, Ordering::SeqCst);
    let brain = Thinks::of(&desk, [run("late"), Err(Trouble::NeedsBrain)]);
    run_until_idle(desk.workspace(), &brain, &takes_three_seconds(&desk));
    let work = desk.turn(0)["work"].clone();
    let late = json!({"kind":"run","millis":7_000});
    steps.as_array_mut().unwrap().push(late);
    assert_eq!(
        (&work["began"], &work["steps"]),
        (&json!(1_060_000), &steps)
    );
    // The answer says what was done. No list stands beside it.
    let brain = Thinks::of(&desk, [say("3")]);
    run_until_idle(desk.workspace(), &brain, &takes_three_seconds(&desk));
    let work = desk.turn(0)["work"].clone();
    assert_eq!(work["state"], "finished", "{work}");
    assert_eq!(work["began"], 1_060_000);
    assert_eq!(work.get("steps"), None);
}

/// Tools that cannot read b.txt.
struct Half(Bench);
impl Tools for Half {
    fn specs(&self) -> Vec<ToolSpec> {
        self.0.specs()
    }
    fn about(&self, folder: &Path, call: &Call) -> Vec<String> {
        match call.arguments["path"].as_str() {
            Some("both") => vec!["a.txt".into(), "b.txt".into()],
            _ => self.0.about(folder, call),
        }
    }
    fn run(&self, folder: &Path, call: &Call, stop: &dyn Cancellation) -> Outcome {
        let mut outcome = done("1", &[]);
        match &mut outcome {
            Outcome::Done { unread, .. } if call.tool == "read_file" => {
                unread.push("b.txt".into());
                outcome
            }
            _ => self.0.run(folder, call, stop),
        }
    }
    fn open(&self, file: &Path, stop: &dyn Cancellation) -> Result<Opened, String> {
        self.0.open(file, stop)
    }
}

// Fault: one of two files does not open. The step does not say that both were
// read.
#[test]
fn a_file_that_did_not_open_is_told_apart() {
    let desk = Desk::new();
    desk.ask("Add these up", &[("a.txt", b"1"), ("b.txt", b"?")]);
    let brain = Thinks::of(
        &desk,
        [
            call("r", "read_file", json!({"path":"both"})),
            call("again", "read_file", json!({"path":"attached/b.txt"})),
            Err(Trouble::Offline),
        ],
    );
    run_until_idle(desk.workspace(), &brain, &Half(Bench::default()));
    let work: Value = desk.turn(0)["work"].clone();
    assert_eq!(
        work["steps"],
        json!([
            {"kind":"read","file":"a.txt","millis":4_000},
            {"kind":"read","file":"b.txt","millis":4_000,"failed":true},
        ])
    );
}
