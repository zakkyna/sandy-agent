use sandy_core::agent::RAN_WELL;
use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

// Use, U07: deleting a completed request removes its words and its files.
#[test]
fn forgotten_request_leaves_no_words_in_the_workspace() {
    use sandy_host::agent::run_until_idle;

    let desk = desk::Desk::new();
    let word = "uniqueforgetword";
    desk.ask(
        word,
        &[
            ("given.txt", word.as_bytes()),
            ("shared.txt", b"shared content"),
        ],
    );
    let brain = prepared::Prepared::new([
        prepared::call("a", "write_file", json!({"name":"made.txt","text":word})),
        prepared::say(word),
    ]);
    run_until_idle(desk.workspace(), &brain, &desk::Bench::default());
    // An upload that a crash left behind.
    std::fs::write(desk.root().join("files/incoming/left"), word).unwrap();
    let id = desk.turn(0)["messageId"].clone();
    desk.ask(
        "Another request",
        &[
            ("shared.txt", b"shared content"),
            ("own.txt", b"own content"),
        ],
    );
    let other = prepared::Prepared::new([
        prepared::call(
            "b",
            "write_file",
            json!({"name":"other.txt","text":"other result"}),
        ),
        prepared::say("Other answer"),
    ]);
    run_until_idle(desk.workspace(), &other, &desk::Bench::default());
    let reply = desk.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ForgetRequest","authorityGeneration":"1","channelId":"general","messageId":id}));
    assert_eq!(reply["status"], "ok", "{reply}");
    idle(&desk);
    assert_no_bytes(&desk.root(), word.as_bytes());
    assert_eq!(desk.turns().len(), 1);
    let file = desk.turn(0)["reply"]["files"][0].clone();
    assert_eq!(desk.file_bytes(&file), b"other result");
    for (item, bytes) in [
        ("item2-0", b"shared content".as_slice()),
        ("item2-1", b"own content".as_slice()),
    ] {
        let reply = desk.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ReadFile","fileId":item,"version":"1","offset":0,"length":100}));
        assert_eq!(reply["data"], desk::upload::base64(bytes));
    }
}

// Fault, U07: a later request that had read the deleted file kept its words, which
// could then be found, sent to the brain and searched for without a question.
#[test]
fn a_later_request_keeps_its_answer_but_not_what_it_read() {
    let desk = desk::Desk::new();
    let word = "uniqueforgetword";
    desk.ask("Older, and on hold", &[]);
    let older = desk.turn(0)["work"]["workId"].clone();
    let draft = prepared::call("a", "write_file", json!({"name":"d.txt","text":"draft"}));
    let brain = prepared::Prepared::new([
        draft,
        prepared::call("b", "search_web", json!({"words":"a"})),
    ]);
    sandy_host::agent::run_until_idle(desk.workspace(), &brain, &desk::Bench::default());
    desk.ask("Read it", &[("Letter.txt", word.as_bytes())]);
    desk.ask(
        "And now?",
        &[
            ("letter.txt", word.as_bytes()),
            ("letters 12:30.txt", b"sowing"),
            ("letters 12:30.txt", b"harvest"),
        ],
    );
    let read = |id: &str, path: &str| prepared::call(id, "read_file", json!({"path":path}));
    let brain = prepared::Prepared::new([
        prepared::say("Read"),
        read("a", "attached/letter (2).txt"),
        read("b", "attached/letters 12:30 (2).txt"),
        prepared::call("c", "run_program", json!({"script":word})),
        prepared::say("Paid on Friday"),
    ]);
    let ran = desk::Bench::running(move |_, call, _| {
        (call.tool == "run_program").then(|| desk::done(&format!("{RAN_WELL}{word}"), &[]))
    });
    sandy_host::agent::run_until_idle(desk.workspace(), &brain, &ran);
    // A brain says something on the way, and keeps for itself what it wrote.
    let kept =
        "UPDATE steps SET keep=?1,say=IIF(say='',?1,say) WHERE speaker='brain' AND work_id<>?2";
    desk.db().execute(kept, (word, older.as_str())).unwrap();
    // As if each file was a photo.
    let photos = "INSERT INTO pictures(work_id,step,call,ordinal,media_type,bytes) SELECT work_id,step,ordinal,0,'image/png',x'00' FROM calls WHERE tool='read_file'";
    desk.db().execute(photos, []).unwrap();
    let before = desk.turns();
    assert_eq!(before[2]["work"]["state"], "finished", "{before:?}");
    assert_eq!(
        desk.request(&forget(before[1]["messageId"].clone()))["status"],
        "ok"
    );
    let after = desk.turns();
    assert_eq!((&after[0], &after[1]), (&before[0], &before[2]));
    idle(&desk);
    assert!(
        desk.root()
            .join("jobs")
            .join(older.as_str().unwrap())
            .exists()
    );
    let find = |words: &str| {
        let find = json!({"protocol":{"major":1,"minor":0},"operation":"Find","channelId":"general","words":words});
        desk.request(&find)["found"]["hits"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!((find(word), find("harvest"), find("friday")), (0, 1, 1));
    let journal = "SELECT group_concat(held) FROM (SELECT arguments||COALESCE(outcome,'') AS held FROM calls UNION SELECT say||COALESCE(keep,'') FROM steps)";
    let journal: String = desk.db().query_row(journal, [], |r| r.get(0)).unwrap();
    assert!(!journal.contains(word), "{journal}");
    let photos = "SELECT group_concat(DISTINCT c.files) FROM pictures p JOIN calls c ON c.work_id=p.work_id AND c.step=p.step AND c.ordinal=p.call";
    let photos: String = desk.db().query_row(photos, [], |r| r.get(0)).unwrap();
    assert!(photos.contains("letters 12"), "{photos}");
    assert!(!photos.contains("letter (2)"), "{photos}");
}

// Fault, U07: files with a name the disk does not take as it is, the lines a later
// file lost, and words the person kept from being sent all stayed after a deletion.
#[test]
fn a_later_request_holds_nothing_of_a_deleted_file() {
    let desk = desk::Desk::new();
    let word = "uniqueforgetword";
    let names = ["Invoice 12:2026.txt", " letter.txt", ".note.txt", "letter "];
    let contract = format!("keep\n{word}\n");
    let mut files = names.map(|name| (name, word.as_bytes())).to_vec();
    files.push(("contract.txt", contract.as_bytes()));
    files.push(("broken.docx", word.as_bytes()));
    desk.ask("Keep these", &files);
    let own: [(&str, &[u8]); 2] = [("broken.docx", b"not a zip"), ("own.txt", b"own")];
    desk.ask("Take the price out", &own);
    desk.search(true);
    let words = format!("{word} 3201 1234 5678 9012");
    let mut said = vec![prepared::say("Kept")];
    for name in names {
        let path = format!("attached/{name}");
        said.push(prepared::call(name, "read_file", json!({"path":path})));
    }
    let made = json!({"name":"contract.txt","text":"keep\n"});
    said.push(prepared::call("w", "write_file", made));
    // A draft with the words of the file, read in one go with a file that stays.
    let draft = |text: &str| json!({"name":"copy.txt","text":text});
    said.push(prepared::call("d", "write_file", draft(word)));
    let both = r#"["attached/own.txt","out/copy.txt"]"#;
    said.push(prepared::call("b", "read_file", json!({"paths":both})));
    said.push(prepared::call("e", "write_file", draft("empty")));
    let broken = json!({"paths":["attached/broken (2).docx"]});
    said.push(prepared::call("u", "read_file", broken));
    said.push(prepared::call("s", "search_web", json!({"words":words})));
    let tools = sandy_host::tools::Toolbox::new();
    sandy_host::agent::run_until_idle(desk.workspace(), &prepared::Prepared::new(said), &tools);
    assert_eq!(desk.answer(1, "no")["status"], "ok");
    // The second answers the fresh look at the line that is gone.
    let brain = prepared::Prepared::new(["Done", "OK"].map(prepared::say));
    sandy_host::agent::run_until_idle(desk.workspace(), &brain, &tools);
    let later = desk.turn(1);
    assert_eq!(later["reply"]["files"][0]["changed"]["gone"], 1, "{later}");
    let id = desk.turn(0)["messageId"].clone();
    assert_eq!(desk.request(&forget(id))["status"], "ok");
    idle(&desk);
    assert_no_bytes(&desk.root(), word.as_bytes());
    let after = desk.turn(0);
    assert_eq!(after["reply"]["text"], "Done");
    // Its own file, which could not be opened, is still named.
    assert_eq!(after["reply"]["did"], later["reply"]["did"], "{after}");
}

// Fault, U07: with the only file deleted, a number from it that a later answer still
// said went to the search companies without a question.
#[test]
fn what_an_answer_still_quotes_is_asked_about() {
    let desk = desk::Desk::new();
    desk.ask("Read it", &[("card.txt", b"3201 1234 5678 9012")]);
    desk.ask("Which number?", &[]);
    let brain = prepared::Prepared::new(["Read", "It is 3201 1234 5678 9012."].map(prepared::say));
    sandy_host::agent::run_until_idle(desk.workspace(), &brain, &desk::Bench::default());
    let id = desk.turn(0)["messageId"].clone();
    assert_eq!(desk.request(&forget(id))["status"], "ok");
    desk.search(true);
    desk.ask("Whose is it?", &[]);
    let search = prepared::call("s", "search_web", json!({"words":"3201 1234 5678 9012"}));
    let brain = prepared::Prepared::new([search]);
    sandy_host::agent::run_until_idle(desk.workspace(), &brain, &desk::Bench::default());
    assert_eq!(desk.turn(1)["work"]["state"], "needs_permission");
}

fn way(how: &str) -> Value {
    json!({"name":"Letter","when":"Letters","how":how})
}
/// The person presses Keep on the card `at`.
fn keep(desk: &desk::Desk, at: usize) {
    let way = desk.chat()["ways"][at].clone();
    let reply = desk.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ControlWay","authorityGeneration":"1","wayId":way["wayId"],"control":"keep","seen":way["revision"]}));
    assert_eq!(reply["status"], "ok", "{reply}");
}

// Use, U07: what the person kept from a deleted request goes with it. What they kept
// from a later one, and what that one still proposes, stays as its answer does.
#[test]
fn a_kept_way_goes_with_its_request() {
    let desk = desk::Desk::new();
    for text in ["First", "Second", "Third"] {
        desk.ask(text, &[]);
        let brain = prepared::Prepared::new([
            prepared::call(
                "k",
                "keep_way",
                json!({"name":text,"when":"Letters","how":text}),
            ),
            prepared::say("Done"),
        ]);
        sandy_host::agent::run_until_idle(desk.workspace(), &brain, &desk::Bench::default());
    }
    keep(&desk, 0);
    keep(&desk, 1);
    let id = desk.turn(0)["messageId"].clone();
    assert_eq!(desk.request(&forget(id))["status"], "ok");
    let ways = desk.chat()["ways"].clone();
    let left = |at: usize| {
        (
            ways[at]["name"].as_str().unwrap(),
            ways[at]["kept"].as_bool().unwrap(),
        )
    };
    assert_eq!([left(0), left(1)], [("Second", true), ("Third", false)]);
    assert!(ways.get(2).is_none());
}

fn forget(id: Value) -> Value {
    json!({"protocol":{"major":1,"minor":0},"operation":"ForgetRequest","authorityGeneration":"1","channelId":"general","messageId":id})
}

/// The program looks once more whether there is something to do.
fn idle(desk: &desk::Desk) {
    let brain = prepared::Prepared::new([]);
    sandy_host::agent::run_until_idle(desk.workspace(), &brain, &desk::Bench::default());
}

fn assert_no_bytes(path: &std::path::Path, word: &[u8]) {
    for entry in std::fs::read_dir(path).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            assert_no_bytes(&entry.path(), word);
        } else if entry.file_type().unwrap().is_file() {
            assert!(
                !std::fs::read(entry.path())
                    .unwrap()
                    .windows(word.len())
                    .any(|part| part == word),
                "{}",
                entry.path().display()
            );
        }
    }
}

// Fault, U04: a crash at each boundary leaves the old request or removes it fully.
#[test]
fn crash_at_each_forget_boundary() {
    use sandy_core::ports::Session;
    use std::sync::{Arc, atomic::AtomicU64};
    if let Ok(root) = std::env::var("SANDY_FORGET_ROOT") {
        let point = std::env::var("SANDY_FORGET_POINT").unwrap();
        let id = std::env::var("SANDY_FORGET_ID").unwrap();
        struct Ids;
        impl sandy_core::ports::IdSource for Ids {
            fn id(&self, prefix: &str) -> std::io::Result<String> {
                Ok(format!("{prefix}unused"))
            }
        }
        let workspace = sandy_host::workspace::open_workspace_with_hook(
            std::path::Path::new(&root),
            desk::TestClock(Arc::new(AtomicU64::new(1_000_000))),
            Ids,
            move |name| {
                if name == point {
                    std::process::abort();
                }
            },
        )
        .unwrap();
        workspace.submit(
            &Session::owner(),
            &serde_json::to_vec(&forget(json!(id))).unwrap(),
        );
        panic!("kill point was not reached");
    }
    for point in ["forget_before_commit", "forget_after_commit"] {
        let mut desk = desk::Desk::new();
        let word = "crashuniqueforgetword";
        desk.ask(word, &[("secret.txt", word.as_bytes())]);
        sandy_host::agent::run_until_idle(
            desk.workspace(),
            &prepared::Prepared::new([prepared::say(word)]),
            &desk::Bench::default(),
        );
        let first = desk.turn(0);
        desk.ask("other", &[]);
        let other = desk.turn(1);
        let job = other["work"]["workId"].as_str().unwrap();
        let folder = desk.root().join("jobs").join(job);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("draft"), word).unwrap();
        std::fs::write(desk.root().join("jobs").join(format!("{job}.json")), word).unwrap();
        std::fs::write(desk.root().join("jobs").join(format!("{job}.kept")), word).unwrap();
        // It goes on only when the person says so.
        let pause = "UPDATE work SET state='paused' WHERE id=?1";
        desk.db().execute(pause, [job]).unwrap();
        let root = desk.root();
        desk.close();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash_at_each_forget_boundary"])
            .env("SANDY_FORGET_ROOT", &root)
            .env("SANDY_FORGET_POINT", point)
            .env("SANDY_FORGET_ID", first["messageId"].as_str().unwrap())
            .status()
            .unwrap();
        assert!(!status.success(), "{point}");
        desk.reopen();
        if point == "forget_before_commit" {
            assert_eq!(desk.turns().len(), 2);
            assert!(folder.exists());
        } else {
            assert_eq!(desk.turns().len(), 1);
            idle(&desk);
            assert!(!folder.exists());
            assert!(!root.join("jobs").join(format!("{job}.json")).exists());
            assert!(!root.join("jobs").join(format!("{job}.kept")).exists());
            assert_no_bytes(&root, word.as_bytes());
        }
    }
}

// Use, U07: a running job blocks deletion; retries and authority are checked.
#[test]
fn running_retries_and_authority() {
    let desk = desk::Desk::new();
    desk.ask("first", &[]);
    let id = desk.turn(0)["messageId"].clone();
    let (started, ready) = std::sync::mpsc::channel();
    let (release, proceed) = std::sync::mpsc::channel();
    let proceed = std::sync::Mutex::new(proceed);
    let tools = desk::Bench::running(move |_, _, _| {
        started.send(()).unwrap();
        proceed.lock().unwrap().recv().unwrap();
        Some(desk::done("done", &[]))
    });
    let brain = prepared::Prepared::new([
        prepared::call("run", "run_program", json!({})),
        prepared::say("Done"),
    ]);
    std::thread::scope(|scope| {
        scope.spawn(|| sandy_host::agent::run_until_idle(desk.workspace(), &brain, &tools));
        ready.recv().unwrap();
        let reply = desk.request(&forget(id.clone()));
        release.send(()).unwrap();
        assert_eq!(reply["code"], "conflict");
    });
    let db = desk.db();
    let mut wrong = forget(id.clone());
    wrong["authorityGeneration"] = json!("2");
    assert_eq!(desk.request(&wrong)["code"], "expired");
    let stranger = sandy_core::ports::Session {
        actor: "other".into(),
        ..sandy_core::ports::Session::owner()
    };
    let reply = desk
        .workspace()
        .submit(&stranger, &serde_json::to_vec(&forget(id.clone())).unwrap());
    assert_eq!(serde_json::to_value(reply).unwrap()["code"], "unavailable");
    db.execute(
        "INSERT INTO channels SELECT 'other',id,'Other' FROM workspace",
        [],
    )
    .unwrap();
    db.execute("UPDATE messages SET channel_id='other'", [])
        .unwrap();
    assert_eq!(desk.request(&forget(id.clone()))["code"], "unavailable");
    db.execute("UPDATE messages SET channel_id='general'", [])
        .unwrap();
    assert_eq!(desk.request(&forget(id.clone()))["status"], "ok");
    assert_eq!(desk.request(&forget(id))["status"], "ok");
}

// Fault, U04: a reader prevents truncating the log until it releases its snapshot.
#[test]
fn busy_log_is_truncated_when_idle() {
    let desk = desk::Desk::new();
    let word = "busyuniqueforgetword";
    desk.ask(word, &[("given.txt", word.as_bytes())]);
    let brain = prepared::Prepared::new([
        prepared::call("a", "write_file", json!({"name":"made.txt","text":word})),
        prepared::say(word),
    ]);
    sandy_host::agent::run_until_idle(desk.workspace(), &brain, &desk::Bench::default());
    let id = desk.turn(0)["messageId"].clone();
    let reader = desk.db();
    reader
        .execute_batch("BEGIN; SELECT * FROM messages;")
        .unwrap();
    assert_eq!(desk.request(&forget(id))["status"], "ok");
    // Another file is on its way.
    let coming = desk.root().join("files/incoming/coming");
    std::fs::write(&coming, "part").unwrap();
    let start = std::time::Instant::now();
    idle(&desk);
    assert!(coming.exists());
    assert!(start.elapsed() < std::time::Duration::from_secs(4));
    let wal = std::fs::read(desk.root().join("state/workspace.db-wal")).unwrap();
    assert!(wal.windows(word.len()).any(|part| part == word.as_bytes()));
    reader.execute_batch("COMMIT").unwrap();
    idle(&desk);
    assert_no_bytes(&desk.root(), word.as_bytes());
}

// Fault, U04: an unanswered permission is asked again after the earlier request goes.
#[test]
fn waiting_question_is_asked_again() {
    let desk = desk::Desk::new();
    desk.ask("First", &[]);
    sandy_host::agent::run_until_idle(
        desk.workspace(),
        &prepared::Prepared::new([prepared::say("Done")]),
        &desk::Bench::default(),
    );
    let id = desk.turn(0)["messageId"].clone();
    desk.ask("Second", &[]);
    let search = || prepared::call("s", "search_web", json!({"words":"weather"}));
    // Fault, U28: what it had proposed stood there twice when it began anew.
    let plan = json!({"text":"Do the first again","at":"07:00","days":"daily"});
    sandy_host::agent::run_until_idle(
        desk.workspace(),
        &prepared::Prepared::new([
            prepared::call("p", "schedule", plan),
            prepared::call("k", "keep_way", way("First")),
            search(),
        ]),
        &desk::Bench::default(),
    );
    let old = desk.answer_to(1, 0, "yes");
    let job = desk.turn(1)["work"]["workId"].as_str().unwrap().to_owned();
    let draft = desk.root().join("jobs").join(job).join("draft.txt");
    std::fs::write(&draft, "First").unwrap();
    assert_eq!(desk.request(&forget(id))["status"], "ok");
    let again = desk.turn(0);
    assert_eq!(again["work"]["state"], "pending");
    assert!(again["work"].get("questions").is_none(), "{again}");
    let steps = "SELECT (SELECT COUNT(*) FROM steps)+(SELECT COUNT(*) FROM questions)+(SELECT COUNT(*) FROM schedules)+(SELECT COUNT(*) FROM ways)";
    let steps: i64 = desk.db().query_row(steps, [], |r| r.get(0)).unwrap();
    assert_eq!(steps, 0);
    assert_eq!(desk.request(&old)["status"], "refused");
    sandy_host::agent::run_until_idle(
        desk.workspace(),
        &prepared::Prepared::new([search()]),
        &desk::Bench::default(),
    );
    assert_eq!(desk.turn(0)["work"]["state"], "needs_permission");
    assert!(!draft.exists() && draft.parent().unwrap().exists());
    assert_ne!(desk.answer_to(0, 0, "yes")["questionId"], old["questionId"]);
}

// Fault, U07: a later request that began anew did what the person had said no to,
// and opened an address on a yes from before.
#[test]
fn a_no_still_holds_and_a_yes_is_asked_again() {
    let page = |address: &str| {
        let address = json!({"address":address});
        prepared::call("page", "open_address", address)
    };
    let search = || prepared::call("search", "search_web", json!({"words":"uniquerefusedword"}));
    for no in [|| None, || Some("https://a.example/1")] {
        let no = || no().map_or_else(search, page);
        let yes = || page("https://b.example/2");
        let desk = desk::Desk::new();
        let tools = desk::Bench::default();
        let work = |said: Vec<_>| {
            let brain = prepared::Prepared::new(said);
            sandy_host::agent::run_until_idle(desk.workspace(), &brain, &tools);
        };
        desk.ask("First", &[]);
        work(vec![prepared::say("Done")]);
        desk.ask("Second", &[]);
        work(vec![no()]);
        assert_eq!(desk.answer(1, "no")["status"], "ok");
        work(vec![yes()]);
        assert_eq!(desk.answer(1, "yes")["status"], "ok");
        let id = desk.turn(0)["messageId"].clone();
        assert_eq!(desk.request(&forget(id))["status"], "ok");
        let words = "SELECT COUNT(*) FROM questions WHERE shown||exact LIKE '%uniquerefusedword%'";
        let words: i64 = desk.db().query_row(words, [], |r| r.get(0)).unwrap();
        assert_eq!(words, 0);
        work(vec![no(), yes()]);
        let turn = desk.turn(0);
        assert_eq!(turn["work"]["state"], "needs_permission", "{turn}");
        let address = &turn["work"]["questions"][0]["address"];
        assert_eq!(address, "https://b.example/2", "{turn}");
        assert_eq!(tools.ran(), Vec::<String>::new());
    }
}

// Use, U28: deleting the offering removes its enabled schedule before it is due.
#[test]
fn enabled_schedule_does_not_send_after_forgetting() {
    use sandy_core::ports::UnixMillis;
    use sandy_host::{local, store::Store};
    let desk = desk::Desk::new();
    let now = UnixMillis(1_800_000_000_000);
    desk.ask("Every morning", &[]);
    sandy_host::agent::run_until_idle(
        desk.workspace(),
        &prepared::Prepared::new([prepared::say("Turn it on")]),
        &desk::Bench::default(),
    );
    let turn = desk.turn(0);
    let store = Store::open(
        &desk.root().join("state/workspace.db"),
        now,
        Err(std::io::Error::other("unused")),
        Box::new(|_| {}),
    )
    .unwrap();
    let schedule = store
        .offer(
            turn["work"]["workId"].as_str().unwrap(),
            ("Good morning", "07:00", "daily"),
            local(now),
        )
        .unwrap();
    store.turn_on(&schedule, local(now)).unwrap();
    assert_eq!(
        desk.request(&forget(turn["messageId"].clone()))["status"],
        "ok"
    );
    assert!(store.schedules("general").unwrap().is_empty());
    store.due(UnixMillis(now.0 + 86_400_000)).unwrap();
    assert_eq!(desk.turns().len(), 0);
}

// Fault, U28: the clock was set back, and a message of a schedule that the person had
// deleted was sent again.
#[test]
fn a_deleted_message_of_the_clock_is_not_sent_twice() {
    use sandy_core::ports::UnixMillis;
    use sandy_host::{local, store::Store};
    let desk = desk::Desk::new();
    let now = UnixMillis(1_800_000_000_000);
    desk.ask("Every morning", &[]);
    let turn = desk.turn(0);
    let store = Store::open(
        &desk.root().join("state/workspace.db"),
        now,
        Err(std::io::Error::other("unused")),
        Box::new(|_| {}),
    )
    .unwrap();
    let work = turn["work"]["workId"].as_str().unwrap();
    let plan = ("Good morning", "07:00", "daily");
    let schedule = store.offer(work, plan, local(now)).unwrap();
    store.turn_on(&schedule, local(now)).unwrap();
    let tomorrow = UnixMillis(now.0 + 86_400_000);
    store.due(tomorrow).unwrap();
    assert_eq!(desk.turns().len(), 2);
    let sent = desk.turn(1)["messageId"].clone();
    assert_eq!(desk.request(&forget(sent))["status"], "ok");
    store.turn_off(&schedule).unwrap();
    store.turn_on(&schedule, local(now)).unwrap();
    store.due(tomorrow).unwrap();
    assert_eq!(desk.turns().len(), 1);
}

// Fault, U07 and U18: an older backup does not bring back what was deleted here.
#[test]
fn a_restored_backup_brings_nothing_deleted_back() {
    let mut desk = desk::Desk::new();
    let word = "uniqueforgetword";
    desk.ask(word, &[("given.txt", word.as_bytes())]);
    desk.ask("Another request", &[]);
    let brain = prepared::Prepared::new([
        prepared::call("k", "keep_way", way(word)),
        prepared::say(word),
        prepared::say("Other answer"),
    ]);
    sandy_host::agent::run_until_idle(desk.workspace(), &brain, &desk::Bench::default());
    keep(&desk, 0);
    let id = desk.turn(0)["messageId"].clone();
    let (root, elsewhere) = (desk.root(), tempfile::tempdir().unwrap());
    let backup = elsewhere.path().join("backup");
    let host = |args: &[&std::ffi::OsStr]| {
        let host = std::process::Command::new(env!("CARGO_BIN_EXE_sandy-host"))
            .args(args)
            .output()
            .unwrap();
        let reply: Value = serde_json::from_slice(&host.stdout).unwrap();
        assert_eq!(reply["status"], "ok", "{reply}");
        reply
    };
    let word_of = |text: &'static str| std::ffi::OsStr::new(text);
    let (workspace, to) = (word_of("--workspace"), backup.as_os_str());
    host(&[
        word_of("backup"),
        workspace,
        root.as_os_str(),
        word_of("--to"),
        to,
    ]);
    assert_eq!(desk.request(&forget(id))["status"], "ok");
    desk.close();
    let keep = elsewhere.path().join("keep");
    let back = host(&[
        word_of("restore"),
        workspace,
        root.as_os_str(),
        word_of("--from"),
        to,
        word_of("--keep-as"),
        keep.as_os_str(),
    ]);
    assert_eq!((&back["messages"], &back["files"]), (&json!(1), &json!(0)));
    assert_no_bytes(&root.join("state"), word.as_bytes());
    let clock = desk::TestClock(std::sync::Arc::new(1_000_000.into()));
    drop(sandy_host::workspace::open_workspace(&root, clock).unwrap());
    assert_no_bytes(&root, word.as_bytes());
    // The app did not know that it had arrived, and sends it again.
    desk.reopen();
    let signed_in = "UPDATE workspace SET authority_generation='1'";
    desk.db().execute(signed_in, []).unwrap();
    let mut again = desk::message(1, word, &[("given.txt", word.as_bytes())]);
    again["commandId"] = "another".into();
    assert_eq!(desk.request(&again)["code"], "conflict");
    desk.close();
    // The list is still there when a page of the chat is damaged.
    let database = root.join("state/workspace.db");
    let damage =
        "PRAGMA writable_schema=ON; UPDATE sqlite_schema SET sql=sql||' ' WHERE name='pictures';";
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch(damage)
        .unwrap();
    let from = [workspace, root.as_os_str(), word_of("--from"), to];
    let back = host(&[&[word_of("restore")], &from[..]].concat());
    assert_eq!(
        (&back["messages"], back["set_aside"].is_string()),
        (&json!(1), true),
        "{back}"
    );
    let other = elsewhere.path().join("other");
    host(&[
        word_of("restore"),
        workspace,
        other.as_os_str(),
        word_of("--from"),
        to,
    ]);
    let count = |root: &std::path::Path, table: &str| {
        let db = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
        let sql = format!("SELECT COUNT(*) FROM {table}");
        db.query_row(&sql, [], |r| r.get::<_, i64>(0)).unwrap()
    };
    assert_eq!(
        (count(&root, "messages"), count(&root, "forgotten")),
        (1, 1)
    );
    assert_eq!(count(&other, "messages"), 2);
    // What the person had kept from it goes with it, and only there.
    assert_eq!((count(&root, "ways"), count(&other, "ways")), (0, 1));
}
