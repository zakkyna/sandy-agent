//! Two prepared services in a real workspace, with no account or network.
use crate::desk;
#[path = "prepared.rs"]
mod prepared;
use crate::agent::run_until_idle;
use desk::{Bench, Desk, message};
use prepared::{Prepared, call, say};
use sandy_core::agent::{Brain, Entry, Step, ToolSpec, Trouble, Usage};
use sandy_core::ports::Cancellation;
use sandy_core::protocol_chat::BrainMaker::{Chatgpt, Openrouter};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const DRAFT: &str = "Two plus two is five.";
const FINAL: &str = "Two plus two is four.";
const NOTE: &str = r#"{"excerpt":"five","comment":"Two pairs make four."}"#;

type Hook = Box<dyn Fn(&dyn Cancellation) + Send + Sync>;
struct Service {
    prepared: Prepared,
    tools: Mutex<Vec<usize>>,
    hook: Option<Hook>,
}
impl Service {
    fn new(steps: impl IntoIterator<Item = Result<Step, Trouble>>) -> Self {
        Self {
            prepared: Prepared::new(steps),
            tools: Mutex::default(),
            hook: None,
        }
    }
    fn packet(&self, index: usize) -> Value {
        let shown = self.prepared.shown.lock().unwrap();
        let [Entry::Person { text, files }] = shown[index].as_slice() else {
            panic!("Only the current text belongs here");
        };
        assert!(files.is_empty());
        assert_eq!(self.tools.lock().unwrap()[index], 0);
        serde_json::from_str(text).unwrap()
    }
}
impl Brain for Service {
    fn next(
        &self,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        self.tools.lock().unwrap().push(tools.len());
        if tools.is_empty()
            && let Some(hook) = &self.hook
        {
            hook(stop);
        }
        self.prepared.next(rules, talk, tools, stop)
    }
    fn ready(&self) -> bool {
        true
    }
}
// Prepared answers do not imply a billing agreement. Supply the simulated
// agreement explicitly, including after a restart and a restore.
fn included_plan(path: &std::path::Path, clock: desk::TestClock) -> crate::workspace::Workspace {
    use crate::brains::{Connection, Simulation};
    crate::workspace::open_workspace_with_brain(path, clock, &|folder, changed| {
        Connection::simulated(
            folder,
            Simulation::IncludedPlan,
            "http://127.0.0.1:1",
            changed,
        )
    })
    .unwrap()
}

// Misuse, U13: the primary service is ready, but no second service has
// confirmed that it will refrain from charging extra.
#[test]
fn review_does_not_reintroduce_an_unavailable_plan() {
    let desk = Desk::new();
    desk.workspace()
        .brain()
        .prepare(Openrouter, Arc::new(Service::new([])));
    let chat = desk.chat();
    assert!(chat["brain"]["ways"].get("chatgpt").is_none());
    assert!(
        chat.get("review").is_none(),
        "do not invite a sign-in that cannot work"
    );
    let mut request = control(&desk, "sign_in");
    request["with"] = "chatgpt".into();
    request["seen"] = "outdated".into();
    assert_eq!(desk.request(&request)["code"], "unavailable");
}

fn attach(desk: &Desk, first: Arc<Service>, second: Arc<Service>) {
    desk.workspace().brain().prepare(Chatgpt, first);
    desk.workspace().reviewer.prepare(Openrouter, second);
}
fn run(desk: &Desk) {
    let ws = desk.workspace();
    run_until_idle(ws, ws.brain(), &Bench::default());
}
fn control(desk: &Desk, action: &str) -> Value {
    json!({"operation":"ControlReview","protocol":{"major":1,"minor":0},"authorityGeneration":"1",
        "seen":desk.chat()["review"]["revision"],"control":action})
}
fn set(desk: &Desk, action: &str) {
    let reply = desk.request(&control(desk, action));
    assert_eq!(reply["status"], "ok", "{reply}");
    assert_eq!(reply["chat"]["review"]["automatic"], action == "automatic");
}
fn once(desk: &Desk, id: u64) -> Value {
    let mut ask = message(id, "Add two and two.", &[]);
    ask["review"] = json!({"mode":"once","seen":desk.chat()["review"]["revision"]});
    ask
}
fn write_file() -> Result<Step, Trouble> {
    call(
        "one",
        "write_file",
        json!({"name":"answer.txt","text":"Separate file contents."}),
    )
}

// Owner, U13: only the request and the actual answer reach the second service.
#[test]
fn reads_the_answer_and_revises_once_without_any_tools_or_file_contents() {
    let desk = Desk::with_open(included_plan);
    let lead = Arc::new(Service::new([
        say("Older answer."),
        write_file(),
        say(DRAFT),
        say(FINAL),
    ]));
    let mut note = say(NOTE).unwrap();
    note.keep = Some("Private state of the reviewer.".into());
    note.used = Usage {
        input: 45,
        output: 6,
    };
    let second = Arc::new(Service::new([Ok(note)]));
    attach(&desk, lead.clone(), second.clone());
    assert_eq!(desk.chat()["review"]["automatic"], false);
    set(&desk, "automatic");
    desk.ask("Earlier private request.", &[]);
    run(&desk);
    assert!(desk.turn(0)["reply"].get("review").is_none());
    desk.ask(
        "Add two and two.",
        &[("personal.txt", b"Private source material.")],
    );
    run(&desk);
    let reply = &desk.turn(1)["reply"];
    assert_eq!(reply["text"], FINAL, "{reply}");
    assert_eq!(
        reply["review"],
        json!({"with":"openrouter","status":"revised"})
    );
    assert_eq!(
        desk.file_bytes(&reply["files"][0]),
        b"Separate file contents."
    );
    let mut data = json!({"request":"Add two and two.","draft":DRAFT});
    assert_eq!(second.packet(0), data);
    data["critique"] = serde_json::from_str(NOTE).unwrap();
    assert_eq!(lead.packet(3), data);
    let counts: (i64,i64,i64) = desk.db().query_row(
        "SELECT used_input,used_output,(SELECT count(*) FROM steps WHERE say LIKE '%Two pairs%') FROM reviews", [],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(counts, (45, 6, 0));
}

// Owner, U13: one explicit opinion leaves sharing off and a replay uses no quota.
#[test]
fn overrides_are_for_one_message_only() {
    let desk = Desk::with_open(included_plan);
    let lead = Arc::new(Service::new([
        say(DRAFT),
        say(DRAFT),
        write_file(),
        say("Single."),
        write_file(),
        say("Quick."),
    ]));
    let second = Arc::new(Service::new([say(NOTE)]));
    attach(&desk, lead, second);
    let one = once(&desk, 1);
    let receipt = desk.request(&one);
    run(&desk);
    assert_eq!(desk.turn(0)["reply"]["review"]["status"], "unchanged");
    assert_eq!(desk.chat()["review"]["automatic"], false);
    set(&desk, "automatic");
    assert_eq!(desk.request(&one), receipt);
    let mut single = message(2, "Make a file.", &[]);
    single["review"] = json!({"mode":"single"});
    assert_eq!(desk.request(&single)["status"], "ok");
    let mut quick = message(3, "Make a file quickly.", &[]);
    quick["pace"] = "quick".into();
    assert_eq!(desk.request(&quick)["status"], "ok");
    run(&desk);
    for i in [1, 2] {
        assert!(desk.turn(i)["reply"].get("review").is_none());
    }
    assert_eq!(desk.chat()["review"]["automatic"], true);
}

// Misuse: a same-service alias, account change or stale choice grants nothing.
#[test]
fn two_connections_do_not_grant_sharing_by_themselves() {
    let desk = Desk::with_open(included_plan);
    let empty = Arc::new(Service::new([]));
    desk.workspace().brain().prepare(Chatgpt, empty.clone());
    let mut same = control(&desk, "sign_in");
    same["with"] = "chatgpt".into();
    assert_eq!(desk.request(&same)["code"], "unavailable");
    desk.workspace().reviewer.prepare(Chatgpt, empty.clone());
    assert_eq!(
        desk.request(&control(&desk, "automatic"))["code"],
        "unavailable"
    );
    assert_eq!(desk.request(&once(&desk, 1))["code"], "unavailable");
    desk.workspace().reviewer.prepare(Openrouter, empty.clone());
    let old = control(&desk, "automatic");
    let one = once(&desk, 2);
    set(&desk, "automatic");
    set(&desk, "off");
    assert_eq!(desk.request(&old)["code"], "conflict");
    assert_eq!(desk.request(&one)["code"], "conflict");
    assert!(desk.turns().is_empty());
    set(&desk, "automatic");
    set(&desk, "sign_out");
    desk.workspace().reviewer.prepare(Openrouter, empty.clone());
    assert_eq!(desk.chat()["review"]["automatic"], false);
    set(&desk, "automatic");
    let leave = json!({"operation":"ControlBrain","protocol":{"major":1,"minor":0},"authorityGeneration":"1","control":"sign_out"});
    assert_eq!(desk.request(&leave)["status"], "ok");
    desk.workspace().brain().prepare(Chatgpt, empty);
    assert_eq!(desk.chat()["review"]["automatic"], false);
}

// Misuse: routing back to the same reader through a gateway is not independent.
#[test]
fn a_hidden_reader_or_an_alias_cannot_review() {
    static ALIAS: &[crate::brains::FreeModel] = &[crate::brains::FreeModel {
        model: "example:free",
        company: "OpenAI",
        slug: "openai",
        pictures: false,
        days_kept: 0,
        trains: false,
    }];
    let desk = Desk::with_open(included_plan);
    attach(
        &desk,
        Arc::new(Service::new([say(DRAFT)])),
        Arc::new(Service::new([])),
    );
    set(&desk, "automatic");
    assert_eq!(desk.request(&once(&desk, 1))["status"], "ok");
    desk.workspace().reviewer.use_models(ALIAS);
    assert_eq!(desk.chat()["review"]["automatic"], false);
    run(&desk);
    assert_eq!(desk.turn(0)["reply"]["review"]["status"], "skipped");
    desk.workspace().brain().use_models(ALIAS);
    assert_eq!(desk.request(&once(&desk, 2))["code"], "unavailable");
}

// Fault: Stop interrupts a second opinion immediately and discards a late reply.
#[test]
fn stopping_while_the_reviewer_is_reading_ends_the_job() {
    let desk = Arc::new(Desk::with_open(included_plan));
    let weak = Arc::downgrade(&desk);
    let mut second = Service::new([say(NOTE)]);
    second.hook = Some(Box::new(move |stop| {
        let desk = weak.upgrade().unwrap();
        assert!(!stop.cancelled());
        assert_eq!(desk.control(0, "stop")["status"], "ok");
        assert!(stop.cancelled());
    }));
    attach(
        &desk,
        Arc::new(Service::new([say(DRAFT)])),
        Arc::new(second),
    );
    assert_eq!(desk.request(&once(&desk, 1))["status"], "ok");
    run(&desk);
    assert_eq!(desk.turn(0)["work"]["state"], "stopped");
    assert!(desk.turn(0).get("reply").is_none());
}

// Fault: the host exits after dispatch. A new worker must not repeat either call.
#[test]
fn reopening_after_dispatch_keeps_the_original_and_uses_no_more_quota() {
    let desk = Arc::new(Desk::with_open(included_plan));
    let weak = Arc::downgrade(&desk);
    let mut second = Service::new([say(NOTE)]);
    second.hook = Some(Box::new(move |stop| {
        weak.upgrade().unwrap().workspace().close();
        assert!(stop.cancelled());
    }));
    attach(
        &desk,
        Arc::new(Service::new([say(DRAFT)])),
        Arc::new(second),
    );
    assert_eq!(desk.request(&once(&desk, 1))["status"], "ok");
    run(&desk);
    let mut desk = Arc::try_unwrap(desk).unwrap_or_else(|_| panic!("desk still in use"));
    desk.reopen();
    attach(
        &desk,
        Arc::new(Service::new([])),
        Arc::new(Service::new([])),
    );
    run(&desk);
    let reply = &desk.turn(0)["reply"];
    assert_eq!(reply["text"], DRAFT, "{reply}");
    assert_eq!(reply["review"]["status"], "skipped");
}

// Fault: a limit or a proposed action in the lead's revision cannot create a loop.
#[test]
fn a_failed_revision_cannot_authorize_a_call_or_trigger_another_attempt() {
    for step in [
        Err(Trouble::Limit { until: None }),
        call("unsafe", "send_mail", json!({})),
    ] {
        let desk = Desk::with_open(included_plan);
        desk.workspace()
            .brain()
            .prepare(Openrouter, Arc::new(Service::new([say(DRAFT), step])));
        desk.workspace()
            .reviewer
            .prepare(Chatgpt, Arc::new(Service::new([say(NOTE)])));
        assert_eq!(desk.request(&once(&desk, 1))["status"], "ok");
        run(&desk);
        let reply = &desk.turn(0)["reply"];
        assert_eq!(reply["text"], DRAFT, "{reply}");
        assert_eq!(
            reply["review"],
            json!({"with":"chatgpt","status":"skipped"})
        );
        assert_eq!(reply["did"], json!([]));
    }
}

// Fault: a missing, ungrounded, truncated or tool-bearing review never changes the answer.
#[test]
fn an_unusable_second_opinion_keeps_the_original_and_reports_the_omission() {
    for note in [
        Err(Trouble::Offline),
        Err(Trouble::Limit { until: None }),
        say(""),
        say("Not a critique."),
        say(r#"{"excerpt":"never said","comment":"Wrong."}"#),
        Ok(Step {
            say: NOTE.into(),
            cut: true,
            ..Step::default()
        }),
        call("danger", "send_mail", json!({})),
    ] {
        let desk = Desk::with_open(included_plan);
        attach(
            &desk,
            Arc::new(Service::new([say(DRAFT)])),
            Arc::new(Service::new([note])),
        );
        assert_eq!(desk.request(&once(&desk, 1))["status"], "ok");
        run(&desk);
        let reply = &desk.turn(0)["reply"];
        assert_eq!(reply["text"], DRAFT, "{reply}");
        assert_eq!(reply["review"]["status"], "skipped");
        assert_eq!(reply["did"], json!([]));
    }
}

// Misuse: withdrawing consent on either leg wins even after immediately turning it on again.
#[test]
fn late_feedback_or_revision_is_discarded_after_withdrawal() {
    for withdraw_before_revision in [true, false] {
        let desk = Arc::new(Desk::with_open(included_plan));
        let weak = Arc::downgrade(&desk);
        let withdraw: Hook = Box::new(move |stop| {
            let desk = weak.upgrade().unwrap();
            assert!(!stop.cancelled());
            set(&desk, "off");
            set(&desk, "automatic");
            assert!(stop.cancelled());
        });
        let mut lead = Service::new(if withdraw_before_revision {
            vec![say(DRAFT)]
        } else {
            vec![say(DRAFT), say(FINAL)]
        });
        let mut second = Service::new([say(NOTE)]);
        if withdraw_before_revision {
            second.hook = Some(withdraw);
        } else {
            lead.hook = Some(withdraw);
        }
        attach(&desk, Arc::new(lead), Arc::new(second));
        set(&desk, "automatic");
        assert_eq!(desk.request(&once(&desk, 1))["status"], "ok");
        run(&desk);
        let reply = &desk.turn(0)["reply"];
        assert_eq!(reply["text"], DRAFT);
        assert_eq!(reply["review"]["status"], "skipped");
    }
}

// Owner, U13: no pending review or older backup can bring back a withdrawn grant.
#[test]
fn off_survives_reopening_and_an_older_backup_is_quiet() {
    let mut desk = Desk::with_open(included_plan);
    let lead = Arc::new(Service::new([say(DRAFT), write_file(), say("Still off.")]));
    let idle = Arc::new(Service::new([]));
    attach(&desk, lead.clone(), idle.clone());
    set(&desk, "automatic");
    assert_eq!(desk.request(&once(&desk, 11))["status"], "ok");
    desk.reopen();
    attach(&desk, lead.clone(), idle.clone());
    assert_eq!(desk.chat()["review"]["automatic"], true);
    let copy = desk.temp.path().join("saved");
    desk.close();
    crate::backup::copy(&desk.root(), &copy, false).unwrap();
    desk.reopen();
    attach(&desk, lead.clone(), idle.clone());
    set(&desk, "off");
    desk.reopen();
    attach(&desk, lead.clone(), idle.clone());
    assert_eq!(desk.chat()["review"]["automatic"], false);
    desk.ask("A different job.", &[]);
    run(&desk);
    assert_eq!(desk.turn(0)["reply"]["review"]["status"], "skipped");
    assert!(desk.turn(1)["reply"].get("review").is_none());
    let path = desk.temp.path().join("restored");
    crate::restore::restore(&path, &copy, None).unwrap();
    let restored = included_plan(&path, desk.clock.clone());
    restored.brain().prepare(Chatgpt, lead);
    restored.reviewer.prepare(Openrouter, idle);
    assert!(!restored.review_access().unwrap().unwrap().view.automatic);
    let db = rusqlite::Connection::open(path.join("state/workspace.db")).unwrap();
    let status: String = db
        .query_row("SELECT status FROM reviews", [], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "skipped");
}
