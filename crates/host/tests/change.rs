//! The next sentence about a list that already exists.
use sandy_core::ports::{Clock, IdSource, UnixMillis, Worker};
use sandy_core::protocol::Query;
use sandy_host::scripted::Scripted;
use sandy_host::work_loop::{read_next, run, step};
use sandy_host::workspace::{Workspace, open_workspace_with_hook};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[path = "common/fake_worker.rs"]
#[allow(dead_code)]
mod fake_worker;
#[path = "common/upload.rs"]
#[allow(dead_code)]
mod upload;
use fake_worker::FakeWorker;
use upload::{message, put};

const BAKERY: &[u8] = include_bytes!("../../../tests/fixtures/menu/bakery.csv");
const EXPENSES: &[u8] = b"item,price (Rp)\nelectricity,350000\ninternet,275000\nwater,90000\n";
const CAKES: &[u8] = b"product,price (Rp)\nbrownies,28000\ncheesecake,60000\n";

struct At;
impl Clock for At {
    fn now(&self) -> UnixMillis {
        UnixMillis(1_798_000_000_000)
    }
}
struct Ids;
impl IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let next = NEXT.fetch_add(1, Ordering::SeqCst);
        Ok(format!("{prefix}{}_{next}", std::process::id()))
    }
}
fn open(root: &Path, stop_at: Option<String>) -> Workspace {
    open_workspace_with_hook(root, At, Ids, move |hit| {
        if stop_at.as_deref() == Some(hit) {
            std::process::abort();
        }
    })
    .unwrap()
}
struct Desk {
    temp: tempfile::TempDir,
    workspace: Workspace,
}
impl Desk {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let workspace = open(temp.path(), None);
        Self { temp, workspace }
    }
    fn reopen(self) -> Self {
        let Self { temp, workspace } = self;
        drop(workspace);
        let workspace = open(temp.path(), None);
        Self { temp, workspace }
    }
    fn send(&self, request: &Value) -> Value {
        send(&self.workspace, request)
    }
    /// Attaches `file` under the name `item` and asks for `text`. Returns the
    /// message id.
    fn start(&self, item: &str, file: &[u8], text: &str) -> String {
        let reply = self.send(&put(item, file, 0, file.len()));
        assert_eq!(reply["input"]["state"], "available", "{reply}");
        id_of(&self.send(&message(item, text, Some((item, file)))))
    }
    fn say(&self, command: &str, text: &str) -> String {
        id_of(&self.send(&message(command, text, None)))
    }
    fn reply_to(&self, command: &str, text: &str, to: &str) -> String {
        let mut request = message(command, text, None);
        request["replyTo"] = to.into();
        id_of(&self.send(&request))
    }
    fn about(&self, command: &str, text: &str, result: &Value) -> String {
        let mut request = message(command, text, None);
        request["parts"].as_array_mut().unwrap().push(json!({"kind":"reference","target":"result","id":result["resultId"],"version":result["version"]}));
        id_of(&self.send(&request))
    }
    fn queue(&self, command: &str, text: &str) -> String {
        let work = self.view()["work"][0].clone();
        let mut request = message(command, text, None);
        request["timing"] = json!({"kind":"queue_next","targetWorkId":work["workId"],"targetRevision":work["revision"]});
        id_of(&self.send(&request))
    }
    fn control(&self, command: &str, work: usize, control: &str) {
        let work = self.view()["work"][work].clone();
        let reply = self.send(&json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":command,"authorityGeneration":"1","workId":work["workId"],"expectedRevision":work["revision"],"control":control}));
        assert_eq!(reply["status"], "ok", "{reply}");
    }
    fn run(&self) {
        let mut steps = 0;
        while step(&self.workspace, &Scripted, &Scripted).unwrap() {
            steps += 1;
            assert!(steps < 40, "the loop keeps reporting progress");
        }
    }
    fn view(&self) -> Value {
        view(&self.workspace)
    }
    fn results(&self) -> Vec<Value> {
        self.view()["results"].as_array().unwrap().clone()
    }
    fn result(&self, id: &Value, version: &str) -> Value {
        self.send(&json!({"protocol":{"major":1,"minor":0},"operation":"OpenResult","resultId":id,"version":version}))["result"].clone()
    }
    /// The last answer Sandy gave to this message.
    fn answer(&self, message: &str) -> Value {
        self.view()["replies"]
            .as_array()
            .and_then(|replies| replies.iter().find(|r| r["messageId"] == message).cloned())
            .unwrap_or_default()
    }
    fn number(&self, sql: &str) -> i64 {
        number(self.temp.path(), sql)
    }
    /// The versions and corrections stored so far.
    fn made(&self) -> (i64, i64) {
        (
            self.number("SELECT count(*) FROM results"),
            self.number("SELECT count(*) FROM directions WHERE json_extract(body,'$.messageId') IS NOT NULL"),
        )
    }
}
fn send(workspace: &Workspace, request: &Value) -> Value {
    let session = workspace.local_session().unwrap();
    serde_json::to_value(workspace.submit(&session, &serde_json::to_vec(request).unwrap())).unwrap()
}
fn view(workspace: &Workspace) -> Value {
    let query = Query::GetOverview {
        view_ref: "general".into(),
    };
    let session = workspace.local_session().unwrap();
    serde_json::to_value(workspace.query(&session, query)).unwrap()["view"].clone()
}
fn id_of(reply: &Value) -> String {
    reply["receipt"]["message"]["messageId"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .into()
}
fn db(root: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(root.join("state/workspace.db")).unwrap()
}
fn number(root: &Path, sql: &str) -> i64 {
    db(root).query_row(sql, [], |r| r.get(0)).unwrap()
}
fn changes(card: &Value) -> Vec<(String, String)> {
    card["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["name"].as_str().unwrap().into(),
                c["after"].as_str().unwrap().into(),
            )
        })
        .collect()
}
fn one(name: &str, after: &str) -> Vec<(String, String)> {
    vec![(name.into(), after.into())]
}

/// One finished bakery list.
fn bakery() -> (Desk, String) {
    let desk = Desk::new();
    let first = desk.start("bakery", BAKERY, "Change banana bread to 48,000");
    desk.run();
    (desk, first)
}

#[test]
fn a_second_sentence_makes_the_next_version() {
    let (desk, first) = bakery();
    let card = desk.results().remove(0);
    assert_eq!(card["messageId"], first.as_str());
    let second = desk.say("second", "Change brownies to 32,000");
    desk.run();
    assert_eq!(desk.answer(&second), Value::Null);
    let next = desk.results().remove(0);
    assert_eq!(next["resultId"], card["resultId"], "{next}");
    assert_eq!(next["version"], "2", "{next}");
    assert_eq!(changes(&next), one("brownies", "Rp32.000"));
    assert_eq!(next["messageId"], second.as_str());
    let desk = desk.reopen();
    desk.run();
    for (version, message) in [("1", &first), ("2", &second)] {
        let opened = desk.result(&card["resultId"], version);
        assert_eq!(opened["messageId"], message.as_str(), "{opened}");
    }
    assert_eq!(desk.made(), (2, 1));
    assert_eq!(desk.number("SELECT count(*) FROM work"), 1);
}

#[test]
fn a_reply_then_a_reference_then_the_named_item_choose_the_list() {
    let desk = Desk::new();
    let bakery = desk.start("bakery", BAKERY, "Change banana bread to 48,000");
    let expenses = desk.start("expenses", EXPENSES, "Change water to 95,000");
    desk.run();
    let cards = desk.results();
    let (bread, bills) = (&cards[0]["resultId"], &cards[1]["resultId"]);
    let card = |id: &Value| {
        let found = desk.results().into_iter().find(|c| &c["resultId"] == id);
        found.unwrap()
    };
    // The list each sentence must move.
    let moved = |id: &Value, message: &str| {
        desk.run();
        assert_eq!(card(id)["messageId"], message, "{}", desk.view());
    };
    let named = desk.say("named", "Change internet to 300,000");
    moved(bills, &named);
    let replied = desk.reply_to("replied", "Change banana bread to 49,000", &bakery);
    moved(bread, &replied);
    let again = desk.reply_to("again", "Change brownies to 33,000", &replied);
    moved(bread, &again);
    // A reply wins over the item another list carries.
    desk.reply_to("wrong", "Change internet to 1,000", &bakery);
    desk.run();
    assert_eq!(
        desk.view()["questions"][0]["detail"]["code"],
        "missing_product"
    );
    assert_eq!(desk.view()["questions"][0]["messageId"], bakery.as_str());
    // A sentence that names nothing goes to the only list with an open question.
    let answer = desk.say("answer", "Keep the list unchanged");
    moved(bread, &answer);
    assert_eq!(desk.view()["questions"], json!([]));
    let referred = desk.about("referred", "Change water to 97,000", &card(bills));
    moved(bills, &referred);
    let replied = desk.reply_to("to-expenses", "Change water to 98,000", &expenses);
    moved(bills, &replied);
}

#[test]
fn two_possible_lists_are_asked_not_guessed() {
    let desk = Desk::new();
    desk.start("bakery", BAKERY, "Change banana bread to 48,000");
    desk.start("cakes", CAKES, "Change cheesecake to 65,000");
    desk.run();
    let cards = desk.results();
    let asked = desk.say("asked", "Change brownies to 32,000");
    desk.run();
    let choice = |i: usize, title: &str, name: &str| json!({"resultId":cards[i]["resultId"],"version":"1","title":title,"name":name});
    assert_eq!(
        desk.answer(&asked),
        json!({"messageId":asked,"code":"which_file","choices":[choice(1,"Cakes","cakes.csv"),choice(0,"Bakery","bakery.csv")],"scripted":true})
    );
    assert_eq!(desk.made(), (2, 0));
    let chosen = desk.about("chosen", "Change brownies to 32,000", &cards[1]);
    desk.run();
    assert_eq!(desk.made(), (3, 1));
    let card = desk.results()[1].clone();
    assert_eq!(card["version"], "2", "{card}");
    assert_eq!(card["messageId"], chosen.as_str());
    assert_eq!(changes(&card), one("brownies", "Rp32.000"));
}

// Use: next week's list is sent under the same file name, and the older one is
// changed once more. The app labels the first choice as the newest file.
#[test]
fn a_change_to_an_older_list_does_not_make_it_the_newest_choice() {
    let desk = Desk::new();
    desk.start("last-week", BAKERY, "Change banana bread to 48,000");
    desk.start("this-week", CAKES, "Change cheesecake to 65,000");
    desk.run();
    let cards = desk.results();
    desk.about("older", "Change banana bread to 49,000", &cards[0]);
    desk.run();
    assert_eq!(desk.made(), (3, 1));
    let asked = desk.say("asked", "Change brownies to 32,000");
    desk.run();
    let offered: Vec<_> = desk.answer(&asked)["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|choice| choice["resultId"].clone())
        .collect();
    assert_eq!(
        offered,
        [cards[1]["resultId"].clone(), cards[0]["resultId"].clone()]
    );
}

#[test]
fn a_sentence_that_is_no_change_leaves_the_list_alone() {
    let (desk, _) = bakery();
    let before = desk.view()["work"].clone();
    for (command, text) in [
        ("whatif", "What if brownies cost 40,000?"),
        ("cheaper", "Make brownies cheaper"),
        ("unfinished", "Change brownies"),
    ] {
        let message = desk.say(command, text);
        desk.run();
        assert_eq!(desk.answer(&message)["code"], "cannot_do_yet", "{text}");
    }
    assert_eq!(desk.made(), (1, 0));
    let after = desk.view()["work"].clone();
    for field in ["state", "revision"] {
        assert_eq!(after[0][field], before[0][field]);
    }
}

#[test]
fn a_stopped_list_is_never_woken_by_a_sentence() {
    let (desk, first) = bakery();
    let card = desk.results().remove(0);
    desk.say("second", "Change brownies to 32,000");
    assert!(read_next(&desk.workspace, &Scripted).unwrap());
    // The list is changing, so this follow-up is held until the person sends it.
    desk.queue("queued", "Change brownies to 31,000");
    desk.control("stop", 0, "stop");
    let stored = desk.made();
    let plain = desk.say("plain", "Change banana bread to 50,000");
    let replied = desk.reply_to("replied", "Change banana bread to 50,000", &first);
    let referred = desk.about("referred", "Change banana bread to 50,000", &card);
    desk.run();
    assert_eq!(desk.answer(&plain)["code"], "needs_file");
    for message in [&replied, &referred] {
        assert_eq!(
            desk.answer(message),
            json!({"messageId":message,"code":"list_stopped","scripted":true})
        );
    }
    let entry = desk.view()["queue"][0].clone();
    let sent = desk.send(&json!({"protocol":{"major":1,"minor":0},"operation":"EditQueued","commandId":"now","authorityGeneration":"1","queueEntryId":entry["queueEntryId"],"expectedRevision":entry["revision"],"change":{"kind":"send_now"}}));
    assert_eq!(sent["status"], "ok", "{sent}");
    desk.run();
    let queued = entry["messageId"].as_str().unwrap();
    assert_eq!(desk.answer(queued)["code"], "list_stopped");
    assert_eq!(desk.made(), stored);
    assert_eq!(desk.view()["work"][0]["state"], "stopped");
}

#[test]
fn a_paused_list_keeps_the_correction_until_resumed() {
    let (desk, _) = bakery();
    desk.say("second", "Change brownies to 32,000");
    assert!(read_next(&desk.workspace, &Scripted).unwrap());
    desk.control("pause", 0, "pause");
    desk.say("third", "Change banana bread to 49,000");
    desk.run();
    assert_eq!(desk.view()["work"][0]["state"], "paused");
    assert_eq!(desk.made(), (1, 2));
    desk.control("resume", 0, "resume");
    desk.run();
    assert_eq!(desk.made(), (2, 2));
}

#[test]
fn a_correction_while_running_wins_over_the_late_answer() {
    let desk = Desk::new();
    desk.start("bakery", BAKERY, "Change banana bread to 48,000");
    let second = std::cell::RefCell::new(String::new());
    let worker = FakeWorker::new();
    let (workspace, sent) = (&desk.workspace, &second);
    worker.push(move |_| {
        *sent.borrow_mut() = id_of(&send(
            workspace,
            &message("second", "Change brownies to 32,000", None),
        ));
        assert!(read_next(workspace, &Scripted).unwrap());
        None
    });
    let mut steps = 0;
    while step(&desk.workspace, &Scripted, &worker).unwrap() {
        steps += 1;
        assert!(steps < 20);
    }
    assert_eq!(worker.runs.get(), 2);
    assert_eq!(desk.made(), (1, 1));
    let card = desk.results().remove(0);
    assert_eq!(card["messageId"], second.borrow().as_str());
    assert_eq!(
        changes(&card),
        [("banana bread", "Rp48.000"), ("brownies", "Rp32.000")]
            .map(|(a, b)| (a.to_string(), b.to_string()))
    );
}

/// Holds the first run until a correction has been stored.
struct Slow<'a> {
    root: &'a Path,
    started: std::sync::atomic::AtomicBool,
}
impl Worker for Slow<'_> {
    fn run(
        &self,
        assignment: &sandy_core::ports::Assignment,
        cancellation: &dyn sandy_core::ports::Cancellation,
    ) -> sandy_core::ports::WorkerReply {
        if !self.started.swap(true, Ordering::SeqCst) {
            until(|| cancellation.cancelled());
        }
        Scripted.run(assignment, cancellation)
    }
}
fn until(mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < end, "timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_running_host_reads_a_correction_during_the_run() {
    let desk = Desk::new();
    desk.start("bakery", BAKERY, "Change banana bread to 48,000");
    let slow = Slow {
        root: desk.temp.path(),
        started: false.into(),
    };
    std::thread::scope(|scope| {
        let host = scope.spawn(|| run(&desk.workspace, &Scripted, &slow));
        // Closes the workspace even when an assertion fails.
        let _close = Close(&desk.workspace);
        until(|| slow.started.load(Ordering::SeqCst));
        desk.say("second", "Change brownies to 32,000");
        until(|| number(slow.root, "SELECT count(*) FROM results") == 1);
        assert_eq!(desk.made(), (1, 1));
        desk.workspace.close();
        host.join().unwrap();
    });
}
struct Close<'a>(&'a Workspace);
impl Drop for Close<'_> {
    fn drop(&mut self) {
        self.0.close();
    }
}

fn queued() -> Desk {
    let desk = Desk::new();
    desk.start("bakery", BAKERY, "Change banana bread to 48,000");
    assert!(read_next(&desk.workspace, &Scripted).unwrap());
    for (command, amount) in [("one", "31,000"), ("two", "32,000"), ("three", "33,000")] {
        desk.queue(command, &format!("Change brownies to {amount}"));
    }
    desk
}

#[test]
fn follow_ups_run_in_order_and_once() {
    let desk = queued();
    let mut steps = 0;
    while desk.number("SELECT count(*) FROM results") < 3 {
        assert!(step(&desk.workspace, &Scripted, &Scripted).unwrap());
        steps += 1;
        assert!(steps < 20);
    }
    let desk = desk.reopen();
    desk.run();
    assert_eq!(desk.made(), (4, 3));
    let id = desk.results()[0]["resultId"].clone();
    for (version, amount) in [("2", "Rp31.000"), ("3", "Rp32.000"), ("4", "Rp33.000")] {
        let card = desk.result(&id, version);
        assert_eq!(changes(&card), one("brownies", amount), "{version}");
    }
    assert_eq!(
        desk.number("SELECT count(*) FROM work WHERE state!='finished'"),
        0
    );
}

#[test]
fn a_new_sentence_still_holds_older_follow_ups() {
    let desk = queued();
    desk.say("new", "Change cinnamon roll to 30,000");
    desk.run();
    assert_eq!(desk.made(), (1, 1));
    let queue = desk.view()["queue"].clone();
    let states: Vec<_> = queue
        .as_array()
        .unwrap()
        .iter()
        .map(|q| &q["state"])
        .collect();
    assert_eq!(states, ["held", "held", "held"]);
}

#[test]
fn a_correction_is_applied_once_after_a_crash() {
    let request = message("second", "Change brownies to 32,000", None);
    if let Ok(root) = std::env::var("SANDY_CHANGE_CRASH_ROOT") {
        let point = std::env::var("SANDY_CHANGE_CRASH_POINT").unwrap();
        let workspace = open(Path::new(&root), Some(point));
        send(&workspace, &request);
        while step(&workspace, &Scripted, &Scripted).unwrap() {}
        panic!("crash point was not reached");
    }
    for point in ["before_reading_commit", "before_publish_commit"] {
        let (Desk { temp, workspace }, _) = bakery();
        drop(workspace);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_correction_is_applied_once_after_a_crash"])
            .env("SANDY_CHANGE_CRASH_ROOT", temp.path())
            .env("SANDY_CHANGE_CRASH_POINT", point)
            .status()
            .unwrap();
        assert!(!status.success(), "{point}");
        assert_eq!(number(temp.path(), "SELECT count(*) FROM results"), 1);
        let workspace = open(temp.path(), None);
        let desk = Desk { temp, workspace };
        assert_eq!(desk.send(&request)["status"], "ok", "{point}");
        desk.run();
        assert_eq!(desk.made(), (2, 1), "{point}");
        assert_eq!(desk.results()[0]["version"], "2", "{point}");
    }
}

#[test]
fn a_sentence_in_another_channel_never_reaches_this_list() {
    let (desk, first) = bakery();
    db(desk.temp.path())
        .execute(
            "INSERT INTO channels SELECT 'store',id,'Store' FROM workspace",
            [],
        )
        .unwrap();
    let mut request = message("elsewhere", "Change banana bread to 50,000", None);
    request["channelId"] = "store".into();
    let sent = id_of(&desk.send(&request));
    desk.run();
    let replies: String = db(desk.temp.path())
        .query_row(
            "SELECT body FROM replies WHERE message_id=?1",
            [&sent],
            |r| r.get(0),
        )
        .unwrap();
    assert!(replies.contains("needs_file"), "{replies}");
    assert_eq!(desk.made(), (1, 0), "{first}");
}

#[test]
fn choice_fixture_matches_the_host() {
    let desk = Desk::new();
    let first = desk.start("bakery", BAKERY, "Change banana bread to 48,000");
    desk.start("cakes", CAKES, "Change cheesecake to 65,000");
    desk.run();
    let asked = desk.say("asked", "Change brownies to 32,000");
    desk.run();
    desk.reply_to("running", "Change brownies to 32,000", &first);
    assert!(read_next(&desk.workspace, &Scripted).unwrap());
    desk.control("stop", 0, "stop");
    let stopped = desk.reply_to("stopped", "Change brownies to 33,000", &first);
    desk.run();
    let mut replies = desk.view()["replies"].clone();
    for reply in replies.as_array_mut().unwrap() {
        let name = if reply["messageId"] == asked.as_str() {
            "which-file"
        } else {
            assert_eq!(reply["messageId"], stopped.as_str());
            "stopped"
        };
        reply["messageId"] = name.into();
        if let Some(choices) = reply.get_mut("choices").and_then(Value::as_array_mut) {
            for (i, choice) in choices.iter_mut().enumerate() {
                choice["resultId"] = format!("res_{}", i + 1).into();
            }
        }
    }
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/reply-overview.json"
    ))
    .unwrap();
    assert_eq!(replies, fixture[1]["reply"]["view"]["replies"]);
}

// Use: the words are not understood the first time, and the person presses
// what Sandy offers instead.
#[test]
fn a_list_asked_for_without_a_file_uses_the_file_sent_last() {
    let desk = Desk::new();
    let warung = b"menu,harga (Rp)\nnasi goreng,18000\nes teh,5000\n";
    let unknown = desk.start("warung", warung, "bikin bagus buat dipajang di toko");
    desk.run();
    let answer = desk.answer(&unknown);
    assert_eq!(answer["code"], "cannot_do_yet", "{answer}");
    assert_eq!(answer["can"], json!(["list_from_file"]), "{answer}");
    assert_eq!(answer["name"], "warung.csv", "{answer}");

    desk.say("second", "Buat PDF dari warung.csv");
    desk.run();
    let card = desk.results()[0].clone();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["source"]["name"], "warung.csv", "{card}");
    assert_eq!(card["title"], "Warung", "{card}");

    // With a list, one real change of it is offered, and it works.
    let unknown = desk.say("third", "warnanya kurang cerah");
    desk.run();
    let answer = desk.answer(&unknown);
    assert_eq!(answer["can"], json!(["change_amount"]), "{answer}");
    assert_eq!(
        (&answer["name"], &answer["amount"]),
        (&json!("nasi goreng"), &json!("Rp19.000")),
        "{answer}"
    );
    desk.say("fourth", "Ubah nasi goreng jadi Rp19.000");
    desk.run();
    assert_eq!(desk.results()[0]["changes"][0]["after"], "Rp19.000");

    // Asking for the file's list again keeps what was changed.
    desk.say("fifth", "buatkan pdf menu");
    desk.run();
    let card = desk.results()[0].clone();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(desk.results().len(), 1, "{card}");
    let kept = desk.number(
        "SELECT count(*) FROM results WHERE status!='historical' AND facts LIKE '%19.000%'",
    );
    assert_eq!(kept, 1);
}

// Use: a first word to Sandy that is about no file at all.
#[test]
fn with_no_file_ever_sent_nothing_is_offered() {
    let desk = Desk::new();
    let weather = desk.say("first", "What is the weather tomorrow?");
    let list = desk.say("second", "buatkan pdf menu");
    desk.run();
    assert_eq!(desk.answer(&weather)["can"], json!([]));
    assert_eq!(desk.answer(&list)["code"], "needs_file");
}

// Use: a price list is made, and then its sum is asked for.
#[test]
fn a_sum_that_cannot_be_added_to_a_list_is_not_reported_as_done() {
    let desk = Desk::new();
    desk.start(
        "warung",
        b"menu,harga (Rp)\nes teh,5000\n",
        "buatkan pdf menu",
    );
    desk.run();
    let message = desk.say("second", "jumlahkan");
    desk.run();
    assert_eq!(desk.answer(&message)["code"], "cannot_do_yet");
    assert_eq!(desk.made(), (1, 0));
}

const WARUNG: &[u8] = b"menu,harga (Rp)\nes teh,5000\nsoto,12000\n";

// Use: the menu is asked for once more, with and without a question waiting.
#[test]
fn asking_for_the_same_menu_again_changes_nothing() {
    let desk = Desk::new();
    desk.start("warung", WARUNG, "buatkan pdf menu");
    desk.run();
    let again = desk.say("again", "buatkan pdf menu");
    desk.run();
    assert_eq!(desk.answer(&again)["code"], "already_made");
    assert_eq!(desk.answer(&again)["name"], "warung.csv");
    assert_eq!(desk.made(), (1, 0));

    desk.say("missing", "bakso jadi 4rb");
    desk.run();
    let asked = desk.view()["questions"].clone();
    assert_eq!(asked.as_array().map(Vec::len), Some(1), "{asked}");
    let meanwhile = desk.say("meanwhile", "buatkan pdf menu");
    desk.run();
    assert_eq!(desk.answer(&meanwhile)["code"], "still_asking");
    assert_eq!(desk.view()["questions"], asked);
    assert_eq!(desk.made(), (1, 1));
}

// Use: words Sandy does not know, written after a file was sent.
#[test]
fn a_file_that_was_sent_is_not_asked_for_again() {
    let wrong: &[u8] = b"menu,harga (Rp)\nes teh,5000\nTotal,9000\n";
    for (file, first) in [
        (wrong, "buatkan pdf menu"),
        (b"catatan tanpa harga" as &[u8], "halo kak"),
    ] {
        let desk = Desk::new();
        desk.start("warung", file, first);
        desk.run();
        let unknown = desk.say("unknown", "yang paling murah ya kak");
        desk.run();
        let answer = desk.answer(&unknown);
        assert_eq!(answer["can"], json!([]), "{first} {answer}");
        assert_eq!(answer["name"], "warung.csv", "{first} {answer}");
    }

    let desk = Desk::new();
    desk.start("warung", WARUNG, "buatkan pdf menu");
    desk.run();
    desk.say("missing", "bakso jadi 4rb");
    desk.run();
    let unknown = desk.say("unknown", "yang paling murah ya kak");
    desk.run();
    assert_eq!(desk.answer(&unknown)["name"], "warung.csv");
}
