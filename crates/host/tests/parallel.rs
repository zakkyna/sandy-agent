//! One chat, several tasks at the same time.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;
use desk::{Bench, Desk};
use prepared::{call, say};
use sandy_core::agent::{Brain, Entry, Outcome, Step, ToolSpec, Trouble};
use sandy_core::ports::Cancellation;
use sandy_host::agent::{Hands, WORKERS, run, run_until_idle};
use serde_json::json;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

type Answer = dyn Fn(&str, &[Entry], &dyn Cancellation) -> Result<Step, Trouble> + Send + Sync;

/// A brain that answers by what is asked, as several requests come at once.
struct Talker(Box<Answer>);

fn talker(
    answer: impl Fn(&str, &[Entry], &dyn Cancellation) -> Result<Step, Trouble> + Send + Sync + 'static,
) -> Talker {
    Talker(Box::new(answer))
}

impl Brain for Talker {
    fn next(
        &self,
        _rules: &str,
        talk: &[Entry],
        _tools: &[ToolSpec],
        stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        let asked = talk.iter().rev().find_map(|entry| match entry {
            Entry::Person { text, .. } => Some(text.as_str()),
            _ => None,
        });
        (self.0)(asked.unwrap(), talk, stop)
    }
    fn ready(&self) -> bool {
        true
    }
}

/// How many are inside at once, and a wait for that.
#[derive(Default)]
struct Meeting(Mutex<usize>, Condvar);

impl Meeting {
    /// Comes in and stays until `all` are there. False when they never are.
    fn meet(&self, all: usize) -> bool {
        let mut inside = self.0.lock().unwrap();
        *inside += 1;
        self.1.notify_all();
        let (inside, _) = self
            .1
            .wait_timeout_while(inside, Duration::from_secs(30), |inside| *inside < all)
            .unwrap();
        *inside >= all
    }
}

/// Lets every worker of the program work until `done`.
fn work_until(desk: &mut Desk, brain: &dyn Brain, tools: &Bench, done: impl Fn(&Desk) -> bool) {
    let hands = Hands::default();
    let open = &*desk;
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| run(open.workspace(), brain, tools, &hands));
        }
        let until = Instant::now() + Duration::from_secs(60);
        let ended = loop {
            if done(open) {
                break true;
            }
            if Instant::now() > until {
                break false;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let turns = open.turns();
        open.workspace().close();
        assert!(ended, "{turns:#?}");
    });
    desk.reopen();
}

fn state(desk: &Desk, number: usize) -> String {
    desk.turn(number)["work"]["state"].as_str().unwrap().into()
}

fn ended(desk: &Desk) -> bool {
    desk.turns()
        .iter()
        .all(|turn| turn["work"]["state"] == "finished")
}

/// The number under which the brain is told of the task that asks for `text`.
fn task(talk: &[Entry], text: &str) -> Option<i64> {
    talk.iter().find_map(|entry| match entry {
        Entry::Sandy(words) => words.lines().find_map(|line| {
            let (number, asked) = line.split_once(": ")?;
            (asked == text).then(|| number.parse().ok())?
        }),
        _ => None,
    })
}

fn steps(talk: &[Entry]) -> usize {
    talk.iter()
        .filter(|entry| matches!(entry, Entry::Call(_)))
        .count()
}

// Owner: "I chat in one conversation, and there are tasks worked on in parallel."
#[test]
fn requests_of_one_chat_are_worked_on_at_the_same_time() {
    let mut desk = Desk::new();
    for text in ["Plan a trip", "Write a letter", "Compare two phones"] {
        desk.ask(text, &[]);
    }
    let meeting = Meeting::default();
    let brain = talker(move |asked, _, _| {
        assert!(meeting.meet(3), "{asked} was alone");
        say(&format!("Done: {asked}"))
    });
    work_until(&mut desk, &brain, &Bench::default(), ended);
    assert_eq!(desk.turn(0)["reply"]["text"], "Done: Plan a trip");
    assert_eq!(desk.turn(1)["reply"]["text"], "Done: Write a letter");
    assert_eq!(desk.turn(2)["reply"]["text"], "Done: Compare two phones");
}

// Fault: workers that take from one list must not take the same request twice.
#[test]
fn each_request_is_worked_on_once() {
    let mut desk = Desk::new();
    let texts: Vec<_> = (0..12).map(|number| format!("Request {number}")).collect();
    for text in &texts {
        desk.ask(text, &[]);
    }
    let asked = std::sync::Arc::new(Mutex::new(Vec::new()));
    let log = std::sync::Arc::clone(&asked);
    let brain = talker(move |asked, _, _| {
        log.lock().unwrap().push(asked.to_string());
        std::thread::sleep(Duration::from_millis(5));
        say("ok")
    });
    work_until(&mut desk, &brain, &Bench::default(), ended);
    let mut asked = asked.lock().unwrap().clone();
    asked.sort();
    let mut texts = texts;
    texts.sort();
    assert_eq!(asked, texts);
}

// Use: the person corrects a request before its result is there. The AI is told
// that the first is still being worked on, waits for it and changes its file.
// Closing the program in between changes nothing.
#[test]
fn a_request_can_wait_for_the_one_it_corrects() {
    let mut desk = Desk::new();
    desk.ask("Make the price list", &[]);
    let brain = talker(|asked, talk, _| match (asked, steps(talk)) {
        ("Make the price list", 0) => Err(Trouble::Offline),
        (_, 0) => {
            let task = task(talk, "Make the price list").expect("told of the first");
            call("w", "wait_for_task", json!({"task": task}))
        }
        _ => panic!("{asked}: {talk:#?}"),
    });
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    desk.ask("Make coffee 20", &[]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert_eq!(state(&desk, 1), "pending");
    assert_eq!(
        desk.turn(1)["work"]["waitsFor"],
        desk.turn(0)["work"]["workId"]
    );
    desk.reopen();
    let brain = talker(|_, talk, _| {
        let waited = talk.iter().any(|entry| {
            matches!(entry, Entry::Outcome { outcome: Outcome::Done { text, .. }, .. } if text.starts_with("It has ended"))
        });
        let first = matches!(&talk[talk.len() - 1], Entry::Outcome { outcome: Outcome::Done { text, .. }, .. } if text == "saved");
        let corrects = talk
            .iter()
            .any(|entry| matches!(entry, Entry::Person { text, .. } if text == "Make coffee 20"));
        if first {
            return say("ok");
        }
        assert_eq!(waited, corrects, "{talk:#?}");
        if corrects && !talk.iter().any(|entry| matches!(entry, Entry::Outcome { outcome: Outcome::Done { text, .. }, .. } if text == "coffee 10")) {
            return call("r", "read_file", json!({"path": "results/prices.txt"}));
        }
        let text = if corrects { "coffee 20" } else { "coffee 10" };
        call(
            "f",
            "write_file",
            json!({"name": "prices.txt", "text": text}),
        )
    });
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert_eq!(state(&desk, 1), "pending", "it still waits");
    desk.clock
        .0
        .fetch_add(61_000, std::sync::atomic::Ordering::SeqCst);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert!(ended(&desk), "{:#?}", desk.turns());
    assert_eq!(desk.turn(0)["reply"]["files"][0]["version"], 1);
    let corrected = &desk.turn(1)["reply"]["files"][0];
    assert_eq!(corrected["version"], 2);
    assert_eq!(desk.file_bytes(corrected), b"coffee 20");
}

// Fault: what was waited for never comes. The one that waits is told and goes on.
#[test]
fn a_request_does_not_wait_for_a_task_that_was_stopped() {
    let desk = Desk::new();
    desk.ask("Make the price list", &[]);
    let brain = talker(|asked, talk, _| match asked {
        "Make the price list" => Err(Trouble::Offline),
        _ if steps(talk) == 0 => {
            let task = task(talk, "Make the price list").unwrap();
            call("w", "wait_for_task", json!({"task": task}))
        }
        _ => match &talk[talk.len() - 1] {
            Entry::Outcome {
                outcome: Outcome::Done { text, .. },
                ..
            } => say(text),
            other => panic!("{other:?}"),
        },
    });
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    desk.ask("Make coffee 20", &[]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert_eq!(desk.control(0, "stop")["status"], "ok");
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let said = desk.turn(1)["reply"]["text"].to_string();
    assert!(said.contains("nothing came of it"), "{:#?}", desk.turns());
}

// Fault: two tasks side by side both call their file poster.txt. Neither may pass
// for a new version of the other.
#[test]
fn files_of_tasks_side_by_side_stay_apart() {
    let mut desk = Desk::new();
    desk.ask("A poster for the school", &[]);
    desk.ask("A poster for the choir", &[]);
    let meeting = Meeting::default();
    let brain = talker(move |asked, talk, _| {
        if steps(talk) == 0 {
            assert!(meeting.meet(2));
            let poster = json!({"name": "poster.txt", "text": asked});
            return call("p", "write_file", poster);
        }
        say("ok")
    });
    work_until(&mut desk, &brain, &Bench::default(), ended);
    let mut names = Vec::new();
    for (number, text) in ["A poster for the school", "A poster for the choir"]
        .iter()
        .enumerate()
    {
        let file = &desk.turn(number)["reply"]["files"][0];
        assert_eq!(file["version"], 1);
        assert_eq!(desk.file_bytes(file), text.as_bytes());
        names.push(file["name"].as_str().unwrap().to_string());
    }
    names.sort();
    assert_eq!(names, ["poster (2).txt", "poster.txt"]);
}

// Use: Stop on one task leaves the others alone.
#[test]
fn stop_ends_only_the_task_it_is_pressed_on() {
    let mut desk = Desk::new();
    desk.ask("A long one", &[]);
    desk.ask("Another", &[]);
    let meeting = std::sync::Arc::new(Meeting::default());
    let inside = std::sync::Arc::clone(&meeting);
    let brain = talker(move |asked, _, stop| {
        assert!(inside.meet(2));
        if asked == "Another" {
            // Until the other was stopped.
            assert!(inside.meet(4));
            assert!(!stop.cancelled());
            return say("Done");
        }
        while !stop.cancelled() {
            std::thread::sleep(Duration::from_millis(5));
        }
        inside.meet(0);
        say("Too late")
    });
    let pressed = std::sync::atomic::AtomicBool::new(false);
    work_until(&mut desk, &brain, &Bench::default(), |desk| {
        if *meeting.0.lock().unwrap() >= 2
            && !pressed.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            assert_eq!(desk.control(0, "stop")["status"], "ok");
        }
        state(desk, 1) == "finished"
    });
    assert_eq!(state(&desk, 0), "stopped");
    assert_eq!(desk.turn(1)["reply"]["text"], "Done");
}

// Fault: a task waits for a yes while another ends with a file. What it has done
// so far is not done again.
#[test]
fn a_file_of_another_task_does_not_undo_what_was_done() {
    let desk = Desk::new();
    desk.ask("Make the price list", &[]);
    let brain = talker(|asked, talk, _| match (asked, steps(talk)) {
        ("Make the price list", 0) if talk.len() < 2 => call(
            "f",
            "write_file",
            json!({"name": "prices.txt", "text": "coffee 10"}),
        ),
        ("Make the price list", _) => say("ok"),
        (_, 0) => call("d", "run_program", json!({})),
        (_, 1) => call(
            "a",
            "open_address",
            json!({"address": "https://example.org/hours?a=48291"}),
        ),
        _ => say("Open until five."),
    });
    // The later one goes first, up to its question.
    let first = desk.turn(0)["work"]["workId"].as_str().unwrap().to_string();
    let hold = |state: &str| {
        desk.db()
            .execute("UPDATE work SET state=?2 WHERE id=?1", [&first, state])
            .unwrap();
    };
    hold("pending_inputs");
    desk.ask("When is the museum open?", &[]);
    let tools = Bench::default();
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(state(&desk, 1), "needs_permission");
    hold("pending");
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(state(&desk, 0), "finished");
    assert_eq!(desk.answer(1, "yes")["status"], "ok");
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(desk.turn(1)["reply"]["text"], "Open until five.");
    let programs = tools
        .ran()
        .iter()
        .filter(|ran| *ran == "run_program d")
        .count();
    assert_eq!(programs, 1);
}
