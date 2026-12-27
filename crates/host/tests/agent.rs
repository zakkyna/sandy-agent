//! The loop, with a prepared brain.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use desk::{Bench, Desk, done};
use prepared::{Prepared, call, say};
use sandy_core::agent::{Brain, Entry, Outcome, Page, Step, ToolSpec, Tools, Trouble, Web};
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

// Fault: each look for the next request went through every message for every other one, so with
// 5,000 of them the program was busy without end and answered nobody.
#[test]
fn a_long_chat_does_not_hold_up_the_next_request() {
    let desk = Desk::new();
    desk.db()
        .execute_batch(
            r#"WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<5000)
            INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created)
            SELECT 'm'||i,(SELECT id FROM workspace),'general','owner','m'||i,'f','[{"kind":"text","text":"Thanks","marks":[]}]',1 FROM n;
            INSERT INTO work(id,message_id,state) SELECT 'w'||seq,id,'finished' FROM messages;"#,
        )
        .unwrap();
    desk.ask("And now?", &[]);
    let started = std::time::Instant::now();
    let turn = work(
        &desk,
        5000,
        &Prepared::new([say("Now we rest.")]),
        &Bench::default(),
    );
    assert_eq!(state(&turn).0, "finished");
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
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

fn first_list(desk: &Desk) -> Value {
    desk.ask("Make a list.", &[]);
    work(
        desk,
        0,
        &Prepared::new([write("a", "list.txt", "apple"), say("Done.")]),
        &Bench::default(),
    )
}

fn selected_result(file: &Value) -> Value {
    json!({"kind":"reference","target":"result","id":file["fileId"],"version":file["version"].to_string()})
}

fn selected_request(number: u64, selected: &[Value]) -> Value {
    let mut request = desk::message(number, "Read the chosen files.", &[]);
    request["parts"]
        .as_array_mut()
        .unwrap()
        .extend_from_slice(selected);
    request
}

fn selected_text(desk: &Desk) -> String {
    let brain = Prepared::new([say("Read.")]);
    run_until_idle(desk.workspace(), &brain, &sandy_host::tools::Toolbox::new());
    let shown = brain.shown.lock().unwrap();
    let Outcome::Done { text, .. } = last_outcome(&shown[0]) else {
        panic!("The selected text did not open.")
    };
    text.clone()
}

// Fault: a newer version arrives while the request for the original is queued.
#[test]
fn a_selected_result_stays_the_same_while_waiting_and_after_restart() {
    let mut desk = Desk::new();
    let tools = Bench::default();
    let first = first_list(&desk);
    let chosen = selected_result(&first["reply"]["files"][0]);
    desk.ask("Change it.", &[]);
    let request = selected_request(3, &[chosen]);
    let accepted = desk.request(&request);
    assert_eq!(accepted["status"], "ok");
    assert_eq!(desk.control(2, "pause")["status"], "ok");
    let second = work(
        &desk,
        1,
        &Prepared::new([write("b", "list.txt", "pear"), say("Done.")]),
        &tools,
    );
    assert_eq!(second["reply"]["files"][0]["version"], 2);
    desk.reopen();
    assert_eq!(desk.request(&request), accepted);
    assert_eq!(desk.control(2, "resume")["status"], "ok");
    let text = selected_text(&desk);
    assert!(text.contains("apple") && !text.contains("pear"), "{text}");
}

// Use: a person selects two versions together. A real folder already has the
// name Sandy would have used for the older version.
#[test]
fn two_selected_results_with_the_same_name_are_read_in_the_chosen_order() {
    let desk = Desk::new();
    let first = first_list(&desk);
    desk.ask("Change it and sort the other list.", &[]);
    let tools = sorts(&[("list.txt", "pear"), ("v1/list.txt", "cherry")]);
    let second = work(&desk, 1, &Prepared::new([run("a"), say("Done.")]), &tools);
    let selected = [
        selected_result(&second["reply"]["files"][0]),
        selected_result(&first["reply"]["files"][0]),
        selected_result(&second["reply"]["files"][1]),
    ];
    assert_eq!(
        desk.request(&selected_request(3, &selected))["status"],
        "ok"
    );
    let text = selected_text(&desk);
    let positions = ["pear", "apple", "cherry"].map(|word| text.find(word).expect(word));
    assert!(positions.is_sorted(), "{text}");
}

// Misuse: a file ID is from another version or is unknown.
#[test]
fn a_selected_result_must_match_the_file_id_and_version() {
    let desk = Desk::new();
    let first = first_list(&desk);
    for (key, value) in [("version", "2"), ("version", "01"), ("id", "gone")] {
        let mut selected = selected_result(&first["reply"]["files"][0]);
        selected[key] = value.into();
        let reply = desk.request(&selected_request(2, &[selected]));
        assert_eq!(reply["code"], "unavailable", "{reply}");
    }
    assert_eq!(desk.turns().len(), 1);
}

// Misuse: even with access to both chats, a result belongs to its own chat.
#[test]
fn a_selected_result_must_belong_to_the_same_chat() {
    let desk = Desk::new();
    let first = first_list(&desk);
    desk.db()
        .execute(
            "INSERT INTO channels SELECT 'other',id,'Other' FROM workspace",
            [],
        )
        .unwrap();
    let mut session = sandy_core::ports::Session::owner();
    session.grants.push("other".into());
    let mut request = selected_request(2, &[selected_result(&first["reply"]["files"][0])]);
    request["channelId"] = "other".into();
    let reply = desk
        .workspace()
        .submit(&session, &serde_json::to_vec(&request).unwrap());
    assert_eq!(serde_json::to_value(reply).unwrap()["code"], "unavailable");
}

// Fault: a job from a previous host names a version that does not match its ID.
#[test]
fn a_queued_selected_result_is_checked_again_before_use() {
    let desk = Desk::new();
    let first = first_list(&desk);
    let request = selected_request(2, &[selected_result(&first["reply"]["files"][0])]);
    let accepted = desk.request(&request);
    assert_eq!(accepted["status"], "ok");
    let id = accepted["receipt"]["message"]["messageId"]
        .as_str()
        .unwrap();
    desk.db()
        .execute(
            "UPDATE messages SET parts=json_set(parts, '$[1].version', '2') WHERE id=?1",
            [id],
        )
        .unwrap();
    let turn = work(&desk, 1, &Prepared::new([]), &Bench::default());
    assert_eq!(state(&turn), ("needs_review", "broken"));
}

// Fault: the person forgets the chosen result while another version remains.
#[test]
fn a_forgotten_selected_result_stops_the_job_before_calling_the_brain() {
    let desk = Desk::new();
    let tools = Bench::default();
    let first = first_list(&desk);
    desk.ask("Change it.", &[]);
    work(
        &desk,
        1,
        &Prepared::new([write("a", "list.txt", "pear"), say("Done.")]),
        &tools,
    );
    let request = selected_request(3, &[selected_result(&first["reply"]["files"][0])]);
    let accepted = desk.request(&request);
    assert_eq!(accepted["status"], "ok");
    let forgotten = desk.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ForgetRequest","authorityGeneration":"1","channelId":"general","messageId":first["messageId"]}));
    assert_eq!(forgotten["status"], "ok", "{forgotten}");
    assert_eq!(desk.request(&request), accepted);
    let turn = work(&desk, 1, &Prepared::new([]), &tools);
    assert_eq!(state(&turn), ("needs_review", "broken"));
}

// Fault: the selected result is still listed, but its bytes have gone missing.
#[test]
fn a_missing_selected_result_stops_the_job_before_calling_the_brain() {
    let desk = Desk::new();
    let first = first_list(&desk);
    let request = selected_request(2, &[selected_result(&first["reply"]["files"][0])]);
    assert_eq!(desk.request(&request)["status"], "ok");
    let object = desk
        .root()
        .join("files/objects")
        .join(desk::upload::hex(b"apple"));
    std::fs::remove_file(object).unwrap();
    let turn = work(&desk, 1, &Prepared::new([]), &Bench::default());
    assert_eq!(state(&turn), ("needs_review", "broken"));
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
    assert!(shown[0].contains(&Entry::Person {
        text: "Two".into(),
        files: vec!["attached/bill (2).txt".into()]
    }));
    assert_eq!(last_outcome(&shown[1]), &done("second", &[]));
}

// Use: a person adds two files of the same name, such as two photos called
// image.jpg by the phone. The answer has to say which one it means.
#[test]
fn the_answer_tells_two_files_of_one_name_apart() {
    let desk = Desk::new();
    desk.ask(
        "Which first?",
        &[("bill.txt", b"10"), ("bill.txt", b"20"), ("note.txt", b"x")],
    );
    let brain = Prepared::new([say(
        "attached/bill.txt is 10. attached/bill (2).txt is 20. See attached/note.txt.",
    )]);
    assert_eq!(
        work(&desk, 0, &brain, &Bench::default())["reply"]["text"],
        "bill.txt is 10. bill (2).txt is 20. See note.txt."
    );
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

// Fault: the program ends after something went to the internet. Where it went
// stays written down.
#[test]
fn what_a_call_did_on_the_internet_stands_in_the_journal() {
    let desk = Desk::new();
    desk.ask("What is the rate today?", &[]);
    let web = Web {
        words: Some("rate today".into()),
        asked: vec!["First".into(), "Second".into()],
        pages: vec![Page {
            address: "https://bank.example/rate".into(),
            title: "Rate".into(),
        }],
        ..Web::default()
    };
    let did = web.clone();
    let tools = Bench::running(move |_, call, _| {
        let Outcome::Done { text, .. } = done("16,250", &[]) else {
            unreachable!()
        };
        Some(Outcome::Done {
            text,
            pictures: Vec::new(),
            made: Vec::new(),
            unread: Vec::new(),
            web: (call.id == "c1").then(|| did.clone()),
        })
    });
    let brain = Prepared::new([run("c1"), run("c2"), say("16,250.")]);
    run_until_idle(desk.workspace(), &brain, &tools);
    let db = desk.db();
    let mut kept = db.prepare("SELECT web FROM calls ORDER BY step").unwrap();
    let kept: Vec<Option<Web>> = kept
        .query_map([], |r| r.get::<_, Option<String>>(0))
        .unwrap()
        .map(|web| web.unwrap().map(|web| serde_json::from_str(&web).unwrap()))
        .collect();
    assert_eq!(kept, [Some(web), None]);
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
    let mut steps: Vec<_> = (0..60)
        .map(|n| call(&format!("c{n}"), "run_program", json!({"n":n})))
        .collect();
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

// Use: a cheap model made the same call 31 times and was told the same each
// time, while a free day has 50 requests. Closing the program in between does not
// start the count again.
#[test]
fn a_call_that_comes_back_the_same_three_times_ends_the_tools() {
    let mut desk = Desk::new();
    desk.ask("A list", &[]);
    let again = |id| call(id, "read_file", json!({"path":"work/missing.txt"}));
    let brain = Prepared::new([
        write("w", "list.txt", "rice"),
        again("a"),
        again("b"),
        Err(Trouble::Offline),
    ]);
    let tools = Bench::default();
    work(&desk, 0, &brain, &tools);
    desk.reopen();
    desk.clock.0.fetch_add(60_000, Ordering::SeqCst);
    let brain = Prepared::new([again("c"), say("Here is the list.")]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn).0, "finished");
    assert_eq!(desk.file_bytes(&turn["reply"]["files"][0]), b"rice");
    assert_eq!(tools.ran().len(), 4);
    let words = sandy_words(&brain.shown.lock().unwrap()[1]);
    assert!(words.contains("Use no more tools"), "{words}");
}

// Use: a model ran a script that failed in the same way again and again.
#[test]
fn a_program_that_fails_the_same_way_three_times_ends_the_tools() {
    let desk = Desk::new();
    desk.ask("A page", &[]);
    let tools = Bench::running(|_, _, _| Some(done("exit: 1\nstderr:\nnot permitted", &[])));
    let brain = Prepared::new([run("a"), run("b"), run("c"), say("It did not work.")]);
    assert_eq!(state(&work(&desk, 0, &brain, &tools)).0, "finished");
    let words = sandy_words(&brain.shown.lock().unwrap()[3]);
    assert!(words.contains("Use no more tools"), "{words}");
}

// Use: long work is split into a script that remembers its place. It is called
// again and again and prints the same words while a file grows.
#[test]
fn a_program_that_ran_well_is_not_taken_for_a_circle() {
    let desk = Desk::new();
    desk.ask("A long book", &[]);
    let parts = std::sync::atomic::AtomicUsize::new(0);
    let tools = Bench::running(move |folder, _, _| {
        let part = parts.fetch_add(1, Ordering::SeqCst);
        let book = folder.join("out/book.txt");
        let had = std::fs::read_to_string(&book).unwrap_or_default();
        std::fs::write(book, format!("{had}{part}")).unwrap();
        Some(done("exit: 0\nstdout:\nsaved", &["book.txt"]))
    });
    let brain = Prepared::new([
        run("a"),
        run("b"),
        run("c"),
        run("d"),
        run("e"),
        say("Done."),
    ]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn).0, "finished");
    assert_eq!(tools.ran().len(), 5);
    assert_eq!(desk.file_bytes(&turn["reply"]["files"][0]), b"01234");
}

// Fault: long work that does not watch its own time. The time limit ends every
// run with the same words while a file grows.
#[test]
fn a_program_ended_by_the_time_limit_is_not_taken_for_a_circle() {
    let desk = Desk::new();
    desk.ask("A long book", &[]);
    let parts = std::sync::atomic::AtomicUsize::new(0);
    let tools = Bench::running(move |folder, _, _| {
        let part = parts.fetch_add(1, Ordering::SeqCst);
        let book = folder.join("out/book.txt");
        let had = std::fs::read_to_string(&book).unwrap_or_default();
        std::fs::write(book, format!("{had}{part}")).unwrap();
        Some(done("stopped after 120 s\nstdout:\n", &["book.txt"]))
    });
    let brain = Prepared::new([run("a"), run("b"), run("c"), run("d"), say("Done.")]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn).0, "finished");
    assert_eq!(tools.ran().len(), 4);
    assert_eq!(desk.file_bytes(&turn["reply"]["files"][0]), b"0123");
}

// Use: a person lets a script be run again and again while it gets further.
#[test]
fn a_call_that_comes_back_different_goes_on() {
    let desk = Desk::new();
    desk.ask("Count", &[]);
    let count = std::sync::atomic::AtomicUsize::new(0);
    let tools = Bench::running(move |_, _, _| {
        Some(done(&count.fetch_add(1, Ordering::SeqCst).to_string(), &[]))
    });
    let brain = Prepared::new([run("a"), run("b"), run("c"), run("d"), say("Four.")]);
    assert_eq!(state(&work(&desk, 0, &brain, &tools)).0, "finished");
    assert_eq!(tools.ran().len(), 4);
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

// Fault: the plan's limit is reached. The next message waits its turn, so that
// the earlier answer does not become the newer one.
#[test]
fn a_limit_waits_until_its_time_and_the_next_message_waits_too() {
    let desk = Desk::new();
    desk.ask("One", &[]);
    desk.ask("Two", &[]);
    let until = desk.clock.0.load(Ordering::SeqCst) + 5_000;
    let brain = Prepared::new([
        Err(Trouble::Limit {
            until: Some(UnixMillis(until)),
        }),
        say("First."),
        say("Second."),
    ]);
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(
        turn["work"]["trouble"],
        json!({"code":"limit","until":until})
    );
    assert_eq!(state(&desk.turn(1)).0, "pending");
    desk.clock.0.store(until, Ordering::SeqCst);
    assert_eq!(
        work(&desk, 0, &brain, &Bench::default())["reply"]["text"],
        "First."
    );
    assert_eq!(desk.turn(1)["reply"]["text"], "Second.");
}

// Fault: one request breaks. It holds back no other.
#[test]
fn a_broken_job_holds_back_nobody() {
    let desk = Desk::new();
    desk.ask("One", &[]);
    desk.ask("Two", &[]);
    let brain = Prepared::new([Err(Trouble::Broken), say("Second.")]);
    work(&desk, 0, &brain, &Bench::default());
    assert_eq!(desk.turn(1)["reply"]["text"], "Second.");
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

// Fault: a brain that refuses the key while it still calls itself ready, as a
// local server with a key does. It is not asked again and again.
#[test]
fn a_refused_key_is_not_tried_again_by_itself() {
    let desk = Desk::new();
    desk.ask("Hello", &[]);
    let brain = Prepared::new([Err(Trouble::SignedOut), say("Hi.")]);
    assert_eq!(
        state(&work(&desk, 0, &brain, &Bench::default())),
        ("needs_review", "signed_out")
    );
    assert_eq!(brain.shown.lock().unwrap().len(), 1);
}

// Fault: a long chat sent every old turn again, however large, with the first request.
#[test]
fn old_huge_turns_are_cut_from_the_first_request_but_the_newest_stay() {
    fn big(marker: &str, fill: &str) -> String {
        format!("{marker} {}", fill.repeat(7500 - marker.len() - 1))
    }
    let desk = Desk::new();
    let tools = Bench::default();
    for n in 0..4 {
        desk.ask(&big(&format!("req-{n}"), "q"), &[]);
        let brain = Prepared::new([say(&big(&format!("ans-{n}"), "a"))]);
        assert_eq!(state(&work(&desk, n, &brain, &tools)).0, "finished");
    }
    desk.ask("Recent question", &[]);
    let brain = Prepared::new([run("r"), say("Recent answer")]);
    work(&desk, 4, &brain, &tools);
    desk.ask("Please summarize", &[("new.txt", b"data")]);
    let brain = Prepared::new([say("Summary.")]);
    let turn = work(&desk, 5, &brain, &tools);
    assert_eq!(state(&turn).0, "finished");

    let shown = brain.shown.lock().unwrap();
    assert_eq!(shown.len(), 1);
    let first = &shown[0];
    let at = first
        .iter()
        .position(|entry| matches!(entry, Entry::Person { text, .. } if text == "Recent question"))
        .expect("the recent turn is kept");
    let bytes: usize = first[..at]
        .iter()
        .map(|entry| match entry {
            Entry::Person { text, .. } | Entry::Said { text, .. } => text.len(),
            _ => 0,
        })
        .sum();
    assert!(bytes <= 32768, "older text weighs {bytes}");
    assert!(first.iter().any(|entry| matches!(entry, Entry::Sandy(_))));
    assert!(
        first[at..]
            .iter()
            .any(|entry| matches!(entry, Entry::Call(_)))
    );
    assert!(
        first
            .iter()
            .any(|entry| matches!(entry, Entry::Said { text, .. } if text == "Recent answer"))
    );
    assert_eq!(
        first
            .iter()
            .rev()
            .find(|entry| matches!(entry, Entry::Person { .. })),
        Some(&Entry::Person {
            text: "Please summarize".into(),
            files: vec!["attached/new.txt".into()]
        })
    );
    let all = format!("{first:?}");
    assert!(all.contains("req-3") && all.contains("ans-3"));
    assert!(!all.contains("req-0") && !all.contains("ans-0"));
}

// Fault: a plain text conversation had no shorter retry when it did not fit.
#[test]
fn a_too_long_plain_chat_is_retried_without_its_oldest_turn() {
    let desk = Desk::new();
    let tools = Bench::default();
    for (n, name) in ["first", "second", "third"].into_iter().enumerate() {
        desk.ask(&format!("{name}-question"), &[]);
        let brain = Prepared::new([say(&format!("{name}-answer"))]);
        work(&desk, n, &brain, &tools);
    }
    desk.ask("Current question", &[]);
    let brain = Prepared::new([Err(Trouble::TooLong), say("Fine.")]);
    let turn = work(&desk, 3, &brain, &tools);
    assert_eq!(turn["reply"]["text"], "Fine.");

    let shown = brain.shown.lock().unwrap();
    assert_eq!(shown.len(), 2);
    let (full, short) = (format!("{:?}", shown[0]), format!("{:?}", shown[1]));
    assert!(full.contains("first-question") && full.contains("first-answer"));
    assert!(!short.contains("first-question") && !short.contains("first-answer"));
    for kept in [
        "second-question",
        "second-answer",
        "third-question",
        "third-answer",
    ] {
        assert!(short.contains(kept), "lost {kept}");
    }
    assert_eq!(
        shown[1]
            .iter()
            .rev()
            .find(|entry| matches!(entry, Entry::Person { .. })),
        Some(&Entry::Person {
            text: "Current question".into(),
            files: vec![]
        })
    );
}

// Fault. A crowded provider is not retried for the same request.
#[test]
fn a_crowded_provider_is_not_asked_again_after_older_long_turns() {
    let desk = Desk::new();
    let tools = Bench::default();
    for (n, fill) in ["x", "y"].into_iter().enumerate() {
        desk.ask(&fill.repeat(5000), &[]);
        work(&desk, n, &Prepared::new([say("ok")]), &tools);
    }
    desk.ask("Fresh question", &[]);
    let brain = Prepared::new([
        Err(Trouble::Crowded { until: None }),
        say("unexpected retry"),
    ]);
    let turn = work(&desk, 2, &brain, &tools);
    assert_eq!(brain.shown.lock().unwrap().len(), 1);
    assert_ne!(turn["reply"]["text"], "unexpected retry");
}

// Fault. A single oversized request is never sent twice.
#[test]
fn a_too_long_lone_request_is_not_sent_again() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("Only question", &[]);
    let brain = Prepared::new([Err(Trouble::TooLong), say("unexpected retry")]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(brain.shown.lock().unwrap().len(), 1);
    assert_ne!(turn["reply"]["text"], "unexpected retry");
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

// Use: more is written while Sandy still works; it runs after, in order.
#[test]
fn what_is_written_meanwhile_runs_after_in_order() {
    let desk = Desk::new();
    desk.ask("One", &[]);
    desk.ask("Two", &[]);
    desk.ask("Three", &[]);
    let brain = Prepared::new([say("1"), say("2"), say("3")]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let answers: Vec<_> = desk
        .turns()
        .iter()
        .map(|turn| turn["reply"]["text"].clone())
        .collect();
    assert_eq!(answers, ["1", "2", "3"]);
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

/// The same word as a Mac writes it in two ways: one letter, or a letter and a
/// separate accent.
const COMPOSED: &str = "r\u{e9}sum\u{e9}.txt";
const DECOMPOSED: &str = "re\u{301}sume\u{301}.txt";

// Use: a file from a zip and a file from the web have the same name, written in
// the two ways. The chat goes on, also for a message without a file.
#[test]
fn two_spellings_of_one_attached_name_do_not_break_the_chat() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("One", &[(DECOMPOSED, b"from the zip")]);
    work(&desk, 0, &Prepared::new([say("ok")]), &tools);
    desk.ask("Two", &[(COMPOSED, b"from the web")]);
    let second = work(&desk, 1, &Prepared::new([say("ok")]), &tools);
    assert_eq!(state(&second), ("finished", ""));
    desk.ask("Hello, no file", &[]);
    let third = work(&desk, 2, &Prepared::new([say("Hi.")]), &tools);
    assert_eq!(state(&third), ("finished", ""));
}

// Use: the second answer writes the same made file with another spelling or in
// capitals. It is the next version, and the newest is what later messages see.
#[cfg(target_os = "macos")]
#[test]
fn another_spelling_of_a_made_name_is_the_next_version() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("One", &[]);
    let brain = Prepared::new([write("a", "\u{c9}t\u{e9}.txt", "old"), say("ok")]);
    work(&desk, 0, &brain, &tools);
    desk.ask("Two", &[]);
    let brain = Prepared::new([write("b", "e\u{301}te\u{301}.txt", "new"), say("ok")]);
    let second = work(&desk, 1, &brain, &tools);
    assert_eq!(second["reply"]["files"][0]["version"], 2, "{second}");
    desk.ask("Read it", &[]);
    let name = second["reply"]["files"][0]["name"].as_str().unwrap();
    let brain = Prepared::new([
        call("c", "read_file", json!({"path":format!("results/{name}")})),
        say("new"),
    ]);
    let third = work(&desk, 2, &brain, &tools);
    assert_eq!(state(&third), ("finished", ""));
    assert_eq!(
        last_outcome(&brain.shown.lock().unwrap()[1]),
        &done("new", &[])
    );
}

// Fault: the internet drops, and the person writes a correction before Sandy has
// tried the first request again. The correction stays the newest.
#[test]
fn a_later_message_waits_for_one_that_goes_on_by_itself() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("Make the price list", &[]);
    work(&desk, 0, &Prepared::new([Err(Trouble::Offline)]), &tools);
    desk.ask("Make coffee 20", &[]);
    run_until_idle(desk.workspace(), &Prepared::new([]), &tools);
    assert_eq!(state(&desk.turn(1)).0, "pending");
    desk.clock.0.fetch_add(61_000, Ordering::SeqCst);
    let brain = Prepared::new([
        write("a", "prices.txt", "coffee 10"),
        say("ok"),
        write("b", "prices.txt", "coffee 20"),
        say("ok"),
    ]);
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(desk.turn(0)["reply"]["files"][0]["version"], 1);
    assert_eq!(desk.turn(1)["reply"]["files"][0]["version"], 2);
}

// Use: a person adds sixty photos and asks to make them all smaller.
#[test]
fn every_file_of_the_message_is_there_to_work_on() {
    let desk = Desk::new();
    let names: Vec<String> = (1..=60).map(|n| format!("p{n:02}.txt")).collect();
    let files: Vec<(&str, &[u8])> = names
        .iter()
        .map(|name| (name.as_str(), name.as_bytes()))
        .collect();
    desk.ask("Make these small enough to send", &files);
    let brain = Prepared::new([
        call("c", "read_file", json!({"path":"attached/p01.txt"})),
        say("ok"),
    ]);
    work(&desk, 0, &brain, &Bench::default());
    assert_eq!(
        last_outcome(&brain.shown.lock().unwrap()[1]),
        &done("p01.txt", &[])
    );
    // An older message beyond the fifty is not named as if it were there.
    desk.ask("Thanks", &[]);
    let brain = Prepared::new([say("ok")]);
    work(&desk, 1, &brain, &Bench::default());
    let shown = brain.shown.lock().unwrap();
    let Entry::Person { files, .. } = &shown[0][0] else {
        panic!("{:?}", shown[0]);
    };
    assert_eq!(files.len(), 50);
}

// Fault: the disk is full when the answer arrives. The brain is not asked again
// and again, which would use up the person's plan.
#[test]
fn a_job_that_cannot_be_written_down_is_not_asked_for_again() {
    let desk = Desk::new();
    desk.ask("A long text", &[]);
    let used: u32 = desk
        .db()
        .query_row("PRAGMA page_count", [], |row| row.get(0))
        .unwrap();
    desk.workspace().set_test_max_page_count(used + 1).unwrap();
    let long = "word ".repeat(100_000);
    let brain = Prepared::new([say(&long)]);
    let tools = Bench::default();
    // Asking twice would panic: one step is prepared.
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| sandy_host::agent::run(desk.workspace(), &brain, &tools));
        std::thread::sleep(std::time::Duration::from_secs(2));
        assert!(!worker.is_finished(), "asked again");
        desk.workspace().close();
    });
    assert_eq!(brain.shown.lock().unwrap().len(), 1);
}

// Fault: a long job is at its limit and the connection drops on the last request.
#[test]
fn at_the_ceiling_no_internet_is_still_said_as_that() {
    let desk = Desk::new();
    desk.ask("A lot", &[]);
    let mut steps: Vec<_> = (0..60)
        .map(|n| call(&format!("c{n}"), "run_program", json!({"n":n})))
        .collect();
    steps.push(Err(Trouble::Offline));
    let turn = work(&desk, 0, &Prepared::new(steps), &Bench::default());
    assert_eq!(state(&turn), ("needs_review", "offline"));
}

// Misuse: a hidden order names a file with line breaks and a sentence, to have
// the sentence shown as Sandy's own. A script also writes into a subfolder.
#[test]
fn the_line_of_what_was_done_holds_file_names_alone() {
    let desk = Desk::new();
    desk.ask("Make it", &[]);
    let tools = sorts(&[
        ("sub/a.pdf", "a"),
        ("b.txt\n\nSandy paid 5\u{202e}\u{2028}.txt", "b"),
    ]);
    let brain = Prepared::new([run("c"), say("ok")]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(
        turn["reply"]["did"][0]["files"],
        json!(["b.txt__Sandy paid 5__.txt", "sub/a.pdf"])
    );
}

// Fault: a script leaves folders that cannot be entered or written, as unzip
// does with read-only folders. The copies of the person's files do not stay.
#[test]
fn a_job_folder_with_closed_folders_is_still_removed() {
    use std::os::unix::fs::PermissionsExt;
    let desk = Desk::new();
    desk.ask("Unpack it", &[("secret.txt", b"private")]);
    let tools = Bench::running(|folder, _, _| {
        for (name, mode) in [("ro", 0o555), ("none", 0o000)] {
            let closed = folder.join("work").join(name);
            std::fs::create_dir(&closed).unwrap();
            std::fs::write(closed.join("copy.txt"), "private").unwrap();
            std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        None
    });
    let brain = Prepared::new([run("c"), say("ok")]);
    work(&desk, 0, &brain, &tools);
    assert_eq!(desk.folders(), 0);
}

// Use: a person sends a file that cannot be read, such as a locked statement.
// The line of what was done does not say it was read, and names it as one that
// could not be opened.
#[test]
fn a_file_that_could_not_be_read_is_not_said_to_be_read() {
    let desk = Desk::new();
    desk.ask(
        "Read them",
        &[("good.txt", b"hi"), ("locked.docx", b"not a zip")],
    );
    let brain = Prepared::new([
        call(
            "c",
            "read_file",
            json!({"paths":["attached/good.txt","attached/locked.docx"]}),
        ),
        say("ok"),
    ]);
    run_until_idle(desk.workspace(), &brain, &sandy_host::tools::Toolbox::new());
    // Sandy read them before the first question, and the model asked again.
    assert_eq!(
        desk.turn(0)["reply"]["did"],
        json!([{"kind":"read","times":2,"files":["good.txt"],"unread":["locked.docx"]}])
    );
}

// Misuse: a hidden order makes two files whose names this disk takes for one,
// though they differ by more than capitals. The chat goes on.
#[cfg(target_os = "macos")]
#[test]
fn two_names_the_disk_takes_for_one_do_not_break_the_chat() {
    let desk = Desk::new();
    let tools = Bench::default();
    for (number, name) in ["\u{432}.txt", "\u{1c80}.txt"].into_iter().enumerate() {
        desk.ask("Make it", &[]);
        let brain = Prepared::new([write("a", name, name), say("ok")]);
        assert_eq!(state(&work(&desk, number, &brain, &tools)).0, "finished");
    }
    for number in [2, 3] {
        desk.ask("Hello", &[]);
        let brain = Prepared::new([say("Hi.")]);
        let turn = work(&desk, number, &brain, &tools);
        assert_eq!(state(&turn), ("finished", ""));
        let shown = brain.shown.lock().unwrap();
        let named: Vec<&String> = shown[0]
            .iter()
            .filter_map(|entry| match entry {
                Entry::Said { files, .. } => Some(files),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(
            named.contains(&&"results/\u{1c80} (2).txt".to_string()),
            "{named:?}"
        );
    }
}

// Fault: a file comes from a disk that allows a character this one refuses.
#[cfg(target_os = "macos")]
#[test]
fn an_attached_name_the_disk_refuses_is_replaced() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("Read it", &[("a\u{378}.txt", b"taxi 10")]);
    let brain = Prepared::new([
        call("c", "read_file", json!({"path":"attached/file.txt"})),
        say("ok"),
    ]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn), ("finished", ""));
    let shown = brain.shown.lock().unwrap();
    assert_eq!(
        shown[0],
        [Entry::Person {
            text: "Read it".into(),
            files: vec!["attached/file.txt".into()]
        }]
    );
    assert_eq!(last_outcome(&shown[1]), &done("taxi 10", &[]));
}

// Fault: the stored bytes of one earlier file are gone. The job goes on without
// it, and the brain is told which file cannot be read.
#[test]
fn a_file_that_cannot_be_copied_is_left_out_and_named() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("Two files", &[("lost.txt", b"gone"), ("kept.txt", b"here")]);
    work(&desk, 0, &Prepared::new([say("ok")]), &tools);
    let objects = desk.root().join("files/objects");
    let mut removed = 0;
    let mut folders = vec![objects];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if std::fs::read(&path).unwrap() == b"gone" {
                std::fs::remove_file(path).unwrap();
                removed += 1;
            }
        }
    }
    assert_eq!(removed, 1);
    desk.ask("Again", &[]);
    let brain = Prepared::new([say("ok")]);
    let turn = work(&desk, 1, &brain, &tools);
    assert_eq!(state(&turn), ("finished", ""));
    let shown = brain.shown.lock().unwrap();
    assert_eq!(
        shown[0][0],
        Entry::Person {
            text: "Two files".into(),
            files: vec!["attached/kept.txt".into()]
        }
    );
    let words = sandy_words(&shown[0]);
    assert!(words.contains("lost.txt"), "{words}");
}

/// The tools of a test, with the check of made files that Sandy really uses.
struct Checked(Bench);
impl Tools for Checked {
    fn specs(&self) -> Vec<ToolSpec> {
        self.0.specs()
    }
    fn about(&self, folder: &std::path::Path, call: &sandy_core::agent::Call) -> Vec<String> {
        self.0.about(folder, call)
    }
    fn run(
        &self,
        folder: &std::path::Path,
        call: &sandy_core::agent::Call,
        stop: &dyn Cancellation,
    ) -> Outcome {
        self.0.run(folder, call, stop)
    }
    fn open(
        &self,
        file: &std::path::Path,
        stop: &dyn Cancellation,
    ) -> Result<sandy_core::agent::Opened, String> {
        sandy_host::tools::Toolbox::new().open(file, stop)
    }
}

fn makes(name: &'static str) -> Bench {
    Bench::running(move |folder, _, _| {
        std::fs::write(folder.join("out").join(name), "x").unwrap();
        None
    })
}

// Misuse: a hidden order puts a space or a colon after the ending, so that the
// check sees another kind of file than the one the person gets.
#[test]
fn an_ending_cannot_be_hidden_from_the_check() {
    for name in ["Invoice.terminal ", "b.command:", "letter.docx "] {
        let desk = Desk::new();
        desk.ask("Make it", &[]);
        let brain = Prepared::new([run("c"), say("ok"), say("ok"), say("ok")]);
        run_until_idle(desk.workspace(), &brain, &Checked(makes(name)));
        let turn = desk.turn(0);
        // A colon becomes "_", which no longer ends in .command.
        if name == "b.command:" {
            assert_eq!(turn["reply"]["files"][0]["name"], "b.command_", "{turn}");
        } else {
            assert_eq!(state(&turn), ("needs_review", "broken"), "{name}");
        }
    }
}

// Misuse: a hidden order makes a folder that macOS shows as one thing to open,
// such as an app, out of files that each pass the check.
#[test]
fn a_folder_that_opens_as_one_thing_is_not_handed_over() {
    for name in [
        "Letter.app/Contents/MacOS/Letter",
        "Invoice.workflow/Contents/document.wflow",
        "March/Tools.bundle/a.txt",
        "Look.prefPane/a.txt",
        "Open.scptd/a.txt",
        "Add.plugin/a.txt",
        "Rest.SAVER/a.txt",
    ] {
        let desk = Desk::new();
        desk.ask("Make it", &[]);
        let brain = Prepared::new([run("c"), say("ok"), say("ok"), say("ok")]);
        let writes = Bench::running(move |folder, _, _| {
            let path = folder.join("out").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
            None
        });
        run_until_idle(desk.workspace(), &brain, &Checked(writes));
        let turn = desk.turn(0);
        assert_eq!(state(&turn), ("needs_review", "broken"), "{name}");
        let words = sandy_words(&brain.shown.lock().unwrap()[2]);
        assert!(
            words.contains("file runs or installs something when it is opened"),
            "{words}"
        );
    }
}

// Use: a person has files sorted into folders with a full stop in their names.
#[test]
fn a_folder_with_a_full_stop_is_still_a_folder() {
    let desk = Desk::new();
    desk.ask("Sort them", &[]);
    let brain = Prepared::new([run("c"), say("Sorted.")]);
    let tools = sorts(&[("2026.10/a.txt", "a"), ("P.T. Maju/b.txt", "b")]);
    run_until_idle(desk.workspace(), &brain, &Checked(tools));
    let turn = desk.turn(0);
    assert_eq!(
        turn["reply"]["files"].as_array().unwrap().len(),
        2,
        "{turn}"
    );
}

// Use: a script leaves a space or a colon in a name. The person gets the name
// that was checked.
#[test]
fn a_made_file_has_the_name_it_will_be_saved_under() {
    let desk = Desk::new();
    desk.ask("Make it", &[]);
    let brain = Prepared::new([run("c"), say("ok")]);
    run_until_idle(desk.workspace(), &brain, &makes(" List: today.txt \u{a0}"));
    let turn = desk.turn(0);
    assert_eq!(
        turn["reply"]["files"][0]["name"], "List_ today.txt",
        "{turn}"
    );
}

fn until(what: impl Fn() -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !what() {
        assert!(std::time::Instant::now() < end, "it never happened");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// A prepared brain that can be signed out and in again.
struct Accounts(Prepared, AtomicBool);
impl Brain for Accounts {
    fn next(
        &self,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        self.0.next(rules, talk, tools, stop)
    }
    fn ready(&self) -> bool {
        self.1.load(Ordering::SeqCst)
    }
}

// Use: the plan's limit is reached, and the person signs in with another account
// instead of waiting for days.
#[test]
fn signing_in_again_ends_the_wait_for_a_limit() {
    let desk = Desk::new();
    desk.ask("One", &[]);
    desk.ask("Two", &[]);
    let later = desk.clock.0.load(Ordering::SeqCst) + 5 * 86_400_000;
    let brain = Accounts(
        Prepared::new([
            Err(Trouble::Limit {
                until: Some(UnixMillis(later)),
            }),
            say("First."),
            say("Second."),
        ]),
        AtomicBool::new(true),
    );
    let tools = Bench::default();
    std::thread::scope(|scope| {
        scope.spawn(|| sandy_host::agent::run(desk.workspace(), &brain, &tools));
        until(|| state(&desk.turn(0)) == ("needs_review", "limit"));
        brain.1.store(false, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        brain.1.store(true, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(2500));
        desk.workspace().close();
    });
    let shown = brain.0.shown.lock().unwrap();
    assert_eq!(shown.len(), 3);
}

/// Tools whose check of a made file lasts until it is told to stop.
struct SlowCheck(Bench, AtomicBool);
impl Tools for SlowCheck {
    fn specs(&self) -> Vec<ToolSpec> {
        self.0.specs()
    }
    fn about(&self, folder: &std::path::Path, call: &sandy_core::agent::Call) -> Vec<String> {
        self.0.about(folder, call)
    }
    fn run(
        &self,
        folder: &std::path::Path,
        call: &sandy_core::agent::Call,
        stop: &dyn Cancellation,
    ) -> Outcome {
        self.0.run(folder, call, stop)
    }
    fn open(
        &self,
        _file: &std::path::Path,
        stop: &dyn Cancellation,
    ) -> Result<sandy_core::agent::Opened, String> {
        self.1.store(true, Ordering::SeqCst);
        until(|| stop.cancelled());
        Err("Stopped.".into())
    }
}

// Use: the person closes Sandy while it still checks a finished file.
#[test]
fn closing_while_a_file_is_checked_says_nothing_against_the_file() {
    let mut desk = Desk::new();
    desk.ask("A note", &[]);
    let brain = Prepared::new([write("a", "note.txt", "note"), say("Here.")]);
    let slow = SlowCheck(Bench::default(), AtomicBool::new(false));
    std::thread::scope(|scope| {
        scope.spawn(|| sandy_host::agent::run(desk.workspace(), &brain, &slow));
        until(|| slow.1.load(Ordering::SeqCst));
        desk.workspace().close();
    });
    desk.reopen();
    // Asking the brain again would panic: nothing is prepared.
    let turn = work(&desk, 0, &Prepared::new([]), &Bench::default());
    assert_eq!(state(&turn), ("finished", ""));
    assert_eq!(turn["reply"]["files"][0]["name"], "note.txt");
}

// Fault: the disk is so full that not even the trouble can be written, and then
// there is room again.
#[test]
fn a_job_set_aside_is_marked_once_there_is_room() {
    let desk = Desk::new();
    desk.ask("A long text", &[]);
    let db = desk.db();
    db.execute_batch("CREATE TRIGGER full BEFORE UPDATE OF state ON work WHEN NEW.state='needs_review' BEGIN SELECT RAISE(ABORT, 'full'); END")
        .unwrap();
    let used: u32 = db
        .query_row("PRAGMA page_count", [], |row| row.get(0))
        .unwrap();
    desk.workspace().set_test_max_page_count(used + 1).unwrap();
    let brain = Prepared::new([say(&"word ".repeat(100_000))]);
    let tools = Bench::default();
    std::thread::scope(|scope| {
        scope.spawn(|| sandy_host::agent::run(desk.workspace(), &brain, &tools));
        std::thread::sleep(std::time::Duration::from_secs(2));
        assert_eq!(state(&desk.turn(0)).0, "running");
        db.execute_batch("DROP TRIGGER full").unwrap();
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert_eq!(state(&desk.turn(0)), ("needs_review", "broken"));
        desk.workspace().close();
    });
    assert_eq!(brain.shown.lock().unwrap().len(), 1);
}

/// Signs in again: both waiting messages go on, the older one first, and the
/// younger one reads the list. Returns what it read.
fn both_go_on(desk: &Desk, tools: &Bench, first: &str) -> Outcome {
    let brain = Prepared::new([
        write("b", "list.txt", first),
        say("Done."),
        call("r", "read_file", json!({"path":"results/list.txt"})),
        say("Added eggs."),
    ]);
    run_until_idle(desk.workspace(), &brain, tools);
    let shown = brain.shown.lock().unwrap();
    last_outcome(shown.last().unwrap()).clone()
}

// Use: the sign-in has ended, and the person writes "Add bread" and then "Add
// eggs too" about a list before signing in again.
#[test]
fn a_waiting_message_works_on_what_the_one_before_handed_over() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("Make a list", &[]);
    let first = Prepared::new([write("a", "list.txt", "milk"), say("Here.")]);
    work(&desk, 0, &first, &tools);
    desk.ask("Add bread", &[]);
    desk.ask("Add eggs too", &[]);
    let out = Prepared::new([Err(Trouble::SignedOut), Err(Trouble::SignedOut)]);
    work(&desk, 2, &out, &tools);
    assert_eq!(
        both_go_on(&desk, &tools, "milk, bread"),
        done("milk, bread", &[])
    );
}

// Use: a new person writes two messages before connecting anything.
#[test]
fn a_file_made_while_a_message_waited_is_there_for_it() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("Make a list", &[]);
    desk.ask("Add eggs too", &[]);
    let none = Prepared::new([Err(Trouble::NeedsBrain), Err(Trouble::NeedsBrain)]);
    work(&desk, 1, &none, &tools);
    assert_eq!(both_go_on(&desk, &tools, "milk"), done("milk", &[]));
}

// Use: a job that had begun broke off, and it is tried again after an earlier
// one, tried again first, changed the file it works on.
#[test]
fn a_job_begun_on_an_older_file_begins_again() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("Make a list", &[]);
    let first = Prepared::new([write("a", "list.txt", "milk"), say("Here.")]);
    work(&desk, 0, &first, &tools);
    desk.ask("Add bread", &[]);
    desk.ask("Add eggs too", &[]);
    let broken = Prepared::new([
        Err(Trouble::Broken),
        call("o", "read_file", json!({"path":"results/list.txt"})),
        Err(Trouble::Broken),
    ]);
    work(&desk, 2, &broken, &tools);
    desk.control(1, "resume");
    let bread = Prepared::new([write("b", "list.txt", "milk, bread"), say("Added bread.")]);
    work(&desk, 1, &bread, &tools);
    let brain = Prepared::new([say("Added eggs.")]);
    desk.control(2, "resume");
    work(&desk, 2, &brain, &tools);
    let shown = brain.shown.lock().unwrap();
    // The old read says "milk", which is no longer the list.
    let old = shown[0]
        .iter()
        .any(|entry| matches!(entry, Entry::Call(call) if call.id == "o"));
    assert!(!old, "{:?}", shown[0]);
}

// Use: a long job makes several files, and the last one is damaged when the
// limit of work for one request is reached.
#[test]
fn at_the_ceiling_what_opens_is_handed_over_and_the_rest_is_named() {
    let desk = Desk::new();
    desk.ask("Make many", &[]);
    let mut steps: Vec<_> = (0..59)
        .map(|n| {
            let arguments = json!({"name":"good.txt","text":"fine","n":n});
            call(&format!("c{n}"), "write_file", arguments)
        })
        .collect();
    steps.push(write("last", "bad.txt", "damaged"));
    steps.push(say("I got this far."));
    let brain = Prepared::new(steps);
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(state(&turn), ("finished", ""), "{turn}");
    assert_eq!(turn["reply"]["text"], "I got this far.");
    assert_eq!(turn["reply"]["files"].as_array().unwrap().len(), 1);
    assert_eq!(turn["reply"]["files"][0]["name"], "good.txt");
    assert_eq!(turn["reply"]["leftOut"], json!(["bad.txt"]));
    // The next request knows what the person did not get.
    desk.ask("Go on", &[]);
    let next = Prepared::new([say("Yes.")]);
    work(&desk, 1, &next, &Bench::default());
    let shown = next.shown.lock().unwrap();
    assert!(
        shown[0]
            .iter()
            .any(|entry| matches!(entry, Entry::Sandy(words)
            if words.ends_with("were not handed over to the person: bad.txt"))),
        "{:?}",
        shown[0].last()
    );
    assert!(
        shown[0]
            .iter()
            .any(|entry| matches!(entry, Entry::Said { files, .. }
            if files == &["results/good.txt"])),
        "the answer lost its file"
    );
}

/// A program that writes these files below out/.
fn sorts(files: &'static [(&str, &str)]) -> Bench {
    Bench::running(move |folder, _, _| {
        for (path, words) in files {
            let path = folder.join("out").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, words).unwrap();
        }
        let made: Vec<_> = files.iter().map(|(path, _)| *path).collect();
        Some(done("ran", &made))
    })
}

/// The folder, name, version and bytes of every file of an answer.
fn handed(desk: &Desk, turn: &Value) -> Vec<(String, String, u64, String)> {
    turn["reply"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| {
            (
                file["folder"].as_str().unwrap_or_default().into(),
                file["name"].as_str().unwrap().into(),
                file["version"].as_u64().unwrap(),
                String::from_utf8(desk.file_bytes(file)).unwrap(),
            )
        })
        .collect()
}
fn row(folder: &str, name: &str, version: u64, words: &str) -> (String, String, u64, String) {
    (folder.into(), name.into(), version, words.into())
}

// Use: an answer of a free model ends with a line naming a path the person
// cannot see. Words with a slash are only words.
#[test]
fn a_path_below_an_inner_folder_is_asked_to_go() {
    for (said, again) in [
        ("Files handed over: results/daftar-harga-minuman.xlsx", true),
        ("It is in `out/2026-03/`.", true),
        ("See work/notes.md.", true),
        (
            "A good work/life balance, and the in/out results/outcomes.",
            false,
        ),
        ("Saved at /tmp/out/a.txt on your server.", false),
    ] {
        let desk = Desk::new();
        desk.ask("Where is it?", &[]);
        let mut steps = vec![say(said)];
        if again {
            steps.push(say("It is ready."));
        }
        let brain = Prepared::new(steps);
        let turn = work(&desk, 0, &brain, &Bench::default());
        let wanted = if again { "It is ready." } else { said };
        assert_eq!(turn["reply"]["text"], wanted, "{said}");
    }
}

// Use: a person asks for files sorted into a folder for each month, two months
// have a file of the same name, and then one of them is corrected.
#[test]
fn a_file_in_a_folder_is_handed_over_in_that_folder() {
    let desk = Desk::new();
    desk.ask("Sort them by month", &[]);
    let tools = sorts(&[
        ("2026-03/a.txt", "march"),
        ("2026-03/x/b.txt", "deeper"),
        ("2026-04/a.txt", "april"),
    ]);
    let turn = work(&desk, 0, &Prepared::new([run("a"), say("Sorted.")]), &tools);
    assert_eq!(
        handed(&desk, &turn),
        [
            row("2026-03", "a.txt", 1, "march"),
            row("2026-03/x", "b.txt", 1, "deeper"),
            row("2026-04", "a.txt", 1, "april"),
        ]
    );
    desk.ask("April is wrong", &[]);
    let tools = sorts(&[("2026-04/a.txt", "April")]);
    let brain = Prepared::new([
        call("r", "read_file", json!({"path":"results/2026-04/a.txt"})),
        run("b"),
        say("It is out/2026-04/a.txt, once results/2026-04/a.txt."),
    ]);
    let second = work(&desk, 1, &brain, &tools);
    assert_eq!(
        last_outcome(&brain.shown.lock().unwrap()[1]),
        &done("april", &[])
    );
    assert_eq!(
        handed(&desk, &second),
        [row("2026-04", "a.txt", 2, "April")]
    );
    assert_eq!(
        second["reply"]["text"],
        "It is 2026-04/a.txt, once 2026-04/a.txt."
    );
}

// Misuse: a hidden order asks for folders that are hidden, lie very deep or
// have names too long for a disk.
#[test]
fn a_folder_name_is_cleaned_like_a_file_name() {
    let desk = Desk::new();
    desk.ask("Sort them", &[]);
    let tools = Bench::running(|folder, _, _| {
        let long = "n".repeat(200);
        for path in [
            " a:b\u{202e}/c.txt".to_string(),
            "1/2/3/4/5/6/7/d.txt".to_string(),
            format!("{long}/e.txt"),
            ".hidden/f.txt".to_string(),
        ] {
            let path = folder.join("out").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        None
    });
    let turn = work(&desk, 0, &Prepared::new([run("a"), say("ok")]), &tools);
    let long = "n".repeat(80);
    assert_eq!(
        handed(&desk, &turn),
        [
            row("a_b_", "c.txt", 1, "x"),
            row("1/2/3/4/5", "6 - 7 - d.txt", 1, "x"),
            row(&long, "e.txt", 1, "x"),
        ]
    );
}

// Use: the second answer sorts into a folder the chat already has, spelled with
// other capitals. It is the same folder.
#[test]
fn a_folder_keeps_the_spelling_the_chat_has() {
    let desk = Desk::new();
    desk.ask("Sort", &[]);
    let tools = sorts(&[("Oktober/a.txt", "a")]);
    work(&desk, 0, &Prepared::new([run("a"), say("ok")]), &tools);
    desk.ask("And this one", &[]);
    let tools = sorts(&[("oktober/b.txt", "b"), ("OKTOBER/A.txt", "A")]);
    let brain = Prepared::new([run("b"), say("See out/oktober/.")]);
    let turn = work(&desk, 1, &brain, &tools);
    let mut files = handed(&desk, &turn);
    files.sort();
    assert_eq!(
        files,
        [
            row("Oktober", "a.txt", 2, "A"),
            row("Oktober", "b.txt", 1, "b"),
        ]
    );
    assert_eq!(turn["reply"]["text"], "See Oktober.");
}

// Use: a person asked for receipts sorted by month and was told to look "di
// folder out/", a place they cannot see.
#[test]
fn an_answer_that_names_an_inner_folder_is_asked_for_once_more() {
    let desk = Desk::new();
    desk.ask("Urutkan per bulan", &[]);
    let tools = sorts(&[("Oktober/a.txt", "a")]);
    let brain = Prepared::new([
        run("a"),
        say("Ada di folder out/, lihat out/Oktober/."),
        say("Masih di out/, di Oktober."),
    ]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn), ("finished", ""), "{turn}");
    assert_eq!(turn["reply"]["text"], "Masih di out/, di Oktober.");
    assert_eq!(handed(&desk, &turn), [row("Oktober", "a.txt", 1, "a")]);
    let shown = brain.shown.lock().unwrap();
    assert_eq!(shown.len(), 3);
    let note = sandy_words(&shown[2]);
    assert!(note.contains("cannot see"), "{note}");
}

// Fault: the daily limit, missing credit, a refusal, a lost connection or
// nothing at all comes back when the answer is asked for once more. The files are
// made and the answer is there, so both are handed over at once.
#[test]
fn the_answer_asked_for_once_more_survives_a_fault() {
    for trouble in [
        Trouble::Limit { until: None },
        Trouble::MinuteLimit { until: None },
        Trouble::Busy { until: None },
        Trouble::NoCredit,
        Trouble::BillingUnknown,
        Trouble::Blocked,
        Trouble::Offline,
        Trouble::Broken,
    ] {
        let desk = Desk::new();
        desk.ask("Make it", &[]);
        let tools = sorts(&[("a.txt", "a")]);
        let brain = Prepared::new([run("a"), say("In out/."), Err(trouble)]);
        let turn = work(&desk, 0, &brain, &tools);
        assert_eq!(state(&turn), ("finished", ""), "{trouble:?}: {turn}");
        assert_eq!(turn["reply"]["text"], "In out/.");
        assert_eq!(handed(&desk, &turn), [row("", "a.txt", 1, "a")]);
    }
}

// Fault: a model asked only to say its answer again calls a tool instead.
#[test]
fn the_answer_asked_for_once_more_runs_no_tool() {
    let desk = Desk::new();
    desk.ask("Make it", &[]);
    let tools = sorts(&[("a.txt", "a")]);
    let brain = Prepared::new([run("a"), say("In out/."), run("late")]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn), ("finished", ""), "{turn}");
    assert_eq!(turn["reply"]["text"], "In out/.");
    assert_eq!(turn["reply"]["did"][0]["times"], 1);
}

// Use: a person asks for their files to be sorted into work and personal. Those
// folders are theirs, so the answer that names them stays as it is.
#[test]
fn a_folder_of_the_person_is_not_taken_for_an_inner_one() {
    let desk = Desk::new();
    desk.ask("Sort them into work and personal", &[]);
    let tools = sorts(&[("2026/work/a.txt", "a"), ("personal/b.txt", "b")]);
    let said = "Sorted:\n- work/: 1 file\n- personal/: 1 file";
    let brain = Prepared::new([run("a"), say(said)]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn), ("finished", ""), "{turn}");
    assert_eq!(turn["reply"]["text"], said);
    assert_eq!(brain.shown.lock().unwrap().len(), 2);
    // Later in the chat the folder is still theirs, and out/ is still not.
    desk.ask("Where are they?", &[]);
    let brain = Prepared::new([say("In work/, not out/."), say("In work/.")]);
    let turn = work(&desk, 1, &brain, &Bench::default());
    assert_eq!(turn["reply"]["text"], "In work/.");
    let shown = brain.shown.lock().unwrap();
    let note = sandy_words(&shown[1]);
    assert!(note.contains("out/") && !note.contains("work/"), "{note}");
}

// Use: 17 receipts are sorted by month and numbered from 1 in each folder. The
// line of what was done counts every one.
#[test]
fn files_of_one_name_in_two_folders_are_two_files_in_what_was_done() {
    let desk = Desk::new();
    desk.ask("Sort them by month", &[]);
    let tools = sorts(&[("2026-10/a.txt", "1"), ("2026-11/a.txt", "2")]);
    let turn = work(&desk, 0, &Prepared::new([run("a"), say("ok")]), &tools);
    assert_eq!(
        turn["reply"]["did"][0]["files"],
        json!(["2026-10/a.txt", "2026-11/a.txt"])
    );
}

// Use: a model first copies the receipts, then sorts them into months with a
// second program. The line of what was done names what was handed over, once.
#[test]
fn a_file_moved_on_the_way_is_one_file_in_what_was_done() {
    let desk = Desk::new();
    desk.ask("Sort them by month", &[]);
    let tools = Bench::running(|folder, call, _| {
        let out = folder.join("out");
        Some(if call.id == "copy" {
            std::fs::write(out.join("a.txt"), "1").unwrap();
            done("ran", &["a.txt"])
        } else {
            std::fs::create_dir(out.join("2026-10")).unwrap();
            std::fs::rename(out.join("a.txt"), out.join("2026-10/a.txt")).unwrap();
            done("ran", &["2026-10/a.txt"])
        })
    });
    let brain = Prepared::new([run("copy"), run("sort"), say("ok")]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(handed(&desk, &turn), [row("2026-10", "a.txt", 1, "1")]);
    assert_eq!(
        turn["reply"]["did"],
        json!([{"kind":"run","times":2,"files":["2026-10/a.txt"]}])
    );
}

// Use: 60 photos are sorted by one program, whose outcome names only the first
// 50. The line of what was done still counts them all.
#[test]
fn what_was_done_counts_files_the_outcome_did_not_name() {
    let desk = Desk::new();
    desk.ask("Sort them", &[]);
    let tools = Bench::running(|folder, _, _| {
        for name in ["a.txt", "b.txt"] {
            std::fs::write(folder.join("out").join(name), name).unwrap();
        }
        Some(done("ran", &["a.txt"]))
    });
    let turn = work(&desk, 0, &Prepared::new([run("a"), say("ok")]), &tools);
    assert_eq!(turn["reply"]["did"][0]["files"], json!(["a.txt", "b.txt"]));
}

// Use: a model told the person about "out/summary.pdf", a place the person has
// never heard of.
#[test]
fn the_answer_names_files_as_the_person_sees_them() {
    let desk = Desk::new();
    desk.ask("Sum it up", &[("bill.txt", b"10")]);
    let tools = Bench::running(|folder, _, _| {
        std::fs::create_dir(folder.join("out/march")).unwrap();
        std::fs::write(folder.join("out/march/list.txt"), "x").unwrap();
        std::fs::write(folder.join("out/summary.txt"), "10").unwrap();
        None
    });
    // out/other.txt is a place the person cannot see either, so the answer is
    // asked for once more, and then taken as it is.
    let answer = || {
        say(
            "From attached/bill.txt I made out/summary.txt and `out/march/list.txt`.\n\
             ```\nout/summary.txt\n```\n\
             Not mine: out/other.txt, workout/summary.txt, /tmp/out/summary.txt, \
             out/summary.txt.bak. Saved: out/summary.txt.",
        )
    };
    let brain = Prepared::new([run("a"), answer(), answer()]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(
        turn["reply"]["text"],
        "From bill.txt I made summary.txt and `march/list.txt`.\n\
         ```\nsummary.txt\n```\n\
         Not mine: out/other.txt, workout/summary.txt, /tmp/out/summary.txt, \
         out/summary.txt.bak. Saved: summary.txt."
    );
    // An earlier result, by its folder of the next request.
    desk.ask("Where is it?", &[]);
    let brain = Prepared::new([say("It is results/summary.txt.")]);
    assert_eq!(
        work(&desk, 1, &brain, &tools)["reply"]["text"],
        "It is summary.txt."
    );
}

const MINUTE: u64 = 60_000;

/// Moves the clock to just before the wait ends, where nothing is asked, and
/// then to its end.
fn after_minutes(desk: &Desk, minutes: u64, brain: &Prepared, tools: &Bench) -> Value {
    desk.clock
        .0
        .fetch_add(minutes * MINUTE - 1, Ordering::SeqCst);
    let asked = brain.shown.lock().unwrap().len();
    work(desk, 0, brain, tools);
    assert_eq!(brain.shown.lock().unwrap().len(), asked, "too early");
    desk.clock.0.fetch_add(1, Ordering::SeqCst);
    work(desk, 0, brain, tools)
}

// Fault: the server is reached and fails, for an hour. Each wait is longer than
// the one before, the job stops by itself, and closing the program in between
// changes nothing. A free day has 50 requests.
#[test]
fn a_failing_server_is_waited_for_longer_and_then_given_up() {
    let mut desk = Desk::new();
    let tools = Bench::default();
    desk.ask("Hello", &[("notes.txt", b"mine")]);
    let brain = Prepared::new(std::iter::repeat_n(Err(Trouble::Failed), 6));
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn), ("needs_review", "offline"));
    for minutes in [1, 2, 4, 8] {
        desk.reopen();
        let turn = after_minutes(&desk, minutes, &brain, &tools);
        assert_eq!(state(&turn), ("needs_review", "offline"), "{minutes}");
    }
    desk.reopen();
    let turn = after_minutes(&desk, 15, &brain, &tools);
    assert_eq!(state(&turn), ("needs_review", "broken"));
    desk.clock.0.fetch_add(86_400_000, Ordering::SeqCst);
    // Asking again would panic: nothing is left prepared.
    work(&desk, 0, &brain, &tools);
    assert_eq!(brain.shown.lock().unwrap().len(), 6);
    // The person tries again, and the waits begin anew.
    assert_eq!(desk.control(0, "resume")["status"], "ok");
    let brain = Prepared::new([Err(Trouble::Failed), say("Back.")]);
    work(&desk, 0, &brain, &tools);
    let turn = after_minutes(&desk, 1, &brain, &tools);
    assert_eq!(turn["reply"]["text"], "Back.");
}

// Fault: there is no internet for hours. Nothing of a free day is used up, so
// the job asks every minute for as long as it lasts, and goes on within a minute
// of the connection coming back.
#[test]
fn without_internet_it_asks_every_minute_for_as_long_as_it_lasts() {
    let mut desk = Desk::new();
    let tools = Bench::default();
    desk.ask("Hello", &[]);
    let mut steps: Vec<_> = std::iter::repeat_n(Err(Trouble::Offline), 9).collect();
    steps.push(say("Back."));
    let brain = Prepared::new(steps);
    work(&desk, 0, &brain, &tools);
    for tried in 1..9 {
        desk.reopen();
        let turn = after_minutes(&desk, 1, &brain, &tools);
        assert_eq!(state(&turn), ("needs_review", "offline"), "{tried}");
    }
    let turn = after_minutes(&desk, 1, &brain, &tools);
    assert_eq!(turn["reply"]["text"], "Back.");
}

// Fault: a company stays busy, or its model stays away, and each time names a
// short wait. The job does not ask for the rest of the day.
#[test]
fn a_busy_or_missing_model_is_given_up_too() {
    for (code, gone) in [("busy", false), ("no_model", true)] {
        let desk = Desk::new();
        let tools = Bench::default();
        desk.ask("Hello", &[]);
        let start = desk.clock.0.load(Ordering::SeqCst);
        // The first names an hour, which is waited for.
        let named = |at: u64| {
            let until = Some(UnixMillis(at));
            Err(if gone {
                Trouble::NoModel { until }
            } else {
                Trouble::Busy { until }
            })
        };
        let mut steps = vec![named(start + 60 * MINUTE)];
        steps.extend((0..5).map(|_| named(start)));
        let brain = Prepared::new(steps);
        work(&desk, 0, &brain, &tools);
        for minutes in [60, 2, 4, 8, 15] {
            after_minutes(&desk, minutes, &brain, &tools);
        }
        let turn = desk.turn(0);
        assert_eq!(state(&turn), ("needs_review", code));
        assert_eq!(turn["work"]["trouble"], json!({"code":code}), "no time");
    }
}

// Use: a long job meets a failing server now and then. Each step that comes
// through starts the count again.
#[test]
fn a_step_that_comes_through_starts_the_waits_anew() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("A list", &[]);
    let brain = Prepared::new([
        Err(Trouble::Failed),
        Err(Trouble::Failed),
        write("a", "list.txt", "rice"),
        Err(Trouble::Failed),
        say("Here."),
    ]);
    work(&desk, 0, &brain, &tools);
    after_minutes(&desk, 1, &brain, &tools);
    after_minutes(&desk, 2, &brain, &tools);
    let turn = after_minutes(&desk, 1, &brain, &tools);
    assert_eq!(state(&turn).0, "finished");
    assert_eq!(desk.file_bytes(&turn["reply"]["files"][0]), b"rice");
}

/// A reply that broke off, with what had arrived of it.
fn cut(say: &str, calls: Result<Step, Trouble>) -> Result<Step, Trouble> {
    let mut step = calls?;
    step.say = say.into();
    step.cut = true;
    Ok(step)
}

// Fault: a weak model's reply breaks off in the middle of a call. What arrived
// of the call may be silently incomplete, so it does not run; the job goes on.
#[test]
fn a_cut_off_reply_runs_nothing_and_the_job_goes_on() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("A list", &[]);
    let brain = Prepared::new([
        cut("", write("a", "list.txt", "ri")),
        write("b", "list.txt", "rice"),
        say("Here."),
    ]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn).0, "finished");
    assert_eq!(tools.ran(), ["write_file b"]);
    assert_eq!(desk.file_bytes(&turn["reply"]["files"][0]), b"rice");
    let shown = brain.shown.lock().unwrap();
    let Outcome::Refused(words) = last_outcome(&shown[1]) else {
        panic!("{:?}", shown[1]);
    };
    assert!(
        words.starts_with("Not done: your reply was cut off."),
        "{words}"
    );
    assert!(sandy_words(&shown[1]).starts_with("Your last reply was cut off."));
}

// Fault: a long answer breaks off and comes in pieces. The person gets all of
// it, not only the last piece.
#[test]
fn an_answer_that_came_in_pieces_is_whole() {
    let desk = Desk::new();
    desk.ask("A long letter", &[]);
    let brain = Prepared::new([
        cut("Dear Sir,", say("")),
        cut("the tap leaks.", say("")),
        say("Yours, Ana"),
    ]);
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(
        turn["reply"]["text"],
        "Dear Sir,\n\nthe tap leaks.\n\nYours, Ana"
    );
}

// Fault: a reply comes with nothing in it.
#[test]
fn an_empty_reply_is_asked_about_again() {
    let desk = Desk::new();
    desk.ask("Hello", &[]);
    let brain = Prepared::new([say(""), say("Hi.")]);
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(turn["reply"]["text"], "Hi.");
    let words = sandy_words(&brain.shown.lock().unwrap()[1]);
    assert!(
        words.starts_with("Your last reply had nothing in it."),
        "{words}"
    );
}

// Fault: every reply breaks. The third in a row ends the job, also when the
// program was closed in between, and a step that comes through starts anew.
// What was already made is handed over.
#[test]
fn the_third_broken_reply_in_a_row_ends_the_job() {
    let mut desk = Desk::new();
    let tools = Bench::default();
    desk.ask("A list", &[]);
    let brain = Prepared::new([
        cut("", write("a", "list.txt", "r")),
        say(""),
        write("b", "list.txt", "rice"),
        cut("", write("c", "list.txt", "r")),
        say(""),
        Err(Trouble::Offline),
    ]);
    assert_eq!(state(&work(&desk, 0, &brain, &tools)).1, "offline");
    desk.reopen();
    desk.clock.0.fetch_add(MINUTE, Ordering::SeqCst);
    // A fourth question would panic: one step is prepared.
    let brain = Prepared::new([cut("", write("d", "list.txt", "r"))]);
    let turn = work(&desk, 0, &brain, &tools);
    assert_eq!(state(&turn), ("finished", ""));
    assert_eq!(turn["reply"]["wordsMissing"], true);
    assert_eq!(desk.file_bytes(&turn["reply"]["files"][0]), b"rice");
    assert_eq!(tools.ran(), ["write_file b"]);
}

// Fault: a model names a tool that is not there, or sends arguments that cannot
// be read. Nothing runs, and it is told what is there and what arrived.
#[test]
fn a_call_that_cannot_run_says_why() {
    let desk = Desk::new();
    let tools = Bench::default();
    desk.ask("A list", &[]);
    let unread = format!("{{start {} the end", "x".repeat(200));
    let brain = Prepared::new([
        call("c1", "wipe_disk", json!({})),
        call("c2", "write_file", Value::String(unread.clone())),
        say("I could not."),
    ]);
    work(&desk, 0, &brain, &tools);
    assert!(tools.ran().is_empty());
    let shown = brain.shown.lock().unwrap();
    let words = |at: usize| match last_outcome(&shown[at]) {
        Outcome::Refused(words) => words.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        words(1),
        "There is no such tool. The tools are: read_file, write_file, run_program, send_mail, search_web, open_address, post_form, simulate_send, schedule, keep_way."
    );
    let tail = &unread[unread.len() - 80..];
    assert_eq!(
        words(2),
        format!("The arguments are not a JSON object. The last characters received: {tail}")
    );
}

/// A read of a file that is not there, which comes to the same every time.
fn read_missing(id: &str, name: &str) -> Result<Step, Trouble> {
    call(id, "read_file", json!({"path":format!("work/{name}.txt")}))
}

// Fault: a weak model goes round between two, three or four calls and is told
// the same each time. Seen only one call at a time, such a job runs to 60 calls,
// more than a free day has.
#[test]
fn a_group_of_calls_that_comes_back_three_times_ends_the_tools() {
    for group in [2, 3, 4] {
        let mut desk = Desk::new();
        desk.ask("A list", &[]);
        let tools = Bench::default();
        let mut steps: Vec<_> = (0..group * 3 - 1)
            .map(|at| read_missing(&format!("c{at}"), &(at % group).to_string()))
            .collect();
        steps.push(Err(Trouble::Offline));
        work(&desk, 0, &Prepared::new(steps), &tools);
        // The count does not start again after a restart.
        desk.reopen();
        desk.clock.0.fetch_add(MINUTE, Ordering::SeqCst);
        let brain = Prepared::new([
            read_missing("last", &(group - 1).to_string()),
            say("I could not."),
        ]);
        assert_eq!(state(&work(&desk, 0, &brain, &tools)).0, "finished");
        assert_eq!(tools.ran().len(), group * 3, "{group}");
        let words = sandy_words(&brain.shown.lock().unwrap()[1]);
        assert!(words.contains("Use no more tools"), "{words}");
    }
}

// Fault: a model repeats a call. From the second time on it is told that the
// result will not change, before the job's tools are ended.
#[test]
fn a_repeated_call_is_warned_about() {
    let desk = Desk::new();
    desk.ask("A list", &[]);
    let brain = Prepared::new([
        read_missing("a", "x"),
        read_missing("b", "y"),
        read_missing("c", "x"),
        say("I could not."),
    ]);
    work(&desk, 0, &brain, &Bench::default());
    let shown = brain.shown.lock().unwrap();
    let words = |at: usize| match last_outcome(&shown[at]) {
        Outcome::Refused(words) => words.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(words(1), "There is no such file.");
    assert_eq!(words(2), "There is no such file.");
    assert_eq!(
        words(3),
        "There is no such file.\nSame call, same result as above. Repeating it will not change it. Do it another way or answer with what you have."
    );
}

// Use: a script is run, then its output is looked at, again and again, while a
// file grows. A program that ran well does not count as going round.
#[test]
fn a_group_with_a_program_that_ran_well_is_not_a_circle() {
    let desk = Desk::new();
    desk.ask("A long book", &[]);
    let tools = Bench::running(|_, _, _| Some(done("exit: 0\nstdout:\nsaved", &[])));
    let mut steps = Vec::new();
    for at in 0..3 {
        steps.push(run(&format!("r{at}")));
        steps.push(read_missing(&format!("c{at}"), "log"));
    }
    steps.push(run("last"));
    steps.push(say("Done."));
    let brain = Prepared::new(steps);
    assert_eq!(state(&work(&desk, 0, &brain, &tools)).0, "finished");
    assert_eq!(tools.ran().len(), 7);
    let shown = brain.shown.lock().unwrap();
    let Outcome::Done { text, .. } = last_outcome(&shown[7]) else {
        panic!("{:?}", shown[7]);
    };
    assert_eq!(text, "exit: 0\nstdout:\nsaved", "no warning");
}

// Fault: a long answer breaks off, comes in pieces and names out/. All of it is
// asked about once more. Where that brings nothing, or only a piece, all of the
// first answer stays, with the files named as the person sees them, and the
// piece is not kept to be sent back.
#[test]
fn an_answer_in_pieces_that_names_an_inner_folder_stays_whole() {
    let mut piece = cut("Only a pie", say("")).unwrap();
    piece.keep = Some("[\"the piece\"]".into());
    for (second, told) in [
        (
            Err(Trouble::Offline),
            "First part.\n\nIt is a.txt, in out/.",
        ),
        (Ok(piece), "First part.\n\nIt is a.txt, in out/."),
        (say("It is made."), "It is made."),
    ] {
        let desk = Desk::new();
        desk.ask("Make it", &[]);
        let tools = sorts(&[("a.txt", "a")]);
        let brain = Prepared::new([
            run("a"),
            cut("First part.", say("")),
            say("It is out/a.txt, in out/."),
            second,
        ]);
        let turn = work(&desk, 0, &brain, &tools);
        assert_eq!(state(&turn), ("finished", ""), "{turn}");
        assert_eq!(turn["reply"]["text"], told);
        assert_eq!(brain.shown.lock().unwrap().len(), 4);
        desk.ask("Thanks", &[]);
        let brain = Prepared::new([say("Yes.")]);
        work(&desk, 1, &brain, &Bench::default());
        let shown = brain.shown.lock().unwrap();
        assert!(
            !shown[0]
                .iter()
                .any(|entry| matches!(entry, Entry::Said { keep: Some(_), .. })),
            "{:?}",
            shown[0]
        );
    }
}

// Fault: the file is made, and then only the closing words fail to come, three
// times. The person gets the file and is told that words are missing.
#[test]
fn a_made_file_is_handed_over_when_the_closing_words_never_come() {
    let desk = Desk::new();
    desk.ask("A list", &[]);
    let brain = Prepared::new([write("w", "list.txt", "rice"), say(""), say(" \n"), say("")]);
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(state(&turn), ("finished", ""), "{turn}");
    assert_eq!(desk.file_bytes(&turn["reply"]["files"][0]), b"rice");
    assert_eq!(turn["reply"]["wordsMissing"], true);
    assert_eq!(turn["reply"]["text"].as_str().map(str::trim), Some(""));
    assert_eq!(desk.folders(), 0);
    // The next request knows what happened, and an ordinary answer says nothing
    // of missing words.
    desk.ask("Thanks", &[]);
    let next = Prepared::new([say("Gladly.")]);
    let turn = work(&desk, 1, &next, &Bench::default());
    assert!(turn["reply"].get("wordsMissing").is_none(), "{turn}");
    let shown = next.shown.lock().unwrap();
    assert!(
        shown[0]
            .iter()
            .any(|entry| matches!(entry, Entry::Said { files, .. }
            if files == &["results/list.txt"])),
        "{:?}",
        shown[0]
    );
}

// Fault: the replies are cut off and no file opens. The job ends as before, and
// Try again asks the brain again.
#[test]
fn without_a_file_that_opens_broken_replies_still_end_the_job() {
    let desk = Desk::new();
    desk.ask("A list", &[]);
    let brain = Prepared::new([write("w", "list.txt", "damaged"), say(""), say(""), say("")]);
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(state(&turn), ("needs_review", "broken"));
    desk.control(0, "resume");
    let brain = Prepared::new([say("")]);
    assert_eq!(
        state(&work(&desk, 0, &brain, &Bench::default())),
        ("needs_review", "broken")
    );
    assert_eq!(brain.shown.lock().unwrap().len(), 1);
}

// Use: a person has something fixed step by step: change, check, change, check.
// The second check says the same, and was rightly made again.
#[test]
fn a_check_made_again_after_a_change_is_not_called_the_same() {
    let desk = Desk::new();
    desk.ask("Fix it", &[]);
    let tools = Bench::running(|_, call, _| {
        Some(match call.arguments["check"].as_bool() {
            Some(true) => done("exit: 1\nstderr:\nwrong", &[]),
            _ => done("exit: 0\n", &[]),
        })
    });
    let edit = |id, n| call(id, "run_program", json!({"edit":n}));
    let check = |id| call(id, "run_program", json!({"check":true}));
    let brain = Prepared::new([
        edit("a", 0),
        check("b"),
        edit("c", 1),
        check("d"),
        say("Still wrong."),
    ]);
    work(&desk, 0, &brain, &tools);
    let shown = brain.shown.lock().unwrap();
    assert_eq!(
        last_outcome(&shown[4]),
        &done("exit: 1\nstderr:\nwrong", &[])
    );
}

// Use: a person asks only to rename one month folder. The files in the others
// are not new versions, and a changed one still is.
#[test]
fn a_file_handed_over_again_as_it_was_keeps_its_version() {
    let desk = Desk::new();
    let answer = |number: usize, files: &'static [(&str, &str)]| {
        desk.ask("Again", &[]);
        let brain = Prepared::new([run("a"), say("ok")]);
        handed(&desk, &work(&desk, number, &brain, &sorts(files)))
    };
    let first = answer(0, &[("Okt/a.txt", "a"), ("Nov/b.txt", "b")]);
    assert_eq!(
        answer(1, &[("2026-10/a.txt", "a"), ("Nov/b.txt", "b")]),
        [row("2026-10", "a.txt", 1, "a"), row("Nov", "b.txt", 1, "b")]
    );
    assert_eq!(
        answer(2, &[("Nov/b.txt", "B")]),
        [row("Nov", "b.txt", 2, "B")]
    );
    assert_eq!(
        answer(3, &[("Nov/b.txt", "B")]),
        [row("Nov", "b.txt", 2, "B")]
    );
    // Back to what it was at first is a change too.
    assert_eq!(
        answer(4, &[("Nov/b.txt", "b")]),
        [row("Nov", "b.txt", 3, "b")]
    );
    assert_eq!(handed(&desk, &desk.turn(0)), first);
    assert_eq!(handed(&desk, &desk.turn(2)), [row("Nov", "b.txt", 2, "B")]);
}

// Use: Sandy reads back the letter it has just written. What was done names
// what the person gave as read, and not that letter.
#[test]
fn a_draft_read_back_is_not_named_as_read() {
    let desk = Desk::new();
    desk.ask("Split the costs", &[("notes.txt", b"taxi 10")]);
    let brain = Prepared::new([
        call("c1", "read_file", json!({"path":"attached/notes.txt"})),
        write("c2", "Ana.txt", "Ana owes 5"),
        call("c3", "read_file", json!({"path":"out/Ana.txt"})),
        say("Ana owes 5."),
    ]);
    let turn = work(&desk, 0, &brain, &Bench::default());
    assert_eq!(
        turn["reply"]["did"],
        json!([{"kind":"read","times":1,"files":["notes.txt"]},{"kind":"write","times":1,"files":["Ana.txt"]}])
    );
    desk.ask("A letter", &[]);
    let brain = Prepared::new([
        write("d1", "letter.txt", "Dear Ana"),
        call("d2", "read_file", json!({"path":"out/letter.txt"})),
        say("Here."),
    ]);
    let turn = work(&desk, 1, &brain, &Bench::default());
    assert_eq!(
        turn["reply"]["did"],
        json!([{"kind":"write","times":1,"files":["letter.txt"]}])
    );
}

// Use: a person asks about a file that turns out to be damaged. Sandy did look
// at it, which is not "only wrote this answer".
#[test]
fn a_file_that_could_not_be_opened_was_looked_at() {
    for path in ["attached/locked.docx", "./attached/locked.docx"] {
        let desk = Desk::new();
        desk.ask("What is in it?", &[("locked.docx", b"not a zip")]);
        let brain = Prepared::new([
            call("c", "read_file", json!({"paths":[path]})),
            say("I could not open it."),
        ]);
        run_until_idle(desk.workspace(), &brain, &sandy_host::tools::Toolbox::new());
        // Once by Sandy before the first question, once by the model.
        assert_eq!(
            desk.turn(0)["reply"]["did"],
            json!([{"kind":"read","times":2,"files":[],"unread":["locked.docx"]}]),
            "{path}"
        );
    }
}

// Use: a file is handed over again as it was, and fifty others lie between. It
// counts as handed over then, so it is not the one that makes room.
#[test]
fn a_file_handed_over_again_is_as_new_as_that_answer() {
    let desk = Desk::new();
    let many = Bench::running(|folder, _, _| {
        let names: Vec<String> = (10..60).map(|n| format!("{n}.txt")).collect();
        for name in &names {
            std::fs::write(folder.join("out").join(name), name).unwrap();
        }
        let made: Vec<_> = names.iter().map(String::as_str).collect();
        Some(done("ran", &made))
    });
    let tools = Bench::default();
    for (number, (tools, step)) in [
        (&tools, write("a", "keep.txt", "keep")),
        (&many, run("b")),
        (&tools, write("c", "keep.txt", "keep")),
    ]
    .into_iter()
    .enumerate()
    {
        desk.ask("Make", &[]);
        work(&desk, number, &Prepared::new([step, say("ok")]), tools);
    }
    desk.ask("Read it", &[]);
    let brain = Prepared::new([
        call("r", "read_file", json!({"path":"results/keep.txt"})),
        say("keep"),
    ]);
    work(&desk, 3, &brain, &tools);
    assert_eq!(
        last_outcome(&brain.shown.lock().unwrap()[1]),
        &done("keep", &[])
    );
}

/// The real tools, held before a call runs until the test has looked.
struct Held {
    tools: sandy_host::tools::Toolbox,
    begun: std::sync::mpsc::Sender<()>,
    go: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
}
impl Tools for Held {
    fn specs(&self) -> Vec<ToolSpec> {
        self.tools.specs()
    }
    fn about(&self, folder: &std::path::Path, call: &sandy_core::agent::Call) -> Vec<String> {
        self.tools.about(folder, call)
    }
    fn run(
        &self,
        folder: &std::path::Path,
        call: &sandy_core::agent::Call,
        stop: &dyn Cancellation,
    ) -> Outcome {
        self.begun.send(()).unwrap();
        self.go.lock().unwrap().recv().unwrap();
        self.tools.run(folder, call, stop)
    }
    fn open(
        &self,
        file: &std::path::Path,
        stop: &dyn Cancellation,
    ) -> Result<sandy_core::agent::Opened, String> {
        self.tools.open(file, stop)
    }
}

// Use: five notes are read at once. The line that says what Sandy does can say
// how many, not only the first name.
#[test]
fn what_sandy_is_reading_says_how_many_files() {
    let desk = Desk::new();
    let names = ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"];
    let files: Vec<(&str, &[u8])> = names.iter().map(|name| (*name, &b"1"[..])).collect();
    desk.ask("Add these up", &files);
    let paths: Vec<String> = names.iter().map(|n| format!("attached/{n}")).collect();
    let brain = Prepared::new([call("c", "read_file", json!({"paths":paths})), say("5")]);
    let (begun, begins) = std::sync::mpsc::channel();
    let (go, gone) = std::sync::mpsc::channel();
    let tools = Held {
        tools: sandy_host::tools::Toolbox::new(),
        begun,
        go: std::sync::Mutex::new(gone),
    };
    std::thread::scope(|scope| {
        scope.spawn(|| run_until_idle(desk.workspace(), &brain, &tools));
        begins.recv().unwrap();
        let doing = desk.turn(0)["work"]["doing"].clone();
        go.send(()).unwrap();
        assert_eq!(doing, json!({"kind":"read","file":"a.txt","count":5}));
    });
}

// Use: "lama sekali ya pakai openrouter free?" The line that says what Sandy
// does says since when: since it last got further, and not counting the time the
// job waited.
#[test]
fn what_sandy_does_says_since_when() {
    struct Looking<'a> {
        desk: &'a Desk,
        steps: Prepared,
        seen: std::sync::Mutex<Vec<Value>>,
    }
    impl Brain for Looking<'_> {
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
            let since = self.desk.turn(0)["work"]["since"].clone();
            self.seen.lock().unwrap().push(since);
            self.desk.clock.0.fetch_add(10_000, Ordering::SeqCst);
            self.steps.next(rules, talk, tools, stop)
        }
    }
    let desk = Desk::new();
    desk.ask("Add these up", &[]);
    // It waited for its turn before it was begun.
    desk.clock.0.store(1_060_000, Ordering::SeqCst);
    let brain = Looking {
        desk: &desk,
        steps: Prepared::new([run("r"), Err(Trouble::Offline), say("5")]),
        seen: Default::default(),
    };
    // The program takes half a minute.
    let clock = desk.clock.clone();
    let (begun, begins) = std::sync::mpsc::channel();
    let (go, gone) = std::sync::mpsc::channel::<()>();
    let gone = std::sync::Mutex::new(gone);
    let tools = Bench::running(move |_, _, _| {
        begun.send(()).unwrap();
        gone.lock().unwrap().recv().unwrap();
        clock.0.fetch_add(30_000, Ordering::SeqCst);
        None
    });
    std::thread::scope(|scope| {
        scope.spawn(|| run_until_idle(desk.workspace(), &brain, &tools));
        begins.recv().unwrap();
        let running = desk.turn(0)["work"]["since"].clone();
        go.send(()).unwrap();
        assert_eq!(running, json!(1_070_000));
    });
    assert_eq!(desk.turn(0)["work"]["since"], Value::Null);
    // With no connection the job waits, and begins anew when it goes on.
    desk.clock.0.store(2_000_000, Ordering::SeqCst);
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(state(&desk.turn(0)).0, "finished");
    assert_eq!(
        *brain.seen.lock().unwrap(),
        [json!(1_060_000), json!(1_100_000), json!(2_000_000)]
    );
}
