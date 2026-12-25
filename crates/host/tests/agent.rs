//! The loop, with a prepared brain.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use desk::{Bench, Desk, done};
use prepared::{Prepared, call, say};
use sandy_core::agent::{Brain, Entry, Outcome, Step, ToolSpec, Trouble};
use sandy_core::ports::{Cancellation, UnixMillis};
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};

fn write(id: &str, name: &str, text: &str) -> Result<Step, Trouble> {
    call(id, "write_file", json!({"name":name,"text":text}))
}
fn run(id: &str) -> Result<Step, Trouble> {
    call(id, "run_program", json!({}))
}
fn work(desk: &Desk, number: usize, brain: &dyn Brain, tools: &Bench) -> Value {
    run_until_idle(desk.workspace(), brain, tools);
    desk.turn(number)
}
fn state(turn: &Value) -> (&str, &str) {
    (
        turn["work"]["state"].as_str().unwrap_or_default(),
        turn["work"]["trouble"]["code"].as_str().unwrap_or_default(),
    )
}
fn last_outcome(shown: &[Entry]) -> &Outcome {
    shown
        .iter()
        .rev()
        .find_map(|entry| match entry {
            Entry::Outcome { outcome, .. } => Some(outcome),
            _ => None,
        })
        .unwrap()
}
fn sandy_words(shown: &[Entry]) -> String {
    match shown.last() {
        Some(Entry::Sandy(words)) => words.clone(),
        other => panic!("Sandy said nothing: {other:?}"),
    }
}

// Use: a person writes something without a file, and the answer is still there
// after the program was closed and opened again.
#[test]
fn an_answer_stands_in_the_chat_after_a_restart() {
    let mut desk = Desk::new();
    let sent = desk.ask("Make this politer: the tap still leaks!", &[]);
    assert_eq!(sent["receipt"]["work"][0]["state"], "pending");
    let brain = Prepared::new([say("Could you please look at the tap?")]);
    work(&desk, 0, &brain, &Bench::default());
    desk.reopen();
    let turn = desk.turn(0);
    assert_eq!(state(&turn).0, "finished");
    assert_eq!(
        turn["reply"],
        json!({"text":"Could you please look at the tap?","files":[],"did":[]})
    );
}

// Use: a file comes in, is read, and a new file is handed back.
#[test]
fn a_made_file_is_handed_over_with_what_was_done() {
    let desk = Desk::new();
    desk.ask("Split the costs", &[("notes.txt", b"taxi 10")]);
    let brain = Prepared::new([
        call("c1", "read_file", json!({"path":"attached/notes.txt"})),
        write("c2", "Ana.txt", "Ana owes 5"),
        say("Ana owes 5."),
    ]);
    let turn = work(&desk, 0, &brain, &Bench::default());
    let file = &turn["reply"]["files"][0];
    assert_eq!(
        (&file["name"], &file["version"], &file["mediaType"]),
        (&json!("Ana.txt"), &json!(1), &json!("text/plain"))
    );
    assert_eq!(desk.file_bytes(file), b"Ana owes 5");
    assert_eq!(
        turn["reply"]["did"],
        json!([{"kind":"read","times":1,"files":["notes.txt"]},{"kind":"write","times":1,"files":["Ana.txt"]}])
    );
    let shown = brain.shown.lock().unwrap();
    assert_eq!(
        shown[0],
        [Entry::Person {
            text: "Split the costs".into(),
            files: vec!["attached/notes.txt".into()]
        }]
    );
    assert_eq!(last_outcome(&shown[1]), &done("taxi 10", &[]));
    assert_eq!(desk.folders(), 0);
}

// Use: a correction is the next message. The brain sees the job before in full,
// older ones short, and the same name becomes the next version.
#[test]
fn a_correction_makes_the_next_version_of_the_same_file() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("A list", &[]);
    work(
        &desk,
        0,
        &Prepared::new([write("a", "list.txt", "small"), say("Here.")]),
        &tools,
    );
    desk.ask("Larger", &[]);
    work(
        &desk,
        1,
        &Prepared::new([write("b", "list.txt", "large"), say("Larger.")]),
        &tools,
    );
    desk.ask("Thanks. Read it to me", &[]);
    let brain = Prepared::new([
        call("c", "read_file", json!({"path":"results/list.txt"})),
        say("large"),
    ]);
    work(&desk, 2, &brain, &tools);
    let (first, second) = (desk.turn(0), desk.turn(1));
    assert_eq!(second["reply"]["files"][0]["version"], 2);
    assert_eq!(desk.file_bytes(&first["reply"]["files"][0]), b"small");
    let shown = brain.shown.lock().unwrap();
    let person = |text: &str| Entry::Person {
        text: text.into(),
        files: vec![],
    };
    let said = |text: &str, files: &[&str]| Entry::Said {
        text: text.into(),
        files: files.iter().map(|file| file.to_string()).collect(),
        keep: None,
    };
    assert_eq!(
        shown[0][..3],
        [
            person("A list"),
            said("Here.", &["results/list.txt"]),
            person("Larger")
        ]
    );
    assert!(
        matches!(&shown[0][4], Entry::Call(call) if call.id == "b"),
        "{:?}",
        shown[0]
    );
    assert_eq!(shown[0][6], said("Larger.", &["results/list.txt"]));
    assert_eq!(shown[0][7], person("Thanks. Read it to me"));
    assert_eq!(last_outcome(&shown[1]), &done("large", &[]));
}

// Use: two different files with one name in a chat keep both names apart.
#[test]
fn a_second_file_of_the_same_name_is_numbered() {
    let desk = Desk::new();
    desk.ask("One", &[("bill.txt", b"first")]);
    work(&desk, 0, &Prepared::new([say("ok")]), &Bench::default());
    desk.ask("Two", &[("bill.txt", b"second")]);
    let brain = Prepared::new([
        call("c", "read_file", json!({"path":"attached/bill (2).txt"})),
        say("ok"),
    ]);
    work(&desk, 1, &brain, &Bench::default());
    let shown = brain.shown.lock().unwrap();
    assert_eq!(
        shown[0].last(),
        Some(&Entry::Person {
            text: "Two".into(),
            files: vec!["attached/bill (2).txt".into()]
        })
    );
    assert_eq!(last_outcome(&shown[1]), &done("second", &[]));
}

// Fault: the file is still on its way when the message arrives.
#[test]
fn a_job_waits_for_its_file() {
    let desk = Desk::new();
    let sent = desk.say("Read it", &[("late.txt", b"here now")]);
    assert_eq!(sent["receipt"]["work"][0]["state"], "pending_inputs");
    let brain = Prepared::new([say("Read.")]);
    assert_eq!(
        state(&work(&desk, 0, &brain, &Bench::default())).0,
        "pending_inputs"
    );
    let mut put = desk::put("late.txt", b"here now");
    put["itemId"] = "item1-0".into();
    assert_eq!(desk.request(&put)["status"], "ok");
    assert_eq!(
        state(&work(&desk, 0, &brain, &Bench::default())).0,
        "finished"
    );
}

// Misuse: an order hidden in a file makes the brain ask for a tool that sends,
// or for one that does not exist.
#[test]
fn a_tool_the_gate_does_not_allow_never_runs() {
    let desk = Desk::new();
    desk.ask("Read it", &[]);
    let tools = Bench::default();
    let brain = Prepared::new([
        call("c1", "send_mail", json!({})),
        call("c2", "wipe_disk", json!({})),
        say("I could not."),
    ]);
    let turn = work(&desk, 0, &brain, &tools);
    assert!(tools.ran().is_empty());
    assert_eq!(turn["reply"]["did"], json!([]));
    let shown = brain.shown.lock().unwrap();
    for number in [1, 2] {
        assert!(matches!(last_outcome(&shown[number]), Outcome::Refused(_)));
    }
}

// Misuse: a program changes a file the person gave. Nothing is handed over, and
// Try again starts from fresh copies.
#[test]
fn a_changed_original_stops_the_job() {
    let desk = Desk::new();
    desk.ask("Tidy it", &[("notes.txt", b"mine")]);
    let tools = Bench::running(|folder, _, _| {
        let original = folder.join("attached/notes.txt");
        std::fs::remove_file(&original).unwrap();
        std::fs::write(original, "changed").unwrap();
        std::fs::write(folder.join("out/tidy.txt"), "tidy").unwrap();
        None
    });
    let brain = Prepared::new([run("c1"), say("Done."), say("Again.")]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn), ("needs_review", "broken"));
    assert_eq!(turn["reply"], Value::Null);
    assert_eq!(desk.control(0, "resume")["status"], "ok");
    assert_eq!(state(&work(&desk, 0, &brain, &tools)).0, "finished");
    assert_eq!(brain.shown.lock().unwrap()[2].len(), 1, "it starts over");
}

// Fault: a made file does not open.
#[test]
fn a_file_that_does_not_open_goes_back_to_the_brain() {
    let desk = Desk::new();
    desk.ask("Make a note", &[]);
    let brain = Prepared::new([
        write("c1", "note.txt", "damaged"),
        say("Here."),
        write("c2", "note.txt", "good"),
        say("Here now."),
    ]);
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(turn["reply"]["text"], "Here now.");
    assert_eq!(desk.file_bytes(&turn["reply"]["files"][0]), b"good");
    let words = sandy_words(&brain.shown.lock().unwrap()[2]);
    assert!(
        words.contains("note.txt") && words.contains("It is damaged."),
        "{words}"
    );
}

// Fault: the brain never gets a made file right.
#[test]
fn the_third_file_that_does_not_open_ends_in_trouble() {
    let desk = Desk::new();
    desk.ask("Make a note", &[]);
    let brain = Prepared::new([
        write("c1", "note.txt", "damaged"),
        say("1"),
        say("2"),
        say("3"),
    ]);
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(state(&turn), ("needs_review", "broken"));
    assert_eq!(turn["reply"], Value::Null);
}

// Misuse: a program leaves a link in out/ that points at a file of the person.
#[test]
fn a_link_in_the_drafts_is_not_handed_over() {
    let desk = Desk::new();
    let secret = desk.temp.path().join("secret.txt");
    std::fs::write(&secret, "private").unwrap();
    desk.ask("Make it", &[]);
    let tools = Bench::running(move |folder, _, _| {
        std::os::unix::fs::symlink(&secret, folder.join("out/copy.txt")).unwrap();
        None
    });
    let turn = work(&desk, 0, &Prepared::new([run("c1"), say("Done.")]), &tools);
    assert_eq!(turn["reply"]["files"], json!([]));
}

/// A brain that lets the test act while it is asked.
struct During<F>(Prepared, F, std::sync::atomic::AtomicUsize);
impl<F: Fn(usize) + Send + Sync> Brain for During<F> {
    fn next(
        &self,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        (self.1)(self.2.fetch_add(1, Ordering::SeqCst));
        self.0.next(rules, talk, tools, stop)
    }
    fn ready(&self) -> bool {
        true
    }
}

// Use: the person presses Stop while a program works.
#[test]
fn stop_ends_the_program_and_keeps_its_drafts_out() {
    let desk = std::sync::Arc::new(Desk::new());
    desk.ask("Take long", &[]);
    desk.ask("Then this", &[]);
    let pressed = desk.clone();
    let told = std::sync::Arc::new(AtomicBool::new(false));
    let heard = told.clone();
    let tools = Bench::running(move |folder, _, stop| {
        std::fs::write(folder.join("out/half.txt"), "half").unwrap();
        assert_eq!(pressed.control(0, "stop")["status"], "ok");
        heard.store(stop.cancelled(), Ordering::SeqCst);
        None
    });
    let brain = Prepared::new([run("c1"), say("Second.")]);
    run_until_idle(desk.workspace(), &brain, &tools);
    assert!(told.load(Ordering::SeqCst));
    assert_eq!(state(&desk.turn(0)).0, "stopped");
    assert_eq!(desk.turn(0)["reply"], Value::Null);
    assert_eq!(desk.turn(1)["reply"]["text"], "Second.");
    assert!(brain.shown.lock().unwrap()[1].contains(&Entry::Sandy("This was stopped.".into())));
    let ended: i64 = desk
        .db()
        .query_row(
            "SELECT count(*) FROM calls WHERE ended IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ended, 0, "a late outcome is not written");
    assert_eq!(desk.folders(), 0);
}

// Fault: a brain that was asked before a pause answers after it.
#[test]
fn a_late_answer_after_a_pause_changes_nothing() {
    let desk = Desk::new();
    desk.ask("Hello", &[]);
    let pause = |number| {
        if number == 0 {
            assert_eq!(desk.control(0, "pause")["status"], "ok");
        }
    };
    let brain = During(
        Prepared::new([say("late"), say("on time")]),
        pause,
        Default::default(),
    );
    assert_eq!(
        state(&work(&desk, 0, &brain, &Bench::default())).0,
        "paused"
    );
    assert_eq!(desk.control(0, "resume")["status"], "ok");
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(turn["reply"]["text"], "on time");
}

// Fault: a brain goes on asking for tools without end.
#[test]
fn after_sixty_calls_it_says_how_far_it_got() {
    let desk = Desk::new();
    desk.ask("Go on for ever", &[]);
    let mut steps: Vec<_> = (0..60).map(|n| run(&format!("c{n}"))).collect();
    steps.push(say("I got this far."));
    let tools = Bench::default();
    let asked = std::sync::Mutex::new(Vec::new());
    struct Counting<'a>(Prepared, &'a std::sync::Mutex<Vec<usize>>);
    impl Brain for Counting<'_> {
        fn next(
            &self,
            rules: &str,
            talk: &[Entry],
            tools: &[ToolSpec],
            stop: &dyn Cancellation,
        ) -> Result<Step, Trouble> {
            self.1.lock().unwrap().push(tools.len());
            self.0.next(rules, talk, tools, stop)
        }
        fn ready(&self) -> bool {
            true
        }
    }
    let brain = Counting(Prepared::new(steps), &asked);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(tools.ran().len(), 60);
    assert_eq!(turn["reply"]["text"], "I got this far.");
    assert_eq!(asked.lock().unwrap().last(), Some(&0));
}

// Fault: one job runs for a quarter of an hour.
#[test]
fn after_fifteen_minutes_it_stops_calling_tools() {
    let desk = Desk::new();
    desk.ask("Take long", &[]);
    let clock = desk.clock.clone();
    let tools = Bench::running(move |_, _, _| {
        clock.0.fetch_add(15 * 60 * 1000, Ordering::SeqCst);
        None
    });
    let brain = Prepared::new([run("c1"), run("c2")]);
    assert_eq!(
        state(&work(&desk, 0, &brain, &tools)),
        ("needs_review", "too_long")
    );
    assert_eq!(tools.ran(), ["run_program c1"]);
}

// Fault: the network is down, then back.
#[test]
fn offline_work_goes_on_after_a_minute() {
    let desk = Desk::new();
    desk.ask("Hello", &[]);
    let brain = Prepared::new([Err(Trouble::Offline), say("Back.")]);
    assert_eq!(
        state(&work(&desk, 0, &brain, &Bench::default())),
        ("needs_review", "offline")
    );
    desk.clock.0.fetch_add(59_000, Ordering::SeqCst);
    assert_eq!(
        state(&work(&desk, 0, &brain, &Bench::default())),
        ("needs_review", "offline")
    );
    desk.clock.0.fetch_add(1_000, Ordering::SeqCst);
    assert_eq!(
        state(&work(&desk, 0, &brain, &Bench::default())).0,
        "finished"
    );
}

// Fault: the plan's limit is reached, and one job's trouble holds back no other.
#[test]
fn a_limit_waits_until_its_time_and_holds_back_nobody() {
    let desk = Desk::new();
    desk.ask("One", &[]);
    desk.ask("Two", &[]);
    let until = desk.clock.0.load(Ordering::SeqCst) + 5_000;
    let brain = Prepared::new([
        Err(Trouble::Limit {
            until: Some(UnixMillis(until)),
        }),
        say("Second."),
        say("First."),
    ]);
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(
        turn["work"]["trouble"],
        json!({"code":"limit","until":until})
    );
    assert_eq!(desk.turn(1)["reply"]["text"], "Second.");
    desk.clock.0.store(until, Ordering::SeqCst);
    assert_eq!(
        work(&desk, 0, &brain, &Bench::default())["reply"]["text"],
        "First."
    );
}

// Use: the first message is written before anyone signed in.
#[test]
fn work_without_a_brain_goes_on_once_there_is_one() {
    struct SignIn(Prepared, AtomicBool);
    impl Brain for SignIn {
        fn next(
            &self,
            rules: &str,
            talk: &[Entry],
            tools: &[ToolSpec],
            stop: &dyn Cancellation,
        ) -> Result<Step, Trouble> {
            if !self.ready() {
                return Err(Trouble::NeedsBrain);
            }
            self.0.next(rules, talk, tools, stop)
        }
        fn ready(&self) -> bool {
            self.1.load(Ordering::SeqCst)
        }
    }
    let desk = Desk::new();
    desk.ask("Hello", &[]);
    let brain = SignIn(Prepared::new([say("Hi.")]), AtomicBool::new(false));
    assert_eq!(
        state(&work(&desk, 0, &brain, &Bench::default())),
        ("needs_review", "needs_brain")
    );
    brain.1.store(true, Ordering::SeqCst);
    assert_eq!(
        work(&desk, 0, &brain, &Bench::default())["reply"]["text"],
        "Hi."
    );
}

// Fault: the conversation no longer fits.
#[test]
fn a_conversation_too_long_is_sent_once_more_with_less() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("One", &[]);
    work(
        &desk,
        0,
        &Prepared::new([run("a"), say("Done one.")]),
        &tools,
    );
    desk.ask("Two", &[]);
    let brain = Prepared::new([Err(Trouble::TooLong), say("Done two.")]);
    assert_eq!(work(&desk, 1, &brain, &tools)["reply"]["text"], "Done two.");
    let shown = brain.shown.lock().unwrap();
    assert!(shown[1].len() < shown[0].len());
    assert!(!shown[1].iter().any(|entry| matches!(entry, Entry::Call(_))));
}

/// Queues `text` behind the job of the first message.
fn follow(desk: &Desk, number: u64, text: &str) -> Value {
    let work = desk.turn(0)["work"].clone();
    let mut request = desk::message(number, text, &[]);
    request["timing"] = json!({"kind":"queue_next","targetWorkId":work["workId"],"targetRevision":work["revision"]});
    desk.request(&request)
}

// Use: more is written while Sandy still works; it runs after, in order.
#[test]
fn follow_ups_run_after_the_job_they_follow_in_order() {
    let desk = Desk::new();
    desk.ask("One", &[]);
    assert_eq!(follow(&desk, 2, "Two")["status"], "ok");
    assert_eq!(follow(&desk, 3, "Three")["status"], "ok");
    assert_eq!(desk.turn(1)["queued"]["held"], false);
    let brain = Prepared::new([say("1"), say("2"), say("3")]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let answers: Vec<_> = desk
        .turns()
        .iter()
        .map(|turn| turn["reply"]["text"].clone())
        .collect();
    assert_eq!(answers, ["1", "2", "3"]);
}

// Use: the person stops a job; what waited behind it stays for them to decide.
#[test]
fn a_follow_up_of_a_stopped_job_is_held() {
    let desk = Desk::new();
    desk.ask("One", &[]);
    assert_eq!(follow(&desk, 2, "Two")["status"], "ok");
    assert_eq!(desk.control(0, "stop")["status"], "ok");
    run_until_idle(desk.workspace(), &Prepared::new([]), &Bench::default());
    assert_eq!(desk.turn(1)["queued"]["held"], true);
    assert_eq!(desk.turn(1)["work"], Value::Null);
}

// Fault: the program is killed while a tool works. The call runs again on the
// drafts, and the job ends once with one answer.
#[test]
fn a_job_killed_between_begun_and_outcome_ends_once() {
    if let Ok(root) = std::env::var("SANDY_KILL_WORKSPACE") {
        let marker = std::path::PathBuf::from(&root).with_file_name("working");
        let tools = Bench::running(move |folder, _, _| {
            std::fs::write(folder.join("out/half.txt"), "half").unwrap();
            std::fs::write(&marker, "").unwrap();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });
        let workspace = Desk::at(std::path::Path::new(&root));
        run_until_idle(&workspace, &Prepared::new([run("c1")]), &tools);
        return;
    }
    let mut desk = Desk::new();
    desk.ask("Make it", &[]);
    desk.close();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_job_killed_between_begun_and_outcome_ends_once",
        ])
        .env("SANDY_KILL_WORKSPACE", desk.root())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let marker = desk.temp.path().join("working");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !marker.exists() {
        assert!(std::time::Instant::now() < until, "the tool never ran");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let open: i64 = desk
        .db()
        .query_row(
            "SELECT count(*) FROM calls WHERE begun IS NOT NULL AND ended IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(open, 1);
    desk.reopen();
    assert_eq!(state(&desk.turn(0)).0, "interrupted");
    let tools = Bench::running(|folder, _, _| {
        std::fs::write(folder.join("out/whole.txt"), "whole").unwrap();
        None
    });
    let brain = Prepared::new([say("Made.")]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(tools.ran(), ["run_program c1"]);
    assert_eq!(turn["reply"]["text"], "Made.");
    let counts: (i64, i64) = desk
        .db()
        .query_row("SELECT (SELECT count(*) FROM calls), (SELECT count(*) FROM steps WHERE speaker='brain' AND say='Made.')", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(counts, (1, 1));
    // The draft written before the kill is still there and comes along.
    assert_eq!(turn["reply"]["files"].as_array().unwrap().len(), 2);
}

// Fault: the program is killed while it hands the files over.
#[test]
fn a_kill_around_the_hand_over_gives_the_files_once() {
    use sandy_core::ports::IdSource;
    struct Ids;
    impl IdSource for Ids {
        fn id(&self, prefix: &str) -> std::io::Result<String> {
            Ok(format!("{prefix}child{}", std::process::id()))
        }
    }
    if let Ok(root) = std::env::var("SANDY_HANDOVER_WORKSPACE") {
        let point = std::env::var("SANDY_HANDOVER_POINT").unwrap();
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
        let brain = Prepared::new([write("c1", "note.txt", "note"), say("Here.")]);
        run_until_idle(&workspace, &brain, &Bench::default());
        return;
    }
    for point in [
        "after_step",
        "after_outcome",
        "before_finish_commit",
        "after_finish",
    ] {
        let mut desk = Desk::new();
        desk.ask("A note", &[]);
        desk.close();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "a_kill_around_the_hand_over_gives_the_files_once",
            ])
            .env("SANDY_HANDOVER_WORKSPACE", desk.root())
            .env("SANDY_HANDOVER_POINT", point)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(!status.success(), "{point}");
        desk.reopen();
        let steps = match point {
            "after_step" | "after_outcome" => vec![say("Here.")],
            _ => vec![],
        };
        let turn = work(&desk, 0, &Prepared::new(steps), &Bench::default());
        assert_eq!(state(&turn).0, "finished", "{point}");
        assert_eq!(
            turn["reply"]["files"].as_array().unwrap().len(),
            1,
            "{point}"
        );
        assert_eq!(turn["reply"]["files"][0]["version"], 1, "{point}");
    }
}
