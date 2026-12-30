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
use sandy_core::policy::internet::Reach;
use sandy_core::ports::Cancellation;
use sandy_core::protocol::Pace;
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Mutex;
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
            *web = Some(Box::new(Web {
                words: call.arguments["words"].as_str().map(String::from),
                failed,
                ..Web::default()
            }));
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

    // An hour without a connection is no part of any step, and the time counts
    // from when the job was taken up again.
    desk.clock.0.fetch_add(3_600_000, Ordering::SeqCst);
    let brain = Thinks::of(&desk, [run("late"), Err(Trouble::NeedsBrain)]);
    run_until_idle(desk.workspace(), &brain, &takes_three_seconds(&desk));
    let work = desk.turn(0)["work"].clone();
    let late = json!({"kind":"run","millis":7_000});
    steps.as_array_mut().unwrap().push(late);
    assert_eq!(
        (&work["began"], &work["steps"]),
        (&json!(4_719_000), &steps)
    );
    // The answer says what was done. No list stands beside it.
    let brain = Thinks::of(&desk, [say("3")]);
    run_until_idle(desk.workspace(), &brain, &takes_three_seconds(&desk));
    let work = desk.turn(0)["work"].clone();
    assert_eq!(work["state"], "finished", "{work}");
    assert_eq!(work["began"], 4_730_000);
    assert_eq!(work.get("steps"), None);
}

/// Tools during whose first call the person presses Pause, or the program ends.
struct Breaks<'a>(&'a Desk, Bench, &'a str);
impl Tools for Breaks<'_> {
    fn specs(&self) -> Vec<ToolSpec> {
        self.1.specs()
    }
    fn about(&self, folder: &Path, call: &Call) -> Vec<String> {
        self.1.about(folder, call)
    }
    fn reaches(&self, call: &Call) -> Result<Option<Reach>, String> {
        self.1.reaches(call)
    }
    fn run(&self, folder: &Path, call: &Call, stop: &dyn Cancellation) -> Outcome {
        match self.2 {
            "pause" => assert_eq!(self.0.control(0, "pause")["status"], "ok"),
            _ => self.0.workspace().close(),
        }
        self.1.run(folder, call, stop)
    }
    fn open(&self, file: &Path, stop: &dyn Cancellation) -> Result<Opened, String> {
        self.1.open(file, stop)
    }
}

// Fault: a search is cut off as the program ends, or by Pause. The person turns
// searching off and goes on the next morning, when the search is refused. The
// night is no part of its step.
#[test]
fn a_night_is_no_part_of_a_step() {
    for how in ["pause", "the program ends"] {
        let mut desk = Desk::new();
        desk.search(true);
        desk.ask("What is a dollar today?", &[]);
        let search = call("s", "search_web", json!({"words":"kurs dolar"}));
        let brain = Thinks::of(&desk, [search]);
        let tools = Breaks(&desk, Bench::default(), how);
        run_until_idle(desk.workspace(), &brain, &tools);
        desk.reopen();
        desk.clock.0.fetch_add(8 * 3_600_000, Ordering::SeqCst);
        desk.search(false);
        if how == "pause" {
            assert_eq!(desk.control(0, "resume")["status"], "ok");
        }
        let brain = Thinks::of(&desk, [Err(Trouble::NeedsBrain)]);
        run_until_idle(desk.workspace(), &brain, &Bench::default());
        let work = desk.turn(0)["work"].clone();
        let step = json!({"kind":"internet","words":"kurs dolar","millis":4_000,"failed":true});
        assert_eq!(work["steps"], json!([step]), "{how}: {work}");
    }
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

/// What a reply does, piece by piece, before its step is there.
enum Bit {
    Words(&'static str),
    TakenBack,
    /// The person presses Stop.
    Stop,
}
use Bit::*;

/// A brain that writes its replies piece by piece, and notes what the person
/// sees after each piece. The first note of a reply is from before its words.
struct Writes<'a> {
    desk: &'a Desk,
    replies: Mutex<std::collections::VecDeque<Vec<Bit>>>,
    steps: Prepared,
    seen: Mutex<Vec<Value>>,
}
impl<'a> Writes<'a> {
    fn of(
        desk: &'a Desk,
        replies: impl IntoIterator<Item = (Vec<Bit>, Result<Step, Trouble>)>,
    ) -> Self {
        let (replies, steps): (Vec<_>, Vec<_>) = replies.into_iter().unzip();
        Self {
            desk,
            replies: Mutex::new(replies.into()),
            steps: Prepared::new(steps),
            seen: Mutex::default(),
        }
    }
    fn look(&self) {
        let seen = self.desk.turn(0)["work"]["writing"].clone();
        self.seen.lock().unwrap().push(seen);
    }
    /// What was seen, with an empty text for nothing at all.
    fn seen(&self) -> Vec<String> {
        let seen = self.seen.lock().unwrap();
        seen.iter()
            .map(|seen| seen.as_str().unwrap_or_default().into())
            .collect()
    }
}
impl Brain for Writes<'_> {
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
        self.steps.next(rules, talk, tools, stop)
    }
    fn next_at(
        &self,
        _pace: Pace,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
        writing: &dyn Fn(Option<&str>),
    ) -> Result<Step, Trouble> {
        self.look();
        for bit in self.replies.lock().unwrap().pop_front().unwrap() {
            match bit {
                Words(words) => writing(Some(words)),
                TakenBack => writing(None),
                Stop => assert_eq!(self.desk.control(0, "stop")["status"], "ok"),
            }
            self.look();
        }
        self.next(rules, talk, tools, stop)
    }
}

/// Whether a file of the workspace holds these words.
fn on_disk(folder: &Path, words: &str) -> bool {
    std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .any(|path| {
            if path.is_dir() {
                return on_disk(&path, words);
            }
            let bytes = std::fs::read(&path).unwrap_or_default();
            bytes.windows(words.len()).any(|at| at == words.as_bytes())
        })
}

// Use: "lama sekali ya pakai openrouter free?" The person reads the answer while
// it is written, and the view says that it moved. The words are held in memory
// alone.
#[test]
fn the_answer_is_seen_while_it_is_written() {
    struct Reads<'a>(&'a Desk, Mutex<Vec<Value>>);
    impl Brain for Reads<'_> {
        fn ready(&self) -> bool {
            true
        }
        fn next(
            &self,
            _: &str,
            _: &[Entry],
            _: &[ToolSpec],
            _: &dyn Cancellation,
        ) -> Result<Step, Trouble> {
            say("Rice is out of stock.")
        }
        fn next_at(
            &self,
            _: Pace,
            rules: &str,
            talk: &[Entry],
            tools: &[ToolSpec],
            stop: &dyn Cancellation,
            writing: &dyn Fn(Option<&str>),
        ) -> Result<Step, Trouble> {
            self.1.lock().unwrap().push(self.0.chat());
            for words in ["Rice is", " out of"] {
                writing(Some(words));
                self.1.lock().unwrap().push(self.0.chat());
            }
            assert!(!on_disk(&self.0.root(), "Rice is"));
            self.next(rules, talk, tools, stop)
        }
    }
    let desk = Desk::new();
    desk.ask("What is missing?", &[]);
    let brain = Reads(&desk, Mutex::default());
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let mut chats = brain.1.into_inner().unwrap();
    chats.push(desk.chat());
    let writing: Vec<_> = chats
        .iter()
        .map(|chat| chat["turns"][0]["work"]["writing"].clone())
        .collect();
    let nothing = Value::Null;
    assert_eq!(
        writing,
        [
            nothing.clone(),
            json!("Rice is"),
            json!("Rice is out of"),
            nothing
        ]
    );
    let mut revisions: Vec<_> = chats.iter().map(|chat| chat["revision"].as_str()).collect();
    revisions.dedup();
    assert_eq!(revisions.len(), 4);
    assert_eq!(
        chats[3]["turns"][0]["reply"]["text"],
        "Rice is out of stock."
    );
}

// Fault: a made file does not open, so the answer about it does not count. Its
// words are gone before the next ones come, and so are those of a reply that
// asked for a tool after all.
#[test]
fn what_is_taken_back_is_not_seen_any_more() {
    let write = |id, text| {
        let arguments = json!({"name":"list.txt","text":text});
        call(id, "write_file", arguments)
    };
    let desk = Desk::new();
    desk.ask("Make a list", &[]);
    let brain = Writes::of(
        &desk,
        [
            (vec![Words("I will"), TakenBack], write("a", "damaged")),
            (vec![Words("Here it is.")], say("Here it is.")),
            (vec![], write("b", "rice")),
            (vec![Words("Now it opens.")], say("Now it opens.")),
        ],
    );
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert_eq!(desk.turn(0)["reply"]["text"], "Now it opens.");
    assert_eq!(
        brain.seen(),
        ["", "I will", "", "", "Here it is.", "", "", "Now it opens."]
    );
}

// Use: the person presses Stop while the answer is written and may be reading
// it. What they could read stays, also after the app was closed. It is no
// answer, and nothing that still comes is added.
#[test]
fn stop_keeps_the_words_that_were_shown() {
    let mut desk = Desk::new();
    desk.ask("What is missing?", &[]);
    let brain = Writes::of(
        &desk,
        [(vec![Words("Rice"), Stop, Words(" is")], say("Rice is out."))],
    );
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert_eq!(brain.seen(), ["", "Rice", "Rice", "Rice"]);
    desk.reopen();
    assert_eq!(desk.turn(0)["work"]["state"], "stopped");
    assert_eq!(desk.turn(0)["work"]["writing"], "Rice");
    assert_eq!(desk.turn(0).get("reply"), None);
    // The next request is not told of them.
    desk.ask("And now?", &[]);
    let brain = Thinks::of(&desk, [say("Nothing.")]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert!(!format!("{:?}", brain.1.shown.lock().unwrap()).contains("Rice"));
}

// Fault: the drive of 27 December 2026. A file was made before Stop, and the
// person looked for it. The app says that it was not kept, by the steps of the
// job: they name it, and nobody has it any more.
#[test]
fn a_file_made_before_stop_is_named_and_not_kept() {
    let mut desk = Desk::new();
    desk.ask("Make the rota", &[]);
    let rota = json!({"name":"rota.txt","text":"Siti"});
    let brain = Writes::of(
        &desk,
        [
            (vec![], call("a", "write_file", rota)),
            (vec![Words("The rota"), Stop], say("The rota is ready.")),
        ],
    );
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    desk.reopen();
    let brain = Thinks::of(&desk, [say("Nothing.")]);
    desk.ask("And now?", &[]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let stopped = desk.turn(0);
    assert_eq!(stopped["work"]["state"], "stopped");
    assert_eq!(stopped["work"]["steps"][0]["kind"], "write");
    assert_eq!(stopped["work"]["steps"][0]["file"], "rota.txt");
    assert_eq!(stopped.get("reply"), None);
    assert_eq!(desk.folders(), 0);
    let handed: i64 = desk
        .db()
        .query_row("SELECT count(*) FROM files", [], |r| r.get(0))
        .unwrap();
    assert_eq!(handed, 0);
}

// Fault: a reply broke off. What it said is part of the answer, and stands before
// the rest while that is written.
#[test]
fn the_words_of_a_reply_that_broke_off_stay() {
    let desk = Desk::new();
    desk.ask("What is missing?", &[]);
    let cut = Step {
        say: "Rice is out.".into(),
        cut: true,
        ..Step::default()
    };
    let brain = Writes::of(
        &desk,
        [
            (vec![Words("Rice is out.")], Ok(cut)),
            (vec![Words("So is tea.")], say("So is tea.")),
        ],
    );
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let whole = "Rice is out.\n\nSo is tea.";
    assert_eq!(desk.turn(0)["reply"]["text"], whole);
    assert_eq!(brain.seen(), ["", "Rice is out.", "Rice is out.", whole]);
}

// Owner: the person never sees the inner folders. A brain is told paths and
// repeats them, so the words name each file as the answer will, also while a
// path has only half arrived.
#[test]
fn the_words_name_files_as_the_person_knows_them() {
    let desk = Desk::new();
    desk.ask("Make a list", &[("shop rice.txt", b"1")]);
    let made = json!({"name":"my list.txt","text":"rice"});
    let brain = Writes::of(
        &desk,
        [
            (vec![], call("a", "write_file", made)),
            (
                vec![
                    Words("From attached/shop"),
                    Words(" rice.txt I made out/"),
                    Words("my"),
                    Words(" list.txt for work/life. See work/notes.txt"),
                    Words(" too."),
                ],
                say("From attached/shop rice.txt I made out/my list.txt for work/life."),
            ),
        ],
    );
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let whole = "From shop rice.txt I made my list.txt for work/life.";
    assert_eq!(desk.turn(0)["reply"]["text"], whole);
    assert_eq!(
        brain.seen()[2..],
        [
            "From",
            "From shop rice.txt I made",
            "From shop rice.txt I made",
            // What names a folder of its own is sent back, so it is not shown.
            &format!("{whole} See"),
            &format!("{whole} See"),
        ]
    );
}

// Use: a person asks for files sorted into a folder, and it is called as one of
// the inner ones is. It is theirs, so the words that name it are seen too.
#[test]
fn a_folder_of_the_person_is_named_while_the_answer_is_written() {
    let desk = Desk::new();
    desk.ask("Put the notes in a folder work", &[]);
    let words = ["It is in out/work/", "note.txt.", " Three lines."];
    let whole = "It is in out/work/note.txt. Three lines.";
    let brain = Writes::of(
        &desk,
        [
            (vec![], call("a", "run_program", json!({}))),
            (words.map(Words).into(), say(whole)),
        ],
    );
    let tools = Bench::running(|folder, _, _| {
        std::fs::create_dir(folder.join("out/work")).unwrap();
        std::fs::write(folder.join("out/work/note.txt"), "1\n2\n3").unwrap();
        None
    });
    run_until_idle(desk.workspace(), &brain, &tools);
    let whole = "It is in work/note.txt. Three lines.";
    assert_eq!(desk.turn(0)["reply"]["text"], whole);
    assert_eq!(
        brain.seen()[2..],
        ["It is in work", "It is in work/note.txt.", whole]
    );
}

/// Tools that note what the person sees while they run.
struct Looks<'a>(&'a Desk, Bench, Mutex<Vec<Value>>);
impl Tools for Looks<'_> {
    fn specs(&self) -> Vec<ToolSpec> {
        self.1.specs()
    }
    fn about(&self, folder: &Path, call: &Call) -> Vec<String> {
        self.1.about(folder, call)
    }
    fn run(&self, folder: &Path, call: &Call, stop: &dyn Cancellation) -> Outcome {
        self.2.lock().unwrap().push(self.0.turn(0)["work"].clone());
        self.1.run(folder, call, stop)
    }
    fn open(&self, file: &Path, stop: &dyn Cancellation) -> Result<Opened, String> {
        self.1.open(file, stop)
    }
}

// Fault: a reply broke off, and the one after it asks for a tool. The piece is
// then no part of the answer, and is not seen while the tool runs.
#[test]
fn a_piece_that_led_to_a_tool_is_not_seen_any_more() {
    let desk = Desk::new();
    desk.ask("Make a list", &[]);
    let cut = Step {
        say: "I will make".into(),
        cut: true,
        ..Step::default()
    };
    let write = json!({"name":"list.txt","text":"rice"});
    let brain = Writes::of(
        &desk,
        [
            (vec![Words("I will make")], Ok(cut)),
            (vec![], call("a", "write_file", write)),
            (vec![Words("Here it is.")], say("Here it is.")),
        ],
    );
    let tools = Looks(&desk, Bench::default(), Mutex::default());
    run_until_idle(desk.workspace(), &brain, &tools);
    let seen = tools.2.into_inner().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["doing"]["kind"], "write");
    assert_eq!(seen[0].get("writing"), None);
    assert_eq!(desk.turn(0)["reply"]["text"], "Here it is.");
}
