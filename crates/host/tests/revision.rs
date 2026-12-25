#[path = "common/fake_worker.rs"]
mod fake_worker;
use fake_worker::{FakeWorker, Folder};
use sandy_core::ports::{Clock, IdSource, Session, UnixMillis, WorkerReply};
use sandy_core::protocol::{Query, RefusalCode};
use sandy_host::run_work::{MAX_OUTPUT_BYTES, Step, run_next};
use sandy_host::workspace::{Interpretation, Lane, MenuJob, Workspace, open_workspace_with_ids};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone)]
struct TestClock(Arc<AtomicU64>);
impl Clock for TestClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(self.0.load(Ordering::SeqCst))
    }
}
struct Ids(AtomicU64, &'static str);
impl IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        Ok(format!(
            "{prefix}{}{}",
            self.1,
            self.0.fetch_add(1, Ordering::SeqCst)
        ))
    }
}
struct Desk {
    temp: tempfile::TempDir,
    workspace: Workspace,
    docs: Folder,
    work: String,
    message: String,
    clock: TestClock,
}
impl Desk {
    fn new(text: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let clock = TestClock(Arc::new(AtomicU64::new(1234)));
        let workspace = open_workspace_with_ids(
            &temp.path().join("workspace"),
            clock.clone(),
            Ids(AtomicU64::new(1), "initial_"),
        )
        .unwrap();
        let docs = Folder(temp.path().join("documents"));
        std::fs::create_dir(&docs.0).unwrap();
        std::fs::write(
            docs.0.join("bakery"),
            include_bytes!("../../../tests/fixtures/menu/bakery.csv"),
        )
        .unwrap();
        let mut req: Value = serde_json::from_str::<Value>(include_str!(
            "../../../protocol/fixtures/first-split.json"
        ))
        .unwrap()["frozenRequest"]
            .clone();
        req["parts"] = json!([{"kind":"text","text":text,"marks":[]}]);
        let reply = serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&req).unwrap()),
        )
        .unwrap();
        let message = reply["receipt"]["message"]["messageId"]
            .as_str()
            .unwrap()
            .to_string();
        workspace
            .attach_work(&message, Interpretation::Outcomes(vec![None]))
            .unwrap();
        let view = serde_json::to_value(workspace.query(
            &Session::owner(),
            Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap();
        let work = view["view"]["work"][0]["workId"]
            .as_str()
            .unwrap()
            .to_string();
        workspace
            .add_menu_job(
                &Session::owner(),
                &work,
                &MenuJob {
                    source_id: "bakery".into(),
                    title: "Menu".into(),
                    language: "en".into(),
                    lane: Lane::Interactive,
                    uses: vec![],
                },
            )
            .unwrap();
        Self {
            temp,
            workspace,
            docs,
            work,
            message,
            clock,
        }
    }
    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.temp.path().join("workspace/state/workspace.db")).unwrap()
    }
    fn add_job(&self, id: &str, lane: &str) {
        let db = self.db();
        db.execute("INSERT INTO work(id,message_id,channel_id,state,revision) SELECT ?1,message_id,channel_id,'pending',revision FROM work WHERE id=?2", [id, &self.work]).unwrap();
        db.execute("INSERT INTO work_jobs(work_id,operation,title,language,lane) VALUES(?1,'menu_pdf','Menu','en',?2)", [id, lane]).unwrap();
        db.execute(
            "INSERT INTO work_inputs VALUES(?1,'source','bakery','basis')",
            [id],
        )
        .unwrap();
    }
    fn item(&self) -> Value {
        let v = serde_json::to_value(self.workspace.query(
            &Session::owner(),
            Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap();
        v["view"]["work"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["workId"] == self.work)
            .unwrap()
            .clone()
    }
    fn revise(&self, text: &str) {
        let item = self.item();
        let req = json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":format!("rev-{}",item["revision"].as_str().unwrap()),"authorityGeneration":"1","directionRef":self.work,"expectedRevision":item["revision"],"scopeRef":item["scopeRef"],"change":{"kind":"text_choice","text":text}});
        let r = serde_json::to_value(
            self.workspace
                .submit(&Session::owner(), &serde_json::to_vec(&req).unwrap()),
        )
        .unwrap();
        assert_eq!(r["status"], "ok", "{r}");
    }
    fn control(&self, command: &str, control: &str) -> Value {
        self.tap(command, control, &self.item()["revision"])
    }
    /// A control sent from a screen that showed `revision`.
    fn tap(&self, command: &str, control: &str, revision: &Value) -> Value {
        let req = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":command,"authorityGeneration":"1","workId":self.work,"expectedRevision":revision,"control":control});
        serde_json::to_value(
            self.workspace
                .submit(&Session::owner(), &serde_json::to_vec(&req).unwrap()),
        )
        .unwrap()
    }
    fn run(&self, w: &FakeWorker<'_>) -> Result<Step, RefusalCode> {
        run_next(&self.workspace, &Session::owner, w, &self.docs)
    }
    fn counts(&self) -> (i64, i64, i64) {
        self.db().query_row("SELECT (SELECT count(*) FROM results),(SELECT count(*) FROM current_results),(SELECT count(*) FROM changes)",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap()
    }
    fn result(&self, version: &str) -> (Value, Vec<u8>) {
        let db = self.db();
        let (id, digest): (String, String) = db
            .query_row(
                "SELECT id,digest FROM results WHERE version=?1",
                [version],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let view = serde_json::to_value(self.workspace.query(
            &Session::owner(),
            Query::OpenResult {
                result_id: id,
                version: version.into(),
            },
        ))
        .unwrap();
        let bytes = std::fs::read(
            self.temp
                .path()
                .join("workspace/files/objects")
                .join(digest),
        )
        .unwrap();
        (view["result"].clone(), bytes)
    }
    fn amounts(&self, version: &str) -> Vec<String> {
        let (_, bytes) = self.result(version);
        sandy_host::files::inspect_pdf::inspect_pdf(&bytes)
            .unwrap()
            .rows
            .into_iter()
            .map(|r| r.amount)
            .collect()
    }
}

#[test]
fn an_expired_worker_cannot_finish() {
    let d = Desk::new("Change banana bread to 48,000");
    let second = FakeWorker::new();
    let first = FakeWorker::new();
    first.push(|_| {
        d.clock
            .0
            .store(1234 + sandy_host::run_work::LEASE_MS, Ordering::SeqCst);
        assert_eq!(d.run(&second), Ok(Step::Finished(d.work.clone())));
        None
    });
    assert_eq!(d.run(&first), Ok(Step::Late(d.work.clone())));
    assert_eq!(d.counts().0, 1);
    let states: String = d
        .db()
        .query_row(
            "SELECT group_concat(state, ',') FROM attempts ORDER BY rowid",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(states, "expired,accepted");

    let d = Desk::new("Change banana bread to 48,000");
    let worker = FakeWorker::new();
    worker.push(|_| {
        d.clock
            .0
            .store(1234 + sandy_host::run_work::LEASE_MS, Ordering::SeqCst);
        None
    });
    assert_eq!(d.run(&worker), Ok(Step::Late(d.work.clone())));
    assert_eq!(d.counts().1, 0);
}

#[test]
fn waiting_work_frees_its_place() {
    let d = Desk::new("Change banana bread to 48,000");
    d.add_job("second", "interactive");
    d.add_job("third", "interactive");
    let third = FakeWorker::new();
    let second = FakeWorker::new();
    second.push(|_| {
        assert_eq!(d.run(&third), Ok(Step::Idle));
        Some(WorkerReply::Question(
            sandy_core::work::menu::Question::UnclearOperation {
                text: "test".into(),
            },
        ))
    });
    let first = FakeWorker::new();
    first.push(|_| {
        assert_eq!(d.run(&second), Ok(Step::Asked("second".into())));
        assert_eq!(d.run(&third), Ok(Step::Finished("third".into())));
        None
    });
    assert_eq!(d.run(&first), Ok(Step::Finished(d.work.clone())));
}

#[test]
fn background_work_leaves_room_for_the_person() {
    let d = Desk::new("Change banana bread to 48,000");
    d.db()
        .execute(
            "UPDATE work_jobs SET lane='background' WHERE work_id=?1",
            [&d.work],
        )
        .unwrap();
    d.add_job("background", "background");
    let nested = FakeWorker::new();
    let first = FakeWorker::new();
    first.push(|_| {
        assert_eq!(d.run(&nested), Ok(Step::Idle));
        d.add_job("interactive", "interactive");
        assert_eq!(d.run(&nested), Ok(Step::Finished("interactive".into())));
        None
    });
    assert_eq!(d.run(&first), Ok(Step::Finished(d.work.clone())));
}

#[test]
fn older_work_gets_its_turn() {
    for with_background in [true, false] {
        let d = Desk::new("Change banana bread to 48,000");
        d.db()
            .execute(
                "UPDATE work_jobs SET lane='background' WHERE work_id=?1",
                [&d.work],
            )
            .unwrap();
        if !with_background {
            d.db()
                .execute("UPDATE work SET state='stopped' WHERE id=?1", [&d.work])
                .unwrap();
        }
        for n in 1..=6 {
            d.add_job(&format!("i{n}"), "interactive");
        }
        let worker = FakeWorker::new();
        let mut order = Vec::new();
        while let Step::Finished(id) = d.run(&worker).unwrap() {
            order.push(id);
        }
        let mut expected: Vec<String> = (1..=6).map(|n| format!("i{n}")).collect();
        if with_background {
            expected.insert(3, d.work.clone());
        }
        assert_eq!(order, expected);
    }
}
#[test]
fn a_finished_menu_is_checked_against_the_file() {
    let d = Desk::new("Change banana bread to 48,000");
    let original = std::fs::read(d.docs.0.join("bakery")).unwrap();
    let w = FakeWorker::new();
    assert_eq!(d.run(&w), Ok(Step::Finished(d.work.clone())));
    let (result, bytes) = d.result("1");
    let pdf = sandy_host::files::inspect_pdf::inspect_pdf(&bytes).unwrap();
    assert_eq!(
        pdf.rows
            .iter()
            .map(|r| r.amount.as_str())
            .collect::<Vec<_>>(),
        vec!["Rp48.000", "Rp30.000", "Rp18.000"]
    );
    let key: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/menu/keys.json")).unwrap();
    let expected: Vec<u64> = serde_json::from_value(key["A_48000"].clone()).unwrap();
    let amounts: Vec<_> = pdf
        .rows
        .iter()
        .map(|row| {
            row.amount
                .trim_start_matches("Rp")
                .replace('.', "")
                .parse::<u64>()
                .unwrap()
        })
        .collect();
    assert_eq!(amounts, expected);
    assert_eq!(
        pdf.rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        vec!["banana bread", "brownies", "cinnamon roll"]
    );
    assert_eq!(result["status"], "checked");
    let rows = result["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "row_count")
        .unwrap();
    assert_eq!(rows["evidence"]["expected"], "3");
    assert_eq!(rows["evidence"]["found"], "3");
    assert_eq!(original, std::fs::read(d.docs.0.join("bakery")).unwrap());
    assert_eq!(d.item()["state"], "finished");
    let v:(i64,i64)=d.db().query_row("SELECT (SELECT count(*) FROM results WHERE attempt_id IS NOT NULL),(SELECT count(*) FROM attempts WHERE state='accepted')",[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert_eq!(v, (1, 1));
}

#[test]
fn a_late_old_price_never_becomes_current() {
    for correction in ["Change banana bread to 42,000", "Raise brownies by 10%"] {
        let d = Desk::new("Change banana bread to 48,000");
        let w = FakeWorker::new();
        w.push(|_| {
            let item = d.item();
            let injected = sandy_host::workspace::PublishResult {
                result_id: "injected".into(),
                version: "1".into(),
                outcome_id: d.work.clone(),
                message_id: d.message.clone(),
                expected_current: None,
                direction_revision: item["revision"].as_str().unwrap().into(),
                source_id: "fake".into(),
                source_version: "1".into(),
                source_digest: "fake".into(),
                language: "en".into(),
                media_type: "application/pdf".into(),
                purpose: "test".into(),
                checks: vec![sandy_host::workspace::Check {
                    name: "test".into(),
                    outcome: sandy_host::workspace::CheckOutcome::Pass,
                    evidence: "ok".into(),
                }],
                verdict: sandy_host::workspace::Verdict::Checked,
                bytes: b"fake".to_vec(),
            };
            assert_eq!(
                d.workspace.publish_result(&Session::owner(), injected),
                Err(RefusalCode::Conflict)
            );
            d.revise(correction);
            None
        });
        assert_eq!(d.run(&w), Ok(Step::Late(d.work.clone())));
        assert_eq!(d.counts().0, 0);
        assert_eq!(d.counts().1, 0);
        assert_eq!(d.run(&w), Ok(Step::Finished(d.work.clone())));
        let expected = if correction.starts_with("Change") {
            vec!["Rp42.000", "Rp30.000", "Rp18.000"]
        } else {
            vec!["Rp48.000", "Rp33.000", "Rp18.000"]
        };
        assert_eq!(d.amounts("1"), expected);
    }
}
#[test]
fn a_second_correction_keeps_the_first_in_the_file() {
    let d = Desk::new("Change banana bread to 48,000");
    let w = FakeWorker::new();
    assert_eq!(d.run(&w), Ok(Step::Finished(d.work.clone())));
    d.revise("Raise brownies by 10%");
    assert_eq!(d.run(&w), Ok(Step::Finished(d.work.clone())));
    assert_eq!(d.amounts("2"), vec!["Rp48.000", "Rp33.000", "Rp18.000"]);
    assert_eq!(d.result("1").0["status"], "historical");
}
#[test]
fn an_outside_edit_keeps_the_file_and_the_candidate() {
    let d = Desk::new("Change banana bread to 48,000");
    let w = FakeWorker::new();
    assert_eq!(d.run(&w), Ok(Step::Finished(d.work.clone())));
    d.revise("Change brownies to 32,000");
    let path = d.docs.0.join("bakery");
    let altered = std::fs::read_to_string(&path)
        .unwrap()
        .replace("18000", "19000");
    let changed_path = path.clone();
    let changed_bytes = altered.clone();
    w.push(move |_| {
        std::fs::write(&changed_path, &changed_bytes).unwrap();
        None
    });
    assert_eq!(d.run(&w), Ok(Step::Unfinished(d.work.clone())));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), altered);
    let (result, bytes) = d.result("2");
    assert!(!bytes.is_empty());
    assert_eq!(result["status"], "incomplete");
    let check = result["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "source_unchanged")
        .unwrap();
    assert_eq!(check["outcome"], "fail");
    assert_ne!(check["evidence"]["expected"], check["evidence"]["found"]);
    assert_eq!(d.result("1").0["current"], true);
    assert_eq!(d.item()["reason"], "input_changed");
    assert_eq!(d.run(&w), Ok(Step::Finished(d.work.clone())));
}
#[test]
fn access_lost_during_the_run_publishes_nothing() {
    for revoke in [false, true] {
        let d = Desk::new("Change banana bread to 48,000");
        let available = std::cell::Cell::new(true);
        let counts = std::cell::Cell::new((0, 0, 0));
        let w = FakeWorker::new();
        w.push(|_| {
            if revoke {
                d.db()
                    .execute("UPDATE workspace SET authority_generation='2'", [])
                    .unwrap();
            } else {
                available.set(false);
            }
            counts.set(d.counts());
            None
        });
        let session = || {
            if available.get() {
                Session::owner()
            } else {
                Session {
                    grants: vec![],
                    ..Session::owner()
                }
            }
        };
        assert_eq!(
            run_next(&d.workspace, &session, &w, &d.docs),
            Err(if revoke {
                RefusalCode::Expired
            } else {
                RefusalCode::Unavailable
            })
        );
        assert_eq!(d.counts(), counts.get());
    }
}
#[test]
fn a_worker_cannot_pass_its_own_work() {
    let d = Desk::new("Change banana bread to 48,000");
    let w = FakeWorker::new();
    for _ in 0..2 {
        w.push(|a| {
            let WorkerReply::Proposal(mut p) = fake_worker::honest(a) else {
                panic!()
            };
            p.output = sandy_host::files::menu_pdf::write_menu_pdf(
                &sandy_host::files::menu_pdf::MenuDocument {
                    title: a.title.clone(),
                    language: a.language.clone(),
                    list: a.base.clone(),
                    total: None,
                },
            )
            .unwrap();
            use sha2::{Digest, Sha256};
            p.proposal.output_digest = Sha256::digest(&p.output)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            Some(WorkerReply::Proposal(p))
        });
    }
    assert_eq!(d.run(&w), Ok(Step::Unfinished(d.work.clone())));
    let result = d.result("1").0;
    let check = result["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "amounts")
        .unwrap();
    assert_eq!(check["evidence"]["expected"], "Rp48.000");
    assert_eq!(check["evidence"]["found"], "Rp45.000");
    assert_eq!(d.counts().1, 0);
    assert_eq!(d.run(&w), Ok(Step::Unfinished(d.work.clone())));
    assert_eq!(d.item()["state"], "needs_review");
    assert_eq!(d.item()["reason"], "checks_failed");
    assert_eq!(d.run(&w), Ok(Step::Idle));
    assert_eq!(w.runs.get(), 2);
}
#[test]
fn a_missing_or_broken_file_is_a_failure() {
    for bytes in [vec![], vec![0; MAX_OUTPUT_BYTES + 1], b"not a pdf".to_vec()] {
        let d = Desk::new("Change banana bread to 48,000");
        let w = FakeWorker::new();
        w.push(move |a| {
            let WorkerReply::Proposal(mut p) = fake_worker::honest(a) else {
                panic!()
            };
            p.output = bytes;
            Some(WorkerReply::Proposal(p))
        });
        assert_eq!(d.run(&w), Ok(Step::Unfinished(d.work.clone())));
        assert_eq!(d.counts().0, 0);
        assert_eq!(d.item()["reason"], "worker_failed");
    }
}
#[test]
fn an_unclear_request_asks_once() {
    let d = Desk::new("Change croissant to 20,000");
    let w = FakeWorker::new();
    assert_eq!(d.run(&w), Ok(Step::Asked(d.work.clone())));
    assert_eq!(w.runs.get(), 0);
    assert_eq!(d.item()["state"], "waiting");
    let view = serde_json::to_value(d.workspace.query(
        &Session::owner(),
        Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    let detail = &view["view"]["questions"][0]["detail"];
    assert_eq!(
        (&detail["code"], &detail["named"]),
        (&json!("missing_product"), &json!("croissant"))
    );
    assert_eq!(d.run(&w), Ok(Step::Idle));
    d.revise("Change brownies to 20,000");
    assert_eq!(d.run(&w), Ok(Step::Finished(d.work.clone())));
    assert_eq!(d.amounts("1"), vec!["Rp45.000", "Rp20.000", "Rp18.000"]);
    let unanswered: i64 = d
        .db()
        .query_row(
            "SELECT count(*) FROM clarifications WHERE answered=0",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(unanswered, 0);
    let d = Desk::new("Change banana bread to 48,000");
    let w = FakeWorker::new();
    w.push(|_| {
        Some(WorkerReply::Question(
            sandy_core::work::menu::Question::UnclearOperation {
                text: "test".into(),
            },
        ))
    });
    assert_eq!(d.run(&w), Ok(Step::Asked(d.work.clone())));
    assert_eq!(d.run(&w), Ok(Step::Idle));
    d.revise("Change brownies to 20,000");
    assert_eq!(d.run(&w), Ok(Step::Finished(d.work.clone())));
    assert_eq!(d.amounts("1"), vec!["Rp45.000", "Rp20.000", "Rp18.000"]);
}
#[test]
fn a_question_about_the_file_offers_no_choice() {
    let d = Desk::new("Change banana bread to 48,000");
    std::fs::write(d.docs.0.join("bakery"), [0xff_u8, 0xfe, 0x00]).unwrap();
    assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Asked(d.work.clone())));
    assert_eq!(
        d.questions()[0]["detail"],
        json!({"code":"unsupported_format"})
    );
}
#[test]
fn an_unreadable_source_holds_the_work() {
    let d = Desk::new("Change banana bread to 48,000");
    std::fs::remove_file(d.docs.0.join("bakery")).unwrap();
    let w = FakeWorker::new();
    assert_eq!(d.run(&w), Ok(Step::Idle));
    assert_eq!(d.item()["reason"], "input_hidden");
    assert_eq!(d.item()["state"], "needs_review");
    assert_eq!(w.runs.get(), 0);
}
#[test]
fn an_idle_look_writes_nothing() {
    let d = Desk::new("Change banana bread to 48,000");
    let w = FakeWorker::new();
    assert_eq!(d.run(&w), Ok(Step::Finished(d.work.clone())));
    let db = d.db();
    let before: i64 = db
        .pragma_query_value(None, "data_version", |r| r.get(0))
        .unwrap();
    for _ in 0..20 {
        assert_eq!(d.run(&w), Ok(Step::Idle));
    }
    let after: i64 = db
        .pragma_query_value(None, "data_version", |r| r.get(0))
        .unwrap();
    assert_eq!(before, after);
}

#[test]
fn a_killed_host_finishes_the_same_menu_once() {
    if let Ok(root) = std::env::var("SANDY_REVISION_CRASH_ROOT") {
        let point = std::env::var("SANDY_REVISION_CRASH_POINT").unwrap();
        let root = std::path::Path::new(&root);
        let workspace = sandy_host::workspace::open_workspace_with_hook(
            &root.join("workspace"),
            TestClock(Arc::new(AtomicU64::new(1234))),
            Ids(AtomicU64::new(1), "child_"),
            move |hit| {
                if hit == point {
                    std::process::abort();
                }
            },
        )
        .unwrap();
        run_next(
            &workspace,
            &Session::owner,
            &FakeWorker::new(),
            &Folder(root.join("documents")),
        )
        .unwrap();
        panic!("crash point was not reached");
    }
    for point in [
        "after_lease",
        "before_promote",
        "after_promote_before_candidate",
        "after_candidate",
        "before_publish_commit",
        "after_commit_before_reply",
    ] {
        let d = Desk::new("Change banana bread to 42,000");
        assert_eq!(
            d.run(&FakeWorker::new()),
            Ok(Step::Finished(d.work.clone()))
        );
        d.revise("Change banana bread to 48,000");
        let root = d.temp.path().to_path_buf();
        let work = d.work.clone();
        drop(d.workspace);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_killed_host_finishes_the_same_menu_once"])
            .env("SANDY_REVISION_CRASH_ROOT", &root)
            .env("SANDY_REVISION_CRASH_POINT", point)
            .status()
            .unwrap();
        assert!(!status.success(), "{point}");
        let workspace = open_workspace_with_ids(
            &root.join("workspace"),
            d.clock.clone(),
            Ids(AtomicU64::new(1), "reopened_"),
        )
        .unwrap();
        let view = serde_json::to_value(workspace.query(
            &Session::owner(),
            Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap();
        let item = view["view"]["work"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["workId"] == work)
            .unwrap();
        if point != "after_commit_before_reply" {
            assert_eq!(item["state"], "interrupted", "{point}");
        }
        let worker = FakeWorker::new();
        while run_next(&workspace, &Session::owner, &worker, &d.docs).unwrap() != Step::Idle {}
        let db = rusqlite::Connection::open(root.join("workspace/state/workspace.db")).unwrap();
        let (count, current): (i64, i64) = db
            .query_row(
                "SELECT (SELECT count(*) FROM results),(SELECT count(*) FROM current_results)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((count, current), (2, 1), "{point}");
        let mut stmt = db
            .prepare("SELECT digest FROM results ORDER BY rowid")
            .unwrap();
        let digests: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let first = std::fs::read(root.join("workspace/files/objects").join(&digests[0])).unwrap();
        let second = std::fs::read(root.join("workspace/files/objects").join(&digests[1])).unwrap();
        assert_eq!(
            sandy_host::files::inspect_pdf::inspect_pdf(&first)
                .unwrap()
                .rows[0]
                .amount,
            "Rp42.000"
        );
        assert_eq!(
            sandy_host::files::inspect_pdf::inspect_pdf(&second)
                .unwrap()
                .rows[0]
                .amount,
            "Rp48.000"
        );
        let current_digest: String = db.query_row("SELECT r.digest FROM current_results c JOIN results r ON r.id=c.result_id AND r.version=c.result_version", [], |r| r.get(0)).unwrap();
        assert_eq!(current_digest, digests[1]);
    }
}

#[test]
fn after_lease_is_observable() {
    let d = Desk::new("Change banana bread to 48,000");
    let path = d.temp.path().join("workspace");
    drop(d.workspace);
    let hit = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hit_hook = hit.clone();
    let workspace = sandy_host::workspace::open_workspace_with_hook(
        &path,
        d.clock.clone(),
        Ids(AtomicU64::new(1), "hook_"),
        move |point| {
            if point == "after_lease" {
                hit_hook.store(true, Ordering::SeqCst);
            }
        },
    )
    .unwrap();
    assert!(matches!(
        run_next(&workspace, &Session::owner, &FakeWorker::new(), &d.docs),
        Ok(Step::Finished(_))
    ));
    assert!(hit.load(Ordering::SeqCst));
}

#[test]
fn a_finished_file_is_not_made_twice() {
    let d = Desk::new("Change banana bread to 48,000");
    let root = d.temp.path().to_path_buf();
    drop(d.workspace);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_killed_host_finishes_the_same_menu_once"])
        .env("SANDY_REVISION_CRASH_ROOT", &root)
        .env("SANDY_REVISION_CRASH_POINT", "after_candidate")
        .status()
        .unwrap();
    assert!(!status.success());
    let db = rusqlite::Connection::open(root.join("workspace/state/workspace.db")).unwrap();
    let id: String = db
        .query_row("SELECT id FROM attempts", [], |r| r.get(0))
        .unwrap();
    let workspace = open_workspace_with_ids(
        &root.join("workspace"),
        d.clock.clone(),
        Ids(AtomicU64::new(1), "reopened_"),
    )
    .unwrap();
    let worker = FakeWorker::new();
    assert_eq!(
        run_next(&workspace, &Session::owner, &worker, &d.docs),
        Ok(Step::Finished(d.work.clone()))
    );
    assert_eq!(worker.runs.get(), 0);
    let row: (String, i64, String) = db
        .query_row("SELECT id,generation,state FROM attempts", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap();
    assert_eq!(row, (id, 2, "accepted".into()));
}

#[test]
fn a_changed_file_after_a_restart_starts_over() {
    let d = Desk::new("Change banana bread to 48,000");
    let root = d.temp.path().to_path_buf();
    drop(d.workspace);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_killed_host_finishes_the_same_menu_once"])
        .env("SANDY_REVISION_CRASH_ROOT", &root)
        .env("SANDY_REVISION_CRASH_POINT", "after_candidate")
        .status()
        .unwrap();
    assert!(!status.success());
    let path = d.docs.0.join("bakery");
    let content = std::fs::read_to_string(&path)
        .unwrap()
        .replace("18000", "19000");
    std::fs::write(path, content).unwrap();
    let workspace = open_workspace_with_ids(
        &root.join("workspace"),
        d.clock.clone(),
        Ids(AtomicU64::new(1), "reopened_"),
    )
    .unwrap();
    let worker = FakeWorker::new();
    assert_eq!(
        run_next(&workspace, &Session::owner, &worker, &d.docs),
        Ok(Step::Finished(d.work.clone()))
    );
    assert_eq!(worker.runs.get(), 1);
    let db = rusqlite::Connection::open(root.join("workspace/state/workspace.db")).unwrap();
    let states: String = db
        .query_row("SELECT group_concat(state, ',') FROM attempts", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(states, "superseded,accepted");
    let digest: String = db
        .query_row("SELECT digest FROM results", [], |r| r.get(0))
        .unwrap();
    let bytes = std::fs::read(root.join("workspace/files/objects").join(digest)).unwrap();
    assert_eq!(
        sandy_host::files::inspect_pdf::inspect_pdf(&bytes)
            .unwrap()
            .rows[2]
            .amount,
        "Rp19.000"
    );
}

#[test]
fn a_running_worker_learns_that_it_is_no_longer_needed() {
    for revised in [true, false] {
        let d = Desk::new("Change banana bread to 48,000");
        let worker = FakeWorker::new();
        worker.push_cancellable(|_, cancel| {
            assert!(!cancel.cancelled());
            if revised {
                d.revise("Change banana bread to 42,000");
            } else {
                d.clock
                    .0
                    .store(1234 + sandy_host::run_work::LEASE_MS, Ordering::SeqCst);
            }
            assert!(cancel.cancelled());
            None
        });
        assert_eq!(d.run(&worker), Ok(Step::Late(d.work.clone())));
    }
}

#[test]
fn two_expiries_ask_for_a_look() {
    let d = Desk::new("Change banana bread to 48,000");
    let second = FakeWorker::new();
    second.push(|_| {
        d.clock
            .0
            .store(1234 + 2 * sandy_host::run_work::LEASE_MS, Ordering::SeqCst);
        assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Idle));
        None
    });
    let first = FakeWorker::new();
    first.push(|_| {
        d.clock
            .0
            .store(1234 + sandy_host::run_work::LEASE_MS, Ordering::SeqCst);
        assert_eq!(d.run(&second), Ok(Step::Late(d.work.clone())));
        None
    });
    assert_eq!(d.run(&first), Ok(Step::Late(d.work.clone())));
    assert_eq!(d.item()["state"], "needs_review");
    assert_eq!(d.item()["reason"], "worker_failed");
    assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Idle));
    d.revise("Change banana bread to 42,000");
    assert_eq!(
        d.run(&FakeWorker::new()),
        Ok(Step::Finished(d.work.clone()))
    );
}

#[test]
fn a_saved_candidate_is_not_collected() {
    let d = Desk::new("Change banana bread to 48,000");
    let root = d.temp.path().to_path_buf();
    drop(d.workspace);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_killed_host_finishes_the_same_menu_once"])
        .env("SANDY_REVISION_CRASH_ROOT", &root)
        .env("SANDY_REVISION_CRASH_POINT", "after_candidate")
        .status()
        .unwrap();
    assert!(!status.success());
    let workspace = open_workspace_with_ids(
        &root.join("workspace"),
        d.clock.clone(),
        Ids(AtomicU64::new(1), "reopened_"),
    )
    .unwrap();
    let db = rusqlite::Connection::open(root.join("workspace/state/workspace.db")).unwrap();
    let digest: String = db
        .query_row("SELECT artifact_digest FROM attempts", [], |r| r.get(0))
        .unwrap();
    let path = root.join("workspace/files/objects").join(digest);
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(std::time::UNIX_EPOCH))
        .unwrap();
    assert_eq!(
        workspace.collect_orphans(UnixMillis(1234), std::time::Duration::ZERO),
        Ok(0)
    );
    assert!(path.exists());
    let view = serde_json::to_value(workspace.query(
        &Session::owner(),
        Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    let item = view["view"]["work"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["workId"] == d.work)
        .unwrap();
    let req = json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"new-direction","authorityGeneration":"1","directionRef":d.work,"expectedRevision":item["revision"],"scopeRef":item["scopeRef"],"change":{"kind":"text_choice","text":"Change banana bread to 42,000"}});
    let reply = serde_json::to_value(
        workspace.submit(&Session::owner(), &serde_json::to_vec(&req).unwrap()),
    )
    .unwrap();
    assert_eq!(reply["status"], "ok");
    assert_eq!(
        workspace.collect_orphans(UnixMillis(1234), std::time::Duration::ZERO),
        Ok(1)
    );
    assert!(!path.exists());
}

#[test]
fn a_missing_saved_candidate_fails_even_if_the_source_changes() {
    struct Changed<'a> {
        folder: &'a Folder,
        artifact: std::path::PathBuf,
        reads: std::cell::Cell<u32>,
    }
    impl sandy_core::ports::Documents for Changed<'_> {
        fn read(&self, id: &str) -> Option<Vec<u8>> {
            let n = self.reads.get();
            self.reads.set(n + 1);
            let mut bytes = std::fs::read(self.folder.0.join(id)).ok()?;
            if n > 0 {
                std::fs::remove_file(&self.artifact).unwrap();
                bytes.push(b'\n');
            }
            Some(bytes)
        }
    }
    let d = Desk::new("Change banana bread to 48,000");
    let root = d.temp.path().to_path_buf();
    drop(d.workspace);
    assert!(
        !std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_killed_host_finishes_the_same_menu_once"])
            .env("SANDY_REVISION_CRASH_ROOT", &root)
            .env("SANDY_REVISION_CRASH_POINT", "after_candidate")
            .status()
            .unwrap()
            .success()
    );
    let workspace = open_workspace_with_ids(
        &root.join("workspace"),
        d.clock.clone(),
        Ids(AtomicU64::new(1), "reopened_"),
    )
    .unwrap();
    let db = rusqlite::Connection::open(root.join("workspace/state/workspace.db")).unwrap();
    let digest: String = db
        .query_row("SELECT artifact_digest FROM attempts", [], |r| r.get(0))
        .unwrap();
    let docs = Changed {
        folder: &d.docs,
        artifact: root.join("workspace/files/objects").join(digest),
        reads: std::cell::Cell::new(0),
    };
    assert_eq!(
        run_next(&workspace, &Session::owner, &FakeWorker::new(), &docs),
        Ok(Step::Unfinished(d.work.clone()))
    );
    let state: String = db
        .query_row("SELECT state FROM attempts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(state, "failed");
}

#[test]
fn a_pause_survives_restart() {
    let d = Desk::new("Change banana bread to 48,000");
    let worker = FakeWorker::new();
    worker.push(|_| {
        let req = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"pause","authorityGeneration":"1","workId":d.work,"expectedRevision":d.item()["revision"],"control":"pause"});
        let reply = serde_json::to_value(d.workspace.submit(&Session::owner(), &serde_json::to_vec(&req).unwrap())).unwrap();
        assert_eq!(reply["receipt"]["work"][0]["state"], "paused", "{reply}");
        None
    });
    assert_eq!(d.run(&worker), Ok(Step::Late(d.work.clone())));
    drop(worker);
    let attempt: (String, i64) = d
        .db()
        .query_row("SELECT id,generation FROM attempts", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    let root = d.temp.path().to_path_buf();
    drop(d.workspace);
    let workspace = open_workspace_with_ids(
        &root.join("workspace"),
        d.clock.clone(),
        Ids(AtomicU64::new(1), "reopened_"),
    )
    .unwrap();
    assert_eq!(
        run_next(&workspace, &Session::owner, &FakeWorker::new(), &d.docs),
        Ok(Step::Idle)
    );
    let view = serde_json::to_value(workspace.query(
        &Session::owner(),
        Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    assert_eq!(view["view"]["work"][0]["state"], "paused");
    let req = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"resume","authorityGeneration":"1","workId":d.work,"expectedRevision":view["view"]["work"][0]["revision"],"control":"resume"});
    assert_eq!(
        serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&req).unwrap())
        )
        .unwrap()["status"],
        "ok"
    );
    assert_eq!(
        run_next(&workspace, &Session::owner, &FakeWorker::new(), &d.docs),
        Ok(Step::Finished(d.work.clone()))
    );
    let db = rusqlite::Connection::open(root.join("workspace/state/workspace.db")).unwrap();
    let after: (String, i64) = db
        .query_row("SELECT id,generation FROM attempts", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(after.0, attempt.0);
    assert!(after.1 > attempt.1);
}

#[test]
fn a_result_before_the_stop_is_kept_and_named() {
    let d = Desk::new("Change banana bread to 48,000");
    assert_eq!(
        d.run(&FakeWorker::new()),
        Ok(Step::Finished(d.work.clone()))
    );
    let reply = d.control("stop", "stop");
    assert_eq!(reply["receipt"]["work"][0]["state"], "finished");
    assert_eq!(reply["receipt"]["work"][0]["result"]["version"], "1");
    assert_eq!(
        reply["receipt"]["work"][0]["result"]["resultId"],
        d.result("1").0["resultId"]
    );
}

#[test]
fn a_stop_before_the_end_keeps_the_result_out() {
    let d = Desk::new("Change banana bread to 42,000");
    assert_eq!(
        d.run(&FakeWorker::new()),
        Ok(Step::Finished(d.work.clone()))
    );
    d.revise("Change banana bread to 48,000");
    let worker = FakeWorker::new();
    worker.push(|_| {
        assert_eq!(
            d.control("stop", "stop")["receipt"]["work"][0]["state"],
            "stopped"
        );
        None
    });
    assert_eq!(d.run(&worker), Ok(Step::Late(d.work.clone())));
    assert_eq!(d.result("1").0["current"], true);
    assert_eq!(d.item()["state"], "stopped");
    assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Idle));
    drop(worker);
    let root = d.temp.path().to_path_buf();
    drop(d.workspace);
    let workspace = open_workspace_with_ids(
        &root.join("workspace"),
        d.clock.clone(),
        Ids(AtomicU64::new(1), "reopen_"),
    )
    .unwrap();
    assert_eq!(
        run_next(&workspace, &Session::owner, &FakeWorker::new(), &d.docs),
        Ok(Step::Idle)
    );
}

#[test]
fn a_repeated_control_returns_the_first_receipt() {
    let d = Desk::new("Change banana bread to 48,000");
    let pause = serde_json::to_vec(&json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"first","authorityGeneration":"1","workId":d.work,"expectedRevision":d.item()["revision"],"control":"pause"})).unwrap();
    let send = || serde_json::to_value(d.workspace.submit(&Session::owner(), &pause)).unwrap();
    let first = send();
    assert_eq!(
        d.control("second", "resume")["receipt"]["work"][0]["state"],
        "pending"
    );
    assert_eq!(send(), first);
    assert_eq!(d.item()["state"], "pending");
    assert_eq!(d.control("first", "stop")["code"], "conflict");
    let reply = d.workspace.query(
        &Session::owner(),
        Query::GetReceipt {
            command_id: "first".into(),
        },
    );
    assert_eq!(serde_json::to_value(reply).unwrap(), first);
    let no_channel = Session {
        grants: vec![],
        ..Session::owner()
    };
    for control in ["pause", "stop"] {
        let req = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"first","authorityGeneration":"1","workId":d.work,"expectedRevision":d.item()["revision"],"control":control});
        assert_eq!(
            serde_json::to_value(
                d.workspace
                    .submit(&no_channel, &serde_json::to_vec(&req).unwrap())
            )
            .unwrap()["code"],
            "unavailable"
        );
    }
}

#[test]
fn resume_after_review_tries_again() {
    let d = Desk::new("Change banana bread to 48,000");
    let worker = FakeWorker::new();
    for _ in 0..2 {
        worker.push(|a| {
            let WorkerReply::Proposal(mut proposal) = fake_worker::honest(a) else {
                panic!()
            };
            proposal.output.clear();
            Some(WorkerReply::Proposal(proposal))
        });
    }
    assert!(matches!(d.run(&worker), Ok(Step::Unfinished(_))));
    assert!(matches!(d.run(&worker), Ok(Step::Unfinished(_))));
    assert_eq!(d.item()["state"], "needs_review");
    assert_eq!(
        d.control("resume", "resume")["receipt"]["work"][0]["state"],
        "pending"
    );
    assert_eq!(
        d.run(&FakeWorker::new()),
        Ok(Step::Finished(d.work.clone()))
    );
}

#[test]
fn control_exchange_fixtures_match() {
    let d = Desk::new("Change banana bread to 48,000");
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/control-exchanges.json"
    ))
    .unwrap();
    for (index, case) in cases.into_iter().enumerate() {
        if index == 0 {
            d.db()
                .execute("UPDATE work SET state='running' WHERE id=?1", [&d.work])
                .unwrap();
        }
        if index == 3 {
            assert!(matches!(d.run(&FakeWorker::new()), Ok(Step::Finished(_))));
        }
        let revision = d.item()["revision"].as_str().unwrap().to_owned();
        let mut request = case["request"].clone();
        request["workId"] = json!(d.work);
        if request["expectedRevision"] == "revision" {
            request["expectedRevision"] = json!(revision);
        }
        let bytes = serde_json::to_vec(&request).unwrap();
        assert!(sandy_core::protocol::decode_request(&bytes).is_ok());
        let actual = serde_json::to_value(d.workspace.submit(&Session::owner(), &bytes)).unwrap();
        let mut expected = case["reply"].clone();
        if index == 2 {
            expected["difference"]["revision"] = json!(revision);
            expected["difference"]["members"] = json!([d.work]);
        } else {
            expected["receipt"]["work"][0]["workId"] = json!(d.work);
            expected["receipt"]["applied"] = json!([d.work]);
            expected["receipt"]["change"] = actual["receipt"]["change"].clone();
            if index == 3 {
                expected["receipt"]["work"][0]["result"]["resultId"] =
                    d.result("1").0["resultId"].clone();
            }
        }
        assert_eq!(actual, expected, "{}", case["name"]);
        let decoded: sandy_core::protocol::Reply = serde_json::from_value(actual.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), actual);
    }
}

#[path = "common/launch.rs"]
#[allow(dead_code)]
mod launch;

#[test]
fn a_new_direction_does_not_wake_paused_or_stopped_work() {
    let f = launch::Launch::new(true);
    let owner = launch::owner();
    let scope = f.overview(&owner)["view"]["questions"][0]["scopeRef"]
        .as_str()
        .unwrap()
        .to_owned();
    for (work, control) in [("store", "pause"), ("app", "stop")] {
        let command = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":control,"authorityGeneration":"1","workId":work,"expectedRevision":"1","control":control});
        assert_eq!(f.send(&owner, &command)["status"], "ok");
    }
    assert_eq!(
        f.send(&owner, &f.answer(&owner, &scope, "answer"))["status"],
        "ok"
    );
    for (work, state, queued) in [("store", "paused", "queued"), ("app", "stopped", "held")] {
        assert_eq!(f.value(work), launch::date(26));
        let row: (String,String,String) = f.db().query_row("SELECT w.state,w.token,p.state FROM work w JOIN pending_work p ON p.work_id=w.id AND p.revision=w.revision WHERE w.id=?1", [work], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
        assert_eq!((row.0.as_str(), row.2.as_str()), (state, queued));
        if work == "store" {
            let cmd = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"resume","authorityGeneration":"1","workId":work,"expectedRevision":row.1,"control":"resume"});
            assert_eq!(
                f.send(&owner, &cmd)["receipt"]["work"][0]["state"],
                "changed"
            );
        }
    }
}

#[test]
fn a_stale_or_hidden_control_changes_nothing() {
    let f = launch::Launch::new(true);
    let owner = launch::owner();
    let mut cmd = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"pause","authorityGeneration":"1","workId":"store","expectedRevision":"wrong","control":"pause"});
    let before = (
        f.count("work"),
        f.count("changes"),
        f.count("receipts"),
        f.count("pending_work"),
    );
    let stale = f.send(&owner, &cmd);
    assert_eq!(stale["code"], "conflict");
    assert_eq!(
        stale["difference"],
        json!({"revision":"1","members":["store"]})
    );
    let hidden = launch::granted(&["general"]);
    let a = f.send(&hidden, &cmd);
    cmd["workId"] = json!("unknown");
    let b = f.send(&hidden, &cmd);
    assert_eq!(a, b);
    assert_eq!(a["code"], "unavailable");
    cmd["authorityGeneration"] = json!("old");
    assert_eq!(f.send(&owner, &cmd)["code"], "expired");
    assert_eq!(
        before,
        (
            f.count("work"),
            f.count("changes"),
            f.count("receipts"),
            f.count("pending_work")
        )
    );
}

#[test]
fn stop_and_completion_never_both_win() {
    for seed in 0..40 {
        let d = Desk::new("Change banana bread to 48,000");
        let gate = std::sync::Barrier::new(2);
        let (reply, step) = std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                let fake = FakeWorker::new();
                fake.push(|_| {
                    gate.wait();
                    for _ in 0..(seed % 8) {
                        std::thread::yield_now();
                    }
                    None
                });
                d.run(&fake)
            });
            let control = scope.spawn(|| {
                gate.wait();
                for _ in 0..((seed * 5) % 8) {
                    std::thread::yield_now();
                }
                d.control("race", "stop")
            });
            (control.join().unwrap(), worker.join().unwrap())
        });
        let state = reply["receipt"]["work"][0]["state"].as_str().unwrap();
        match state {
            "finished" => {
                assert!(matches!(step, Ok(Step::Finished(_))), "seed {seed}");
                assert_eq!(d.counts().1, 1, "seed {seed}");
                assert_eq!(
                    reply["receipt"]["work"][0]["result"]["version"], "1",
                    "seed {seed}"
                );
            }
            "stopped" => {
                assert!(matches!(step, Ok(Step::Late(_))), "seed {seed}");
                assert_eq!(d.counts().1, 0, "seed {seed}");
            }
            _ => panic!("seed {seed}: {reply}"),
        }
    }
}

#[test]
fn resume_returns_to_what_was_missing() {
    let waiting = Desk::new("Change croissant to 20,000");
    assert!(matches!(
        waiting.run(&FakeWorker::new()),
        Ok(Step::Asked(_))
    ));
    assert_eq!(
        waiting.control("pause", "pause")["receipt"]["work"][0]["state"],
        "paused"
    );
    assert_eq!(
        waiting.control("resume", "resume")["receipt"]["work"][0]["state"],
        "waiting"
    );
    let missing = Desk::new("Change banana bread to 48,000");
    let db = missing.db();
    let revision = missing.item()["revision"].as_str().unwrap().to_owned();
    db.execute("INSERT INTO queued_messages(id,message_id,work_id,target_revision,revision,state,position,claimed_work_id) VALUES('q',?1,?2,?3,'qrev','claimed',0,?2)", rusqlite::params![missing.message,missing.work,revision]).unwrap();
    db.execute(
        "INSERT INTO queue_snapshots VALUES('q','qrev',?1)",
        [
            json!([{"kind":"attachment","itemId":"missing","name":"a","version":"1","digest":"d"}])
                .to_string(),
        ],
    )
    .unwrap();
    db.execute(
        "UPDATE work SET state='pending_inputs' WHERE id=?1",
        [&missing.work],
    )
    .unwrap();
    assert_eq!(
        missing.control("pause", "pause")["receipt"]["work"][0]["state"],
        "paused"
    );
    assert_eq!(
        missing.control("resume", "resume")["receipt"]["work"][0]["state"],
        "pending_inputs"
    );
    let plain = Desk::new("Change banana bread to 48,000");
    assert_eq!(
        plain.control("pause", "pause")["receipt"]["work"][0]["state"],
        "paused"
    );
    assert_eq!(
        plain.control("resume", "resume")["receipt"]["work"][0]["state"],
        "pending"
    );
}

impl Desk {
    fn edit_source(&self, from: &str, to: &str) {
        let path = self.docs.0.join("bakery");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{from}");
        std::fs::write(path, text.replace(from, to)).unwrap();
    }
    fn questions(&self) -> Vec<Value> {
        let v = serde_json::to_value(self.workspace.query(
            &Session::owner(),
            Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap();
        v["view"]["questions"].as_array().unwrap().clone()
    }
    fn finishes(&self, version: &str, amounts: [&str; 3]) {
        assert_eq!(
            self.run(&FakeWorker::new()),
            Ok(Step::Finished(self.work.clone())),
            "{:?}",
            self.questions()
        );
        assert_eq!(self.amounts(version), amounts);
        assert!(self.questions().is_empty());
    }
    fn number(&self, sql: &str) -> i64 {
        self.db().query_row(sql, [], |r| r.get(0)).unwrap()
    }
    fn private(&self, work: &str) {
        let db = self.db();
        db.execute(
            "INSERT OR IGNORE INTO channels SELECT 'private',id,'private' FROM workspace",
            [],
        )
        .unwrap();
        db.execute("UPDATE work SET channel_id='private' WHERE id=?1", [work])
            .unwrap();
    }
}

#[test]
fn a_replaced_instruction_that_never_ran_is_not_applied() {
    let d = Desk::new("Raise brownies by 10%");
    d.revise("Raise brownies by 20%");
    d.finishes("1", ["Rp45.000", "Rp36.000", "Rp18.000"]);
}

#[test]
fn a_fixed_typo_does_not_block_the_work() {
    let d = Desk::new("Change banana bred to 48,000");
    d.revise("Change banana bread to 48,000");
    d.finishes("1", ["Rp48.000", "Rp30.000", "Rp18.000"]);
}

#[test]
fn a_keep_unchanged_reply_drops_what_never_ran() {
    let d = Desk::new("Change banana bread to 48,000");
    d.revise("Keep the list unchanged");
    d.finishes("1", ["Rp45.000", "Rp30.000", "Rp18.000"]);
}

#[test]
fn a_request_survives_a_broken_file() {
    for message in [
        None,
        Some("Make the menu"),
        Some("Change brownies to 31,000"),
    ] {
        let d = Desk::new("Change banana bread to 48,000");
        let path = d.docs.0.join("bakery");
        let good = std::fs::read(&path).unwrap();
        std::fs::write(&path, [0xff_u8, 0xfe, 0x00]).unwrap();
        assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Asked(d.work.clone())));
        assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Idle));
        std::fs::write(&path, good).unwrap();
        let brownies = if let Some(text) = message {
            d.revise(text);
            if text.starts_with("Change") {
                "Rp31.000"
            } else {
                "Rp30.000"
            }
        } else {
            "Rp30.000"
        };
        d.finishes("1", ["Rp48.000", brownies, "Rp18.000"]);
    }
}

#[test]
fn a_request_that_lost_its_base_is_asked_not_dropped() {
    let d = Desk::new("Change banana bread to 33,000");
    d.finishes("1", ["Rp33.000", "Rp30.000", "Rp18.000"]);
    let path = d.docs.0.join("bakery");
    let good = std::fs::read(&path).unwrap();
    std::fs::write(&path, [0xff_u8, 0xfe, 0x00]).unwrap();
    d.revise("Raise banana bread by 10%");
    assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Asked(d.work.clone())));
    std::fs::write(&path, good).unwrap();
    d.revise("Make the menu");
    assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Asked(d.work.clone())));
    assert_eq!(
        d.questions()[0]["detail"],
        json!({"code":"unclear_base","named":"banana bread"})
    );
}

#[test]
fn one_answer_settles_the_base_after_an_edit() {
    for answer in [
        "Change brownies to 33,000",
        "Raise brownies by 10% original",
    ] {
        let d = Desk::new("Raise brownies by 10%");
        d.finishes("1", ["Rp45.000", "Rp33.000", "Rp18.000"]);
        d.edit_source("18000", "19000");
        d.revise("Change banana bread to 48,000");
        assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Asked(d.work.clone())));
        let questions = d.questions();
        assert_eq!(
            questions[0]["detail"],
            json!({"code":"unclear_base","named":"brownies"})
        );
        d.revise(answer);
        d.finishes("2", ["Rp48.000", "Rp33.000", "Rp19.000"]);
        d.revise("Change cinnamon roll to 20,000");
        d.finishes("3", ["Rp48.000", "Rp33.000", "Rp20.000"]);
    }
}

#[test]
fn a_removed_product_does_not_block_later_corrections() {
    let d = Desk::new("Change cinnamon roll to 20,000");
    d.finishes("1", ["Rp45.000", "Rp30.000", "Rp20.000"]);
    let path = d.docs.0.join("bakery");
    let text: String = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with("cinnamon"))
        .map(|line| format!("{line}\n"))
        .collect();
    std::fs::write(&path, text).unwrap();
    d.revise("Change brownies to 31,000");
    assert_eq!(
        d.run(&FakeWorker::new()),
        Ok(Step::Finished(d.work.clone()))
    );
    assert_eq!(d.amounts("2"), ["Rp45.000", "Rp31.000"]);
}

#[test]
fn an_answer_of_original_can_be_done() {
    let d = Desk::new("Change banana bread to 48,000");
    d.finishes("1", ["Rp48.000", "Rp30.000", "Rp18.000"]);
    d.revise("Raise banana bread by 10% original");
    d.finishes("2", ["Rp49.500", "Rp30.000", "Rp18.000"]);
}

#[test]
fn a_date_direction_is_not_reported_as_checked() {
    let d = Desk::new("Change banana bread to 48,000");
    d.finishes("1", ["Rp48.000", "Rp30.000", "Rp18.000"]);
    let item = d.item();
    let req = json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"date","authorityGeneration":"1","directionRef":d.work,"expectedRevision":item["revision"],"scopeRef":item["scopeRef"],"change":{"kind":"date","year":2027,"month":3,"day":5}});
    let reply = serde_json::to_value(
        d.workspace
            .submit(&Session::owner(), &serde_json::to_vec(&req).unwrap()),
    )
    .unwrap();
    assert_eq!(reply["status"], "ok", "{reply}");
    let worker = FakeWorker::new();
    assert_eq!(d.run(&worker), Ok(Step::Asked(d.work.clone())));
    assert_eq!(worker.runs.get(), 0);
    assert_eq!(d.number("SELECT count(*) FROM results"), 1);
    assert_eq!(d.questions()[0]["detail"]["code"], "unclear_operation");
    d.revise("Make the menu");
    d.finishes("2", ["Rp48.000", "Rp30.000", "Rp18.000"]);
}

#[test]
fn a_storage_error_frees_the_slot_and_keeps_the_candidate() {
    let d = Desk::new("Change banana bread to 48,000");
    d.add_job("second", "interactive");
    d.add_job("third", "interactive");
    d.workspace.set_test_flush_failure(true);
    for _ in 0..3 {
        assert_eq!(
            d.run(&FakeWorker::new()),
            Err(RefusalCode::StorageUnavailable)
        );
    }
    d.workspace.set_test_flush_failure(false);
    assert!(matches!(d.run(&FakeWorker::new()), Ok(Step::Finished(_))));
    assert_eq!(d.number("SELECT sum(failures) FROM work_jobs"), 0);

    let d = Desk::new("Change banana bread to 48,000");
    let path = d.temp.path().join("workspace");
    drop(d.workspace);
    let database = path.join("state/workspace.db");
    let blocker = Arc::new(std::sync::Mutex::new(None::<rusqlite::Connection>));
    let held = blocker.clone();
    let once = std::sync::atomic::AtomicBool::new(true);
    let workspace = sandy_host::workspace::open_workspace_with_hook(
        &path,
        d.clock.clone(),
        Ids(AtomicU64::new(1), "hook_"),
        move |point| {
            if point == "after_candidate" && once.swap(false, Ordering::SeqCst) {
                let other = rusqlite::Connection::open(&database).unwrap();
                other.execute_batch("BEGIN IMMEDIATE").unwrap();
                *held.lock().unwrap() = Some(other);
            }
        },
    )
    .unwrap();
    let worker = FakeWorker::new();
    assert_eq!(
        run_next(&workspace, &Session::owner, &worker, &d.docs),
        Err(RefusalCode::StorageUnavailable)
    );
    blocker.lock().unwrap().take();
    assert_eq!(
        run_next(&workspace, &Session::owner, &worker, &d.docs),
        Ok(Step::Finished(d.work.clone()))
    );
    assert_eq!(worker.runs.get(), 1);
}

#[test]
fn hidden_work_does_not_count_itself_in_the_revision() {
    let revision = |hidden: usize| {
        let d = Desk::new("Change banana bread to 48,000");
        d.private(&d.work);
        for n in 1..hidden {
            d.add_job(&format!("extra{n}"), "interactive");
        }
        std::fs::remove_file(d.docs.0.join("bakery")).unwrap();
        let both = || Session {
            grants: vec!["general".into(), "private".into()],
            ..Session::owner()
        };
        assert_eq!(
            run_next(&d.workspace, &both, &FakeWorker::new(), &d.docs),
            Ok(Step::Idle)
        );
        serde_json::to_value(d.workspace.query(
            &Session::owner(),
            Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap()["view"]["revision"]
            .clone()
    };
    assert_eq!(revision(1), revision(4));
}

#[test]
fn a_late_resume_does_not_undo_a_later_pause() {
    let d = Desk::new("Change banana bread to 48,000");
    d.control("phone-pause", "pause");
    let late = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"phone-resume","authorityGeneration":"1","workId":d.work,"expectedRevision":d.item()["revision"],"control":"resume"});
    d.control("desk-resume", "resume");
    d.control("desk-pause", "pause");
    let reply = serde_json::to_value(
        d.workspace
            .submit(&Session::owner(), &serde_json::to_vec(&late).unwrap()),
    )
    .unwrap();
    assert_eq!(reply["code"], "conflict");
    assert_eq!(d.item()["state"], "paused");
}

#[test]
fn a_worker_is_told_to_stop_when_access_is_withdrawn() {
    for authority in [false, true] {
        let d = Desk::new("Change banana bread to 48,000");
        let granted = std::cell::Cell::new(true);
        let worker = FakeWorker::new();
        worker.push_cancellable(|_, cancel| {
            assert!(!cancel.cancelled());
            if authority {
                d.db()
                    .execute("UPDATE workspace SET authority_generation='2'", [])
                    .unwrap();
            } else {
                granted.set(false);
            }
            assert!(cancel.cancelled());
            None
        });
        let session = || {
            if granted.get() {
                Session::owner()
            } else {
                Session {
                    grants: vec![],
                    ..Session::owner()
                }
            }
        };
        assert!(run_next(&d.workspace, &session, &worker, &d.docs).is_err());
        assert_eq!(d.number("SELECT count(*) FROM results"), 0);
    }
}

#[test]
fn an_edit_during_the_check_keeps_the_result_out() {
    struct LateEdit<'a>(&'a Folder, std::cell::Cell<u32>);
    impl sandy_core::ports::Documents for LateEdit<'_> {
        fn read(&self, id: &str) -> Option<Vec<u8>> {
            let bytes = self.0.read(id);
            self.1.set(self.1.get() + 1);
            if self.1.get() == 2 {
                let mut changed = bytes.clone()?;
                changed.push(b'\n');
                std::fs::write(self.0.0.join(id), changed).unwrap();
            }
            bytes
        }
    }
    let d = Desk::new("Change banana bread to 48,000");
    let docs = LateEdit(&d.docs, std::cell::Cell::new(0));
    assert_eq!(
        run_next(&d.workspace, &Session::owner, &FakeWorker::new(), &docs),
        Ok(Step::Unfinished(d.work.clone()))
    );
    assert_eq!(d.number("SELECT count(*) FROM current_results"), 0);
    assert_eq!(d.item()["reason"], "input_changed");
    let checks = d.result("1").0["checks"].clone();
    assert_eq!(checks[0]["name"], "source_unchanged");
    assert_eq!(checks[0]["outcome"], "fail");
}

#[test]
fn resume_keeps_waiting_for_a_shared_decision() {
    let f = launch::Launch::new(true);
    let owner = launch::owner();
    let revision = || {
        f.db()
            .query_row("SELECT token FROM work WHERE id='store'", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap()
    };
    let mut states = Vec::new();
    for control in ["pause", "resume"] {
        let cmd = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":control,"authorityGeneration":"1","workId":"store","expectedRevision":revision(),"control":control});
        states.push(f.send(&owner, &cmd)["receipt"]["work"][0]["state"].clone());
    }
    assert_eq!(states, ["paused", "waiting"]);
}

#[test]
fn stopped_work_asks_nothing() {
    let d = Desk::new("Change croissant to 20,000");
    assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Asked(d.work.clone())));
    assert_eq!(d.questions().len(), 1);
    d.control("stop", "stop");
    assert!(d.questions().is_empty());
}

#[test]
fn hidden_work_is_not_leased() {
    struct Counting<'a>(&'a Folder, std::cell::Cell<u32>);
    impl sandy_core::ports::Documents for Counting<'_> {
        fn read(&self, id: &str) -> Option<Vec<u8>> {
            self.1.set(self.1.get() + 1);
            self.0.read(id)
        }
    }
    let d = Desk::new("Change banana bread to 48,000");
    d.private(&d.work);
    let docs = Counting(&d.docs, std::cell::Cell::new(0));
    let worker = FakeWorker::new();
    assert_eq!(
        run_next(&d.workspace, &Session::owner, &worker, &docs),
        Ok(Step::Idle)
    );
    assert_eq!(docs.1.get(), 0, "a hidden source was read");

    d.add_job("visible", "interactive");
    d.db()
        .execute(
            "UPDATE work SET channel_id='general' WHERE id='visible'",
            [],
        )
        .unwrap();
    assert_eq!(d.run(&worker), Ok(Step::Finished("visible".into())));
    assert_eq!(d.run(&worker), Ok(Step::Idle));
    assert_eq!(worker.runs.get(), 1);
}

#[test]
fn an_old_generation_cannot_report_while_a_new_one_runs() {
    use std::sync::mpsc;
    let d = Desk::new("Change banana bread to 48,000");
    let (first_running, first_is_running) = mpsc::channel();
    let (let_first_end, first_may_end) = mpsc::channel::<()>();
    let (second_running, second_is_running) = mpsc::channel();
    let (let_second_end, second_may_end) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let desk = &d;
        let first = scope.spawn(move || {
            let worker = FakeWorker::new();
            worker.push(move |_| {
                first_running.send(()).unwrap();
                first_may_end.recv().unwrap();
                None
            });
            desk.run(&worker)
        });
        first_is_running.recv().unwrap();
        d.control("pause", "pause");
        d.control("resume", "resume");
        let second = scope.spawn(move || {
            let worker = FakeWorker::new();
            worker.push(move |a| {
                second_running.send(a.generation).unwrap();
                second_may_end.recv().unwrap();
                None
            });
            desk.run(&worker)
        });
        assert_eq!(second_is_running.recv().unwrap(), 2);
        let_first_end.send(()).unwrap();
        let first = first.join().unwrap();
        let_second_end.send(()).unwrap();
        assert_eq!(first, Ok(Step::Late(d.work.clone())));
        assert_eq!(second.join().unwrap(), Ok(Step::Finished(d.work.clone())));
    });
}

fn a_question() -> WorkerReply {
    WorkerReply::Question(sandy_core::work::menu::Question::UnclearOperation {
        text: "test".into(),
    })
}

#[test]
fn a_late_question_or_failure_after_stop_changes_nothing() {
    for reply in [a_question(), WorkerReply::Failed] {
        let d = Desk::new("Change banana bread to 48,000");
        let worker = FakeWorker::new();
        worker.push(|_| {
            d.control("stop", "stop");
            Some(reply)
        });
        assert_eq!(d.run(&worker), Ok(Step::Late(d.work.clone())));
        assert_eq!(d.item()["state"], "stopped");
        assert_eq!(d.number("SELECT count(*) FROM clarifications"), 0);
        assert_eq!(d.number("SELECT failures FROM work_jobs"), 0);
    }
}

#[test]
fn a_withdrawn_session_cannot_record_anything() {
    let withdraw = |d: &Desk| {
        d.db()
            .execute("UPDATE workspace SET authority_generation='2'", [])
            .unwrap();
    };
    for reply in [Some(a_question()), Some(WorkerReply::Failed), None] {
        let d = Desk::new("Change banana bread to 48,000");
        let worker = FakeWorker::new();
        worker.push(|_| {
            withdraw(&d);
            reply
        });
        assert_eq!(d.run(&worker), Err(RefusalCode::Expired));
        assert_eq!(d.number("SELECT count(*) FROM clarifications"), 0);
        assert_eq!(d.number("SELECT failures FROM work_jobs"), 0);
        assert_eq!(
            d.number("SELECT count(*) FROM attempts WHERE proposal IS NOT NULL"),
            0
        );
    }
    struct Withdrawing<'a>(&'a Desk);
    impl sandy_core::ports::Documents for Withdrawing<'_> {
        fn read(&self, id: &str) -> Option<Vec<u8>> {
            self.0
                .db()
                .execute("UPDATE workspace SET authority_generation='2'", [])
                .unwrap();
            self.0.docs.read(id)
        }
    }
    let d = Desk::new("Change banana bread to 48,000");
    assert_eq!(
        run_next(
            &d.workspace,
            &Session::owner,
            &FakeWorker::new(),
            &Withdrawing(&d)
        ),
        Err(RefusalCode::Expired)
    );
    assert_eq!(d.number("SELECT count(*) FROM attempts"), 0);
}

#[test]
fn a_job_needs_the_work_channel() {
    let d = Desk::new("Change banana bread to 48,000");
    d.db().execute("INSERT INTO work(id,message_id,channel_id,state,revision) SELECT 'other',message_id,channel_id,'pending',revision FROM work WHERE id=?1", [&d.work]).unwrap();
    d.private("other");
    assert_eq!(
        d.workspace.add_menu_job(
            &Session::owner(),
            "other",
            &MenuJob {
                source_id: "bakery".into(),
                title: "Menu".into(),
                language: "en".into(),
                lane: Lane::Interactive,
                uses: vec![],
            },
        ),
        Err(RefusalCode::Unavailable)
    );
}

#[test]
fn a_closed_or_replaced_workspace_does_no_work() {
    let d = Desk::new("Change banana bread to 48,000");
    d.db()
        .execute(
            "UPDATE workspace SET ownership_generation=ownership_generation+1",
            [],
        )
        .unwrap();
    assert_eq!(d.run(&FakeWorker::new()), Err(RefusalCode::Unavailable));
    assert_eq!(d.number("SELECT count(*) FROM attempts"), 0);

    let d = Desk::new("Change banana bread to 48,000");
    d.workspace.close();
    assert_eq!(d.run(&FakeWorker::new()), Err(RefusalCode::Unavailable));
    assert_eq!(d.number("SELECT count(*) FROM attempts"), 0);

    let d = Desk::new("Change banana bread to 48,000");
    let worker = FakeWorker::new();
    worker.push(|_| {
        d.workspace.close();
        None
    });
    assert_eq!(d.run(&worker), Err(RefusalCode::Unavailable));
    assert_eq!(d.number("SELECT count(*) FROM results"), 0);
}

#[test]
fn a_lease_check_does_not_need_the_write_lock() {
    let d = Desk::new("Change banana bread to 48,000");
    let worker = FakeWorker::new();
    worker.push_cancellable(|_, cancel| {
        let other = d.db();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(!cancel.cancelled());
        other.execute_batch("ROLLBACK").unwrap();
        None
    });
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
}

#[test]
fn a_job_this_host_does_not_know_is_left_alone() {
    let d = Desk::new("Change banana bread to 48,000");
    d.db()
        .execute("UPDATE work_jobs SET operation='compare_quotes'", [])
        .unwrap();
    let worker = FakeWorker::new();
    assert_eq!(d.run(&worker), Ok(Step::Idle));
    assert_eq!(worker.runs.get(), 0);
}

fn decode_base64(input: &str) -> Vec<u8> {
    let val = |b: u8| -> u8 {
        match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("bad base64 byte {b}"),
        }
    };
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let a = val(bytes[i]);
        let b = val(bytes[i + 1]);
        out.push((a << 2) | (b >> 4));
        if bytes[i + 2] != b'=' {
            let c = val(bytes[i + 2]);
            out.push((b << 4) | (c >> 2));
            if bytes[i + 3] != b'=' {
                let d = val(bytes[i + 3]);
                out.push((c << 6) | d);
            }
        }
        i += 4;
    }
    out
}

fn add_work_job(
    workspace: &Workspace,
    session: &Session,
    channel: &str,
    tag: &str,
    text: &str,
    job: &MenuJob,
) -> String {
    let req = json!({
        "protocol": {"major": 1, "minor": 0},
        "operation": "SubmitMessage",
        "commandId": format!("cmd-{tag}"),
        "authorityGeneration": "1",
        "channelId": channel,
        "clientMessageId": format!("msg-{tag}"),
        "draft": {"draftId": format!("d-{tag}"), "revision": "1"},
        "parts": [{"kind": "text", "text": text, "marks": []}],
    });
    let reply = serde_json::to_value(workspace.submit(session, &serde_json::to_vec(&req).unwrap()))
        .unwrap();
    assert_eq!(reply["status"], "ok", "{reply}");
    let message_id = reply["receipt"]["message"]["messageId"]
        .as_str()
        .unwrap()
        .to_string();
    workspace
        .attach_work(&message_id, Interpretation::Outcomes(vec![None]))
        .unwrap();
    let view = serde_json::to_value(workspace.query(
        session,
        Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    let work_id = view["view"]["work"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["messageId"] == message_id)
        .unwrap()["workId"]
        .as_str()
        .unwrap()
        .to_string();
    workspace.add_menu_job(session, &work_id, job).unwrap();
    work_id
}

fn work_item(workspace: &Workspace, session: &Session, work_id: &str) -> Value {
    let view = serde_json::to_value(workspace.query(
        session,
        Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    view["view"]["work"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["workId"] == work_id)
        .unwrap()
        .clone()
}

fn work_result_versions(db: &rusqlite::Connection, work_id: &str) -> Vec<(String, String)> {
    let mut stmt = db
        .prepare("SELECT id, version FROM results WHERE work_id=?1 ORDER BY rowid")
        .unwrap();
    stmt.query_map([work_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn open_work_result(
    workspace: &Workspace,
    session: &Session,
    result_id: &str,
    version: &str,
) -> (Value, Vec<u8>) {
    let reply = serde_json::to_value(workspace.query(
        session,
        Query::OpenResult {
            result_id: result_id.into(),
            version: version.into(),
        },
    ))
    .unwrap();
    assert_eq!(reply["status"], "ok", "{reply}");
    let size = reply["result"]["artifact"]["size"].as_u64().unwrap();
    let mut bytes = Vec::with_capacity(size as usize);
    let mut offset = 0u64;
    while offset < size {
        let length = (size - offset).min(32768);
        let chunk = serde_json::to_value(workspace.query(
            session,
            Query::ReadArtifact {
                result_id: result_id.into(),
                version: version.into(),
                offset,
                length,
            },
        ))
        .unwrap();
        assert_eq!(chunk["status"], "ok", "{chunk}");
        let decoded = decode_base64(chunk["data"].as_str().unwrap());
        offset += decoded.len() as u64;
        bytes.extend_from_slice(&decoded);
    }
    (reply["result"].clone(), bytes)
}

fn run_until_idle(
    workspace: &Workspace,
    session: &dyn Fn() -> Session,
    worker: &FakeWorker<'_>,
    docs: &Folder,
) -> Vec<Step> {
    let mut steps = Vec::new();
    loop {
        match run_next(workspace, session, worker, docs).unwrap() {
            Step::Idle => return steps,
            step => steps.push(step),
        }
    }
}

fn write_bakery_copy(docs: &Folder, name: &str) {
    std::fs::write(
        docs.0.join(name),
        include_bytes!("../../../tests/fixtures/menu/bakery.csv"),
    )
    .unwrap();
}

fn snapshot_work(
    db: &rusqlite::Connection,
    ids: &[&str],
) -> Vec<(String, String, String, Option<String>)> {
    ids.iter()
        .map(|id| {
            let (state, rev, reason): (String, String, Option<String>) = db
                .query_row(
                    "SELECT state, revision, reason FROM work WHERE id=?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            (id.to_string(), state, rev, reason)
        })
        .collect()
}

fn assert_no_duplicate_results(db: &rusqlite::Connection) {
    let mut stmt = db
        .prepare("SELECT work_id, direction_revision, attempt_id FROM results WHERE attempt_id IS NOT NULL")
        .unwrap();
    let rows: Vec<(String, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    for (work_id, dir_rev, attempt_id) in rows {
        let mut inp = db
            .prepare("SELECT kind, reference, revision FROM attempt_inputs WHERE attempt_id=?1 AND kind IN ('source','direction','decision') ORDER BY kind, reference")
            .unwrap();
        let inputs: Vec<(String, String, String)> = inp
            .query_map([&attempt_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(
            seen.insert((work_id.clone(), dir_rev.clone(), inputs)),
            "duplicate result for {work_id} at direction {dir_rev}"
        );
    }
}

#[test]
fn keeps_the_cover_and_rejects_the_old_schedule() {
    use sandy_core::work::impact::{InputKind, Purpose};
    use sandy_host::workspace::Use;

    let launch = launch::Launch::new(true);
    let temp = launch.temp;
    let clock = launch.clock;
    let docs = Folder(temp.path().join("documents"));
    std::fs::create_dir(&docs.0).unwrap();
    for name in [
        "cover.csv",
        "chapter.csv",
        "menu.csv",
        "flyer.csv",
        "schedule.csv",
    ] {
        write_bakery_copy(&docs, name);
    }
    let flyer_original = std::fs::read(docs.0.join("flyer.csv")).unwrap();

    let full = launch::owner();
    let cover = add_work_job(
        &launch.workspace,
        &full,
        "book",
        "cover",
        "Change banana bread to 48,000",
        &MenuJob {
            source_id: "cover.csv".into(),
            title: "Cover".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![],
        },
    );
    let chapter = add_work_job(
        &launch.workspace,
        &full,
        "book",
        "chapter",
        "Change brownies to 31,000",
        &MenuJob {
            source_id: "chapter.csv".into(),
            title: "Chapter".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![Use {
                kind: InputKind::Decision,
                reference: "launch".into(),
                purpose: Purpose::Mention,
            }],
        },
    );
    let menu = add_work_job(
        &launch.workspace,
        &full,
        "general",
        "menu",
        "Make the menu",
        &MenuJob {
            source_id: "menu.csv".into(),
            title: "Menu".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![],
        },
    );
    let flyer = add_work_job(
        &launch.workspace,
        &full,
        "general",
        "flyer",
        "Make the menu",
        &MenuJob {
            source_id: "flyer.csv".into(),
            title: "Flyer".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![],
        },
    );

    let first_worker = FakeWorker::new();
    let steps = run_until_idle(&launch.workspace, &launch::owner, &first_worker, &docs);
    assert_eq!(steps.len(), 4);
    assert_eq!(first_worker.runs.get(), 4);
    for id in [&cover, &chapter, &menu, &flyer] {
        assert_eq!(work_item(&launch.workspace, &full, id)["state"], "finished");
    }

    let db_path = temp.path().join("workspace/state/workspace.db");
    let db = rusqlite::Connection::open(&db_path).unwrap();
    let cover_v1_ref = work_result_versions(&db, &cover)[0].clone();
    let (_, cover_v1_bytes) = open_work_result(&launch.workspace, &full, &cover_v1_ref.0, "1");

    let schedule = add_work_job(
        &launch.workspace,
        &full,
        "book",
        "schedule",
        "Make the menu",
        &MenuJob {
            source_id: "schedule.csv".into(),
            title: "Schedule".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![Use {
                kind: InputKind::Direction,
                reference: "book".into(),
                purpose: Purpose::Basis,
            }],
        },
    );

    let lost_app = std::cell::Cell::new(false);
    let session = || {
        if lost_app.get() {
            launch::granted(&["general", "store", "book", "home"])
        } else {
            launch::owner()
        }
    };
    let overview = serde_json::to_value(launch.workspace.query(
        &full,
        Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    let scope = overview["view"]["questions"][0]["scopeRef"]
        .as_str()
        .unwrap()
        .to_string();
    let answer = json!({
        "protocol": {"major": 1, "minor": 0},
        "operation": "AnswerDecision",
        "commandId": "split-launch",
        "authorityGeneration": "1",
        "decisionId": "launch",
        "expectedRevision": "1",
        "scopeRef": scope,
        "choiceId": "feb-26",
        "value": launch::date(26),
        "included": ["store", "app"],
        "exceptions": [{"kind": "detach", "workRef": "book", "value": {"kind": "month", "year": 2027, "month": 4}}],
    });
    let ws_ref = &launch.workspace;
    let docs_path = docs.0.clone();
    let clock_ref = &clock;
    let lost_app_ref = &lost_app;
    let full_ref = &full;
    first_worker.push(move |_| {
        let reply =
            serde_json::to_value(ws_ref.submit(full_ref, &serde_json::to_vec(&answer).unwrap()))
                .unwrap();
        assert_eq!(reply["status"], "ok", "{reply}");
        clock_ref
            .0
            .fetch_add(90 * 24 * 60 * 60 * 1000, Ordering::SeqCst);
        let menu_path = docs_path.join("menu.csv");
        let updated = std::fs::read_to_string(&menu_path)
            .unwrap()
            .replace("18000", "21000");
        std::fs::write(menu_path, updated).unwrap();
        std::fs::remove_file(docs_path.join("flyer.csv")).unwrap();
        lost_app_ref.set(true);
        None
    });
    let late = run_next(&launch.workspace, &session, &first_worker, &docs).unwrap();
    assert_eq!(late, Step::Late(schedule.clone()));
    assert!(work_result_versions(&db, &schedule).is_empty());
    let first_runs = first_worker.runs.get();
    drop(first_worker);
    drop(launch.workspace);

    let reopened = open_workspace_with_ids(
        &temp.path().join("workspace"),
        clock.clone(),
        Ids(AtomicU64::new(1), "reopened_"),
    )
    .unwrap();
    let before_recheck = snapshot_work(&db, &["store", "app", "home"]);
    let narrow = launch::granted(&["general", "store", "book", "home"]);
    let second_worker = FakeWorker::new();
    let _ = run_until_idle(&reopened, &|| narrow.clone(), &second_worker, &docs);

    // First RED assertion: before piece 5, chapter stays finished after the split.
    assert_eq!(
        work_item(&reopened, &narrow, &chapter)["state"],
        "needs_review"
    );
    let chapter_v1_ref = work_result_versions(&db, &chapter)[0].clone();
    let chapter_v1 = serde_json::to_value(reopened.query(
        &narrow,
        Query::OpenResult {
            result_id: chapter_v1_ref.0,
            version: "1".into(),
        },
    ))
    .unwrap();
    assert_eq!(chapter_v1["code"], "unavailable");

    assert_eq!(work_item(&reopened, &narrow, &cover)["state"], "finished");
    assert_eq!(work_result_versions(&db, &cover).len(), 1);
    let (cover_now, cover_now_bytes) = open_work_result(&reopened, &narrow, &cover_v1_ref.0, "1");
    assert_eq!(cover_now["status"], "checked");
    assert_eq!(cover_now["current"], true);
    assert_eq!(cover_now_bytes, cover_v1_bytes);
    let cover_attempts: i64 = db
        .query_row(
            "SELECT count(*) FROM attempts WHERE work_id=?1",
            [&cover],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cover_attempts, 1);

    // Schedule made once for Book's new direction revision, current.
    assert_eq!(
        work_item(&reopened, &narrow, &schedule)["state"],
        "finished"
    );
    let schedule_versions = work_result_versions(&db, &schedule);
    assert_eq!(schedule_versions.len(), 1);
    let (sched_v1, _) = open_work_result(&reopened, &narrow, &schedule_versions[0].0, "1");
    assert_eq!(sched_v1["status"], "checked");
    assert_eq!(sched_v1["current"], true);
    let book_rev: String = db
        .query_row("SELECT revision FROM work WHERE id='book'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let sched_dir_rev: String = db
        .query_row(
            "SELECT i.revision FROM results r JOIN attempt_inputs i ON i.attempt_id=r.attempt_id AND i.kind='direction' AND i.reference='book' WHERE r.work_id=?1",
            [&schedule],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(sched_dir_rev, book_rev);

    // Menu version 2 has the new price, version 1 historical.
    assert_eq!(work_item(&reopened, &narrow, &menu)["state"], "finished");
    let menu_versions = work_result_versions(&db, &menu);
    assert_eq!(menu_versions.len(), 2);
    let (menu_v1, _) = open_work_result(&reopened, &narrow, &menu_versions[0].0, "1");
    let (menu_v2, menu_v2_bytes) = open_work_result(&reopened, &narrow, &menu_versions[1].0, "2");
    assert_eq!(menu_v1["status"], "historical");
    assert_eq!(menu_v1["current"], false);
    assert_eq!(menu_v2["status"], "checked");
    assert_eq!(menu_v2["current"], true);
    assert_eq!(
        sandy_host::files::inspect_pdf::inspect_pdf(&menu_v2_bytes)
            .unwrap()
            .rows[2]
            .amount,
        "Rp21.000"
    );

    // Flyer needs review with input_hidden.
    let flyer_item = work_item(&reopened, &narrow, &flyer);
    assert_eq!(flyer_item["state"], "needs_review");
    assert_eq!(flyer_item["reason"], "input_hidden");

    // Store, App and Home are untouched by the recheck.
    assert_eq!(
        snapshot_work(&db, &["store", "app", "home"]),
        before_recheck
    );

    // Total worker runs = 7 (4 initial + 1 late schedule + 1 new schedule + 1 new menu).
    assert_eq!(first_runs + second_worker.runs.get(), 7);
    assert_no_duplicate_results(&db);

    // Restore the flyer file and channel app (returning launch visibility).
    std::fs::write(docs.0.join("flyer.csv"), flyer_original).unwrap();
    let third_worker = FakeWorker::new();
    let restored_steps = run_until_idle(&reopened, &launch::owner, &third_worker, &docs);
    assert!(restored_steps.is_empty());
    assert_eq!(third_worker.runs.get(), 0);
    let flyer_after = work_item(&reopened, &full, &flyer);
    assert_eq!(flyer_after["state"], "finished");
    assert!(flyer_after.get("reason").is_none());
    let chapter_after = work_item(&reopened, &full, &chapter);
    assert_eq!(chapter_after["state"], "needs_review");
    assert_eq!(chapter_after["reason"], "wording_check");

    // Owner resumes chapter: one more run, finished and current.
    let resume = json!({
        "protocol": {"major": 1, "minor": 0},
        "operation": "ControlWork",
        "commandId": "resume-chapter",
        "authorityGeneration": "1",
        "workId": chapter,
        "expectedRevision": chapter_after["revision"],
        "control": "resume",
    });
    let resume_reply =
        serde_json::to_value(reopened.submit(&full, &serde_json::to_vec(&resume).unwrap()))
            .unwrap();
    assert_eq!(resume_reply["status"], "ok", "{resume_reply}");
    let after_resume = run_until_idle(&reopened, &launch::owner, &third_worker, &docs);
    assert_eq!(after_resume, vec![Step::Finished(chapter.clone())]);
    assert_eq!(third_worker.runs.get(), 1);
    assert_eq!(work_item(&reopened, &full, &chapter)["state"], "finished");
    let chapter_v2_ref = work_result_versions(&db, &chapter)[1].clone();
    let (chapter_v2, _) = open_work_result(&reopened, &full, &chapter_v2_ref.0, "2");
    assert_eq!(chapter_v2["status"], "checked");
    assert_eq!(chapter_v2["current"], true);
}

#[test]
fn a_split_does_not_tell_how_many_channels_it_touched() {
    let general_revision = |three_channels: bool| {
        let f = launch::Launch::new(true);
        let owner = launch::owner();
        if !three_channels {
            f.db()
                .execute(
                    "DELETE FROM decision_memberships WHERE decision_id='launch' AND work_id IN ('app','book')",
                    [],
                )
                .unwrap();
        }
        let overview = f.overview(&owner);
        let scope = overview["view"]["questions"][0]["scopeRef"]
            .as_str()
            .unwrap()
            .to_string();
        let answer = if three_channels {
            f.answer(&owner, &scope, "split")
        } else {
            json!({
                "protocol": {"major": 1, "minor": 0},
                "operation": "AnswerDecision",
                "commandId": "split",
                "authorityGeneration": "1",
                "decisionId": "launch",
                "expectedRevision": "1",
                "scopeRef": scope,
                "choiceId": "feb-26",
                "value": launch::date(26),
                "included": ["store"],
                "exceptions": [],
            })
        };
        assert_eq!(f.send(&owner, &answer)["status"], "ok");
        f.overview(&launch::granted(&["general"]))["view"]["revision"].clone()
    };
    assert_eq!(general_revision(false), general_revision(true));
}

#[test]
fn a_second_change_leaves_book_alone() {
    use sandy_core::work::impact::{InputKind, Purpose};
    use sandy_host::workspace::Use;

    let f = launch::Launch::new(true);
    let owner = launch::owner();
    let docs = Folder(f.temp.path().join("documents"));
    std::fs::create_dir(&docs.0).unwrap();
    write_bakery_copy(&docs, "cover.csv");
    write_bakery_copy(&docs, "schedule.csv");

    let view = f.overview(&owner);
    let scope = view["view"]["questions"][0]["scopeRef"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        f.send(&owner, &f.answer(&owner, &scope, "split"))["status"],
        "ok"
    );

    let cover = add_work_job(
        &f.workspace,
        &owner,
        "book",
        "cover",
        "Make the menu",
        &MenuJob {
            source_id: "cover.csv".into(),
            title: "Cover".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![],
        },
    );
    let schedule = add_work_job(
        &f.workspace,
        &owner,
        "book",
        "schedule",
        "Make the menu",
        &MenuJob {
            source_id: "schedule.csv".into(),
            title: "Schedule".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![Use {
                kind: InputKind::Direction,
                reference: "book".into(),
                purpose: Purpose::Basis,
            }],
        },
    );
    let worker = FakeWorker::new();
    assert_eq!(
        run_until_idle(&f.workspace, &launch::owner, &worker, &docs).len(),
        2
    );
    assert_eq!(worker.runs.get(), 2);

    let after_split = f.overview(&owner);
    let launch_decision = after_split["view"]["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["decisionId"] == "launch")
        .unwrap();
    let store_rev: String = f
        .db()
        .query_row("SELECT revision FROM work WHERE id='store'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let revise = json!({
        "protocol": {"major": 1, "minor": 0},
        "operation": "ReviseDirection",
        "commandId": "march-5",
        "authorityGeneration": "1",
        "directionRef": "store",
        "expectedRevision": store_rev,
        "scopeRef": launch_decision["scopeRef"],
        "change": launch::march(5),
    });
    assert_eq!(f.send(&owner, &revise)["status"], "ok");

    assert_eq!(f.value("store"), launch::march(5));
    assert_eq!(f.value("app"), launch::march(5));
    assert_eq!(
        f.value("book"),
        json!({"kind": "month", "year": 2027, "month": 4})
    );
    let active_book: i64 = f
        .db()
        .query_row(
            "SELECT count(*) FROM decision_memberships WHERE decision_id='launch' AND work_id='book' AND end_revision IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(active_book, 0);

    let second = FakeWorker::new();
    assert!(run_until_idle(&f.workspace, &launch::owner, &second, &docs).is_empty());
    assert_eq!(second.runs.get(), 0);
    let db = f.db();
    for id in [&cover, &schedule] {
        assert_eq!(work_item(&f.workspace, &owner, id)["state"], "finished");
        let res_ref = work_result_versions(&db, id)[0].clone();
        let (res, _) = open_work_result(&f.workspace, &owner, &res_ref.0, "1");
        assert_eq!(res["status"], "checked");
        assert_eq!(res["current"], true);
    }
}

#[test]
fn a_dependency_changed_during_the_run_keeps_the_candidate_aside() {
    use sandy_core::work::impact::{InputKind, Purpose};
    use sandy_host::workspace::Use;

    let f = launch::Launch::new(true);
    let owner = launch::owner();
    let docs = Folder(f.temp.path().join("documents"));
    std::fs::create_dir(&docs.0).unwrap();
    write_bakery_copy(&docs, "schedule.csv");

    let schedule = add_work_job(
        &f.workspace,
        &owner,
        "book",
        "schedule",
        "Make the menu",
        &MenuJob {
            source_id: "schedule.csv".into(),
            title: "Schedule".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![Use {
                kind: InputKind::Direction,
                reference: "book".into(),
                purpose: Purpose::Basis,
            }],
        },
    );

    let view = f.overview(&owner);
    let scope = view["view"]["questions"][0]["scopeRef"]
        .as_str()
        .unwrap()
        .to_string();
    let answer = f.answer(&owner, &scope, "split-in-time");
    let worker = FakeWorker::new();
    let ws_ref = &f.workspace;
    let owner_ref = &owner;
    worker.push(move |_| {
        let reply =
            serde_json::to_value(ws_ref.submit(owner_ref, &serde_json::to_vec(&answer).unwrap()))
                .unwrap();
        assert_eq!(reply["status"], "ok", "{reply}");
        None
    });
    assert_eq!(
        run_next(&f.workspace, &launch::owner, &worker, &docs),
        Ok(Step::Unfinished(schedule.clone()))
    );

    let db = f.db();
    let versions = work_result_versions(&db, &schedule);
    assert_eq!(versions.len(), 1);
    let (candidate, candidate_bytes) = open_work_result(&f.workspace, &owner, &versions[0].0, "1");
    assert_eq!(candidate["status"], "incomplete");
    assert_eq!(candidate["current"], false);
    assert!(!candidate_bytes.is_empty());
    let check = candidate["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "inputs_unchanged")
        .unwrap();
    assert_eq!(check["outcome"], "fail");
    assert_eq!(check["evidence"]["expected"], "0");
    assert_eq!(check["evidence"]["found"], "1");
    let current_count: i64 = db
        .query_row(
            "SELECT count(*) FROM current_results WHERE work_id=?1",
            [&schedule],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(current_count, 0);

    assert_eq!(
        run_next(&f.workspace, &launch::owner, &worker, &docs),
        Ok(Step::Finished(schedule.clone()))
    );
    let new_versions = work_result_versions(&db, &schedule);
    assert_eq!(new_versions.len(), 2);
    let (final_res, _) = open_work_result(&f.workspace, &owner, &new_versions[1].0, "2");
    assert_eq!(final_res["status"], "checked");
    assert_eq!(final_res["current"], true);
}

#[test]
fn a_restored_file_needs_no_new_run() {
    let d = Desk::new("Make the menu");
    let worker = FakeWorker::new();
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
    assert_eq!(worker.runs.get(), 1);

    let path = d.docs.0.join("bakery");
    let original = std::fs::read(&path).unwrap();
    let altered = std::fs::read_to_string(&path)
        .unwrap()
        .replace("18000", "21000");

    // Hold the background slot busy with a second job while editing and restoring bakery.
    std::fs::write(d.docs.0.join("blocker.csv"), &original).unwrap();
    let blocker = add_work_job(
        &d.workspace,
        &Session::owner(),
        "general",
        "blocker",
        "Make the menu",
        &MenuJob {
            source_id: "blocker.csv".into(),
            title: "Blocker".into(),
            language: "en".into(),
            lane: Lane::Background,
            uses: vec![],
        },
    );

    let nested = FakeWorker::new();
    let blocker_worker = FakeWorker::new();
    let desk_ref = &d;
    let path_ref = &path;
    let original_ref = &original;
    blocker_worker.push(move |_| {
        std::fs::write(path_ref, altered).unwrap();
        assert_eq!(desk_ref.run(&nested), Ok(Step::Idle));
        assert_eq!(desk_ref.item()["state"], "changed");
        assert_eq!(desk_ref.item()["reason"], "input_changed");
        let (stale, _) = desk_ref.result("1");
        assert_eq!(stale["status"], "historical");
        assert_eq!(stale["current"], false);

        std::fs::write(path_ref, original_ref).unwrap();
        assert_eq!(desk_ref.run(&nested), Ok(Step::Idle));
        assert_eq!(nested.runs.get(), 0);
        assert_eq!(desk_ref.item()["state"], "finished");
        let (restored, _) = desk_ref.result("1");
        assert_eq!(restored["status"], "checked");
        assert_eq!(restored["current"], true);
        None
    });
    assert_eq!(d.run(&blocker_worker), Ok(Step::Finished(blocker)));
    assert_eq!(d.run(&worker), Ok(Step::Idle));
    assert_eq!(worker.runs.get(), 1);
    assert_eq!(d.item()["state"], "finished");
    assert!(d.item().get("reason").is_none());
}

#[test]
fn a_paused_or_stopped_result_stays_put() {
    for control in ["pause", "stop"] {
        let d = Desk::new("Make the menu");
        assert_eq!(
            d.run(&FakeWorker::new()),
            Ok(Step::Finished(d.work.clone()))
        );
        d.revise("Change banana bread to 48,000");
        let expected_state = if control == "pause" {
            "paused"
        } else {
            "stopped"
        };
        assert_eq!(
            d.control(control, control)["receipt"]["work"][0]["state"],
            expected_state
        );
        d.edit_source("18000", "21000");
        let worker = FakeWorker::new();
        assert_eq!(d.run(&worker), Ok(Step::Idle));
        assert_eq!(worker.runs.get(), 0);
        assert_eq!(d.item()["state"], expected_state);
        let standing: String = d
            .db()
            .query_row(
                "SELECT standing FROM current_results WHERE work_id=?1",
                [&d.work],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(standing, "redo");
        let (res, bytes) = d.result("1");
        assert_eq!(res["status"], "historical");
        assert_eq!(res["current"], false);
        assert!(!bytes.is_empty());
    }
}

#[test]
fn a_job_can_only_use_what_the_session_sees() {
    use sandy_core::work::impact::{InputKind, Purpose};
    use sandy_host::workspace::Use;

    let f = launch::Launch::new(true);
    let owner = launch::owner();
    let narrow = launch::granted(&["general", "book"]);

    let msg = json!({
        "protocol": {"major": 1, "minor": 0},
        "operation": "SubmitMessage",
        "commandId": "job-msg",
        "authorityGeneration": "1",
        "channelId": "book",
        "clientMessageId": "job-msg-1",
        "draft": {"draftId": "d-job", "revision": "1"},
        "parts": [{"kind": "text", "text": "Make the menu", "marks": []}],
    });
    let reply = f.send(&owner, &msg);
    let message_id = reply["receipt"]["message"]["messageId"]
        .as_str()
        .unwrap()
        .to_string();
    f.workspace
        .attach_work(&message_id, Interpretation::Outcomes(vec![None]))
        .unwrap();
    let work_id = f.overview(&owner)["view"]["work"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["messageId"] == message_id)
        .unwrap()["workId"]
        .as_str()
        .unwrap()
        .to_string();

    let job = |uses: Vec<Use>| MenuJob {
        source_id: "bakery".into(),
        title: "Menu".into(),
        language: "en".into(),
        lane: Lane::Interactive,
        uses,
    };

    let hidden = f.workspace.add_menu_job(
        &narrow,
        &work_id,
        &job(vec![Use {
            kind: InputKind::Decision,
            reference: "launch".into(),
            purpose: Purpose::Mention,
        }]),
    );
    let unknown = f.workspace.add_menu_job(
        &narrow,
        &work_id,
        &job(vec![Use {
            kind: InputKind::Decision,
            reference: "does_not_exist".into(),
            purpose: Purpose::Mention,
        }]),
    );
    assert_eq!(hidden, Err(RefusalCode::Unavailable));
    assert_eq!(hidden, unknown);

    let own = f.workspace.add_menu_job(
        &owner,
        &work_id,
        &job(vec![Use {
            kind: InputKind::Direction,
            reference: work_id.clone(),
            purpose: Purpose::Basis,
        }]),
    );
    assert_eq!(own, Err(RefusalCode::InvalidRequest));

    let repeated = f.workspace.add_menu_job(
        &owner,
        &work_id,
        &job(vec![
            Use {
                kind: InputKind::Decision,
                reference: "launch".into(),
                purpose: Purpose::Basis,
            },
            Use {
                kind: InputKind::Decision,
                reference: "launch".into(),
                purpose: Purpose::Mention,
            },
        ]),
    );
    assert_eq!(repeated, Err(RefusalCode::InvalidRequest));

    let source_in_uses = f.workspace.add_menu_job(
        &owner,
        &work_id,
        &job(vec![Use {
            kind: InputKind::Source,
            reference: "other".into(),
            purpose: Purpose::Basis,
        }]),
    );
    assert_eq!(source_in_uses, Err(RefusalCode::InvalidRequest));

    assert_eq!(f.count("work_jobs"), 0);
    assert_eq!(f.count("work_inputs"), 0);
}

#[test]
fn a_quiet_recheck_writes_nothing() {
    use sandy_core::work::impact::{InputKind, Purpose};
    use sandy_host::workspace::Use;

    let f = launch::Launch::new(true);
    let owner = launch::owner();
    let docs = Folder(f.temp.path().join("documents"));
    std::fs::create_dir(&docs.0).unwrap();
    write_bakery_copy(&docs, "schedule.csv");
    write_bakery_copy(&docs, "chapter.csv");

    let _schedule = add_work_job(
        &f.workspace,
        &owner,
        "book",
        "schedule",
        "Make the menu",
        &MenuJob {
            source_id: "schedule.csv".into(),
            title: "Schedule".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![Use {
                kind: InputKind::Direction,
                reference: "book".into(),
                purpose: Purpose::Basis,
            }],
        },
    );
    let _chapter = add_work_job(
        &f.workspace,
        &owner,
        "book",
        "chapter",
        "Make the menu",
        &MenuJob {
            source_id: "chapter.csv".into(),
            title: "Chapter".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![Use {
                kind: InputKind::Decision,
                reference: "launch".into(),
                purpose: Purpose::Mention,
            }],
        },
    );
    let worker = FakeWorker::new();
    assert_eq!(
        run_until_idle(&f.workspace, &launch::owner, &worker, &docs).len(),
        2
    );

    let db = f.db();
    let before: i64 = db
        .pragma_query_value(None, "data_version", |r| r.get(0))
        .unwrap();
    for _ in 0..20 {
        assert_eq!(
            run_next(&f.workspace, &launch::owner, &worker, &docs),
            Ok(Step::Idle)
        );
    }
    let after: i64 = db
        .pragma_query_value(None, "data_version", |r| r.get(0))
        .unwrap();
    assert_eq!(before, after);
}

#[test]
fn a_failed_answer_moves_no_dependent() {
    use sandy_core::work::impact::{InputKind, Purpose};
    use sandy_host::workspace::Use;

    let f = launch::Launch::new(true);
    let owner = launch::owner();
    let docs = Folder(f.temp.path().join("documents"));
    std::fs::create_dir(&docs.0).unwrap();
    write_bakery_copy(&docs, "cover.csv");
    write_bakery_copy(&docs, "schedule.csv");
    write_bakery_copy(&docs, "chapter.csv");

    let cover = add_work_job(
        &f.workspace,
        &owner,
        "book",
        "cover",
        "Make the menu",
        &MenuJob {
            source_id: "cover.csv".into(),
            title: "Cover".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![],
        },
    );
    let schedule = add_work_job(
        &f.workspace,
        &owner,
        "book",
        "schedule",
        "Make the menu",
        &MenuJob {
            source_id: "schedule.csv".into(),
            title: "Schedule".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![Use {
                kind: InputKind::Direction,
                reference: "book".into(),
                purpose: Purpose::Basis,
            }],
        },
    );
    let chapter = add_work_job(
        &f.workspace,
        &owner,
        "book",
        "chapter",
        "Make the menu",
        &MenuJob {
            source_id: "chapter.csv".into(),
            title: "Chapter".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![Use {
                kind: InputKind::Decision,
                reference: "launch".into(),
                purpose: Purpose::Mention,
            }],
        },
    );
    let worker = FakeWorker::new();
    assert_eq!(
        run_until_idle(&f.workspace, &launch::owner, &worker, &docs).len(),
        3
    );

    let db = f.db();
    let standing = |id: &str| -> String {
        db.query_row(
            "SELECT standing FROM current_results WHERE work_id=?1",
            [id],
            |r| r.get(0),
        )
        .unwrap()
    };
    let deps_state = || {
        snapshot_work(&db, &[&cover, &schedule, &chapter])
            .into_iter()
            .map(|(id, state, rev, reason)| {
                let s = standing(&id);
                (id, state, rev, reason, s)
            })
            .collect::<Vec<_>>()
    };
    let before = deps_state();

    db.execute_batch(
        "CREATE TRIGGER fail_book BEFORE INSERT ON directions WHEN NEW.work_id='book' BEGIN SELECT RAISE(ABORT, 'injected failure'); END;",
    )
    .unwrap();
    let scope = f.overview(&owner)["view"]["questions"][0]["scopeRef"]
        .as_str()
        .unwrap()
        .to_string();
    let answer = f.answer(&owner, &scope, "split-retry");
    assert_eq!(f.send(&owner, &answer)["code"], "storage_unavailable");
    assert_eq!(deps_state(), before);

    db.execute_batch("DROP TRIGGER fail_book").unwrap();
    let reply = f.send(&owner, &answer);
    assert_eq!(reply["status"], "ok", "{reply}");
    assert_eq!(reply["receipt"]["applied"], json!(["store", "app"]));
    assert_eq!(reply["receipt"]["held"], json!(["book"]));

    assert_eq!(standing(&cover), "valid");
    assert_eq!(work_item(&f.workspace, &owner, &cover)["state"], "finished");

    assert_eq!(standing(&schedule), "redo");
    let sched_item = work_item(&f.workspace, &owner, &schedule);
    assert_eq!(sched_item["state"], "changed");
    assert_eq!(sched_item["reason"], "input_changed");

    assert_eq!(standing(&chapter), "review");
    let chap_item = work_item(&f.workspace, &owner, &chapter);
    assert_eq!(chap_item["state"], "needs_review");
    assert_eq!(chap_item["reason"], "wording_check");
}

fn edit_price(docs: &Folder, name: &str, from: &str, to: &str) {
    let path = docs.0.join(name);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(from));
    std::fs::write(path, text.replace(from, to)).unwrap();
}

/// Lets something happen after the host has read a file and before it uses it.
struct ReadThen<'a> {
    docs: &'a Folder,
    then: std::cell::RefCell<Option<Box<dyn FnOnce() + 'a>>>,
}
impl sandy_core::ports::Documents for ReadThen<'_> {
    fn read(&self, source_id: &str) -> Option<Vec<u8>> {
        let bytes = self.docs.read(source_id);
        let then = self.then.borrow_mut().take();
        if let Some(then) = then {
            then();
        }
        bytes
    }
}

#[test]
fn an_older_look_does_not_overrule_a_newer_one() {
    let d = Desk::new("Change banana bread to 48,000");
    let worker = FakeWorker::new();
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
    let older = ReadThen {
        docs: &d.docs,
        then: std::cell::RefCell::new(Some(Box::new(|| {
            edit_price(&d.docs, "bakery", "18000", "21000");
            assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
        }))),
    };
    assert_eq!(
        run_next(&d.workspace, &Session::owner, &worker, &older),
        Ok(Step::Idle)
    );
    assert_eq!(worker.runs.get(), 2);
    assert_eq!(d.counts().0, 2);
    assert_eq!(d.item()["state"], "finished");
    assert_eq!(d.result("2").0["current"], true);
}

/// Work in another channel that a menu can depend on.
fn add_other_work(d: &Desk, channel: &str, purpose: &str) {
    let db = d.db();
    db.execute(
        "INSERT OR IGNORE INTO channels SELECT ?1,id,?1 FROM workspace",
        [channel],
    )
    .unwrap();
    db.execute("INSERT INTO work(id,message_id,channel_id,state,revision) SELECT 'other',message_id,?1,'pending',revision FROM work WHERE id=?2", [channel, &d.work]).unwrap();
    db.execute(
        "INSERT INTO work_inputs VALUES(?1,'direction','other',?2)",
        [&d.work, purpose],
    )
    .unwrap();
}
fn change_other_work(d: &Desk) {
    d.db()
        .execute("UPDATE work SET revision='later' WHERE id='other'", [])
        .unwrap();
}

#[test]
fn a_file_edit_keeps_the_question_about_the_wording() {
    let d = Desk::new("Change banana bread to 48,000");
    add_other_work(&d, "general", "mention");
    let worker = FakeWorker::new();
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
    change_other_work(&d);
    assert_eq!(d.run(&worker), Ok(Step::Idle));
    assert_eq!(d.item()["reason"], "wording_check");

    edit_price(&d.docs, "bakery", "18000", "21000");
    assert_eq!(d.run(&worker), Ok(Step::Idle));
    assert_eq!(d.item()["state"], "needs_review");
    assert_eq!(d.item()["reason"], "wording_check");
    assert_eq!(d.result("1").0["current"], false);

    assert_eq!(d.control("resume", "resume")["status"], "ok");
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
    assert_eq!(d.amounts("2"), vec!["Rp48.000", "Rp30.000", "Rp21.000"]);
}

#[test]
fn a_correction_is_not_held_because_an_input_was_hidden_for_a_while() {
    let d = Desk::new("Change banana bread to 48,000");
    add_other_work(&d, "private", "mention");
    let worker = FakeWorker::new();
    let all = || launch::granted(&["general", "private"]);
    let look =
        |session: &dyn Fn() -> Session| run_next(&d.workspace, session, &worker, &d.docs).unwrap();
    assert_eq!(look(&all), Step::Finished(d.work.clone()));
    change_other_work(&d);
    d.revise("Change banana bread to 42,000");
    assert_eq!(look(&Session::owner), Step::Idle);
    assert_eq!(look(&all), Step::Finished(d.work.clone()));
    assert_eq!(d.amounts("2"), vec!["Rp42.000", "Rp30.000", "Rp18.000"]);
}

/// A menu in General that depends on the direction of the work at home.
fn launch_menu(f: &launch::Launch, purpose: sandy_core::work::impact::Purpose) -> (Folder, String) {
    use sandy_core::work::impact::InputKind;
    let docs = Folder(f.temp.path().join("documents"));
    std::fs::create_dir(&docs.0).unwrap();
    write_bakery_copy(&docs, "menu.csv");
    let work = add_work_job(
        &f.workspace,
        &launch::owner(),
        "general",
        "menu",
        "Make the menu",
        &MenuJob {
            source_id: "menu.csv".into(),
            title: "Menu".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: vec![sandy_host::workspace::Use {
                kind: InputKind::Direction,
                reference: "home".into(),
                purpose,
            }],
        },
    );
    (docs, work)
}
fn revise_home(f: &launch::Launch) {
    let owner = launch::owner();
    let item = work_item(&f.workspace, &owner, "home");
    let reply = f.send(
        &owner,
        &json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"home-later","authorityGeneration":"1","directionRef":"home","expectedRevision":item["revision"],"scopeRef":item["scopeRef"],"change":launch::march(5)}),
    );
    assert_eq!(reply["status"], "ok", "{reply}");
}

#[test]
fn a_device_without_the_channel_does_not_see_that_hidden_work_changed() {
    use sandy_core::work::impact::Purpose;
    for purpose in [Purpose::Basis, Purpose::Mention] {
        let f = launch::Launch::new(true);
        let (docs, work) = launch_menu(&f, purpose);
        let worker = FakeWorker::new();
        run_until_idle(&f.workspace, &launch::owner, &worker, &docs);
        let narrow = launch::granted(&["general"]);
        let id = work_result_versions(&f.db(), &work)[0].0.clone();
        let seen = || {
            let view = f.overview(&narrow)["view"].clone();
            let result = serde_json::to_value(f.workspace.query(
                &narrow,
                Query::OpenResult {
                    result_id: id.clone(),
                    version: "1".into(),
                },
            ))
            .unwrap();
            assert_eq!(result["code"], "unavailable");
            (
                view["revision"].clone(),
                work_item(&f.workspace, &narrow, &work),
                view["results"].clone(),
                result,
            )
        };
        let mut before = seen();
        before.1.as_object_mut().unwrap().remove("scopeRef");
        let full = f.overview(&launch::owner())["view"]["revision"].clone();
        let unchanged = |step: &str| {
            let mut now = seen();
            now.1.as_object_mut().unwrap().remove("scopeRef");
            assert_eq!(now, before, "{step}");
        };

        revise_home(&f);
        unchanged("after the hidden change");
        assert_ne!(f.overview(&launch::owner())["view"]["revision"], full);
        run_until_idle(&f.workspace, &launch::owner, &worker, &docs);
        unchanged("after the full device worked on it");
        assert_eq!(before.1["reason"], "input_hidden");
    }
}

#[test]
fn the_clock_alone_does_not_move_the_general_revision() {
    let f = launch::Launch::new(true);
    let seen = || f.overview(&launch::owner())["view"].clone();
    let scopes = |view: &Value| {
        (
            view["work"][0]["scopeRef"].clone(),
            view["questions"][0]["scopeRef"].clone(),
        )
    };
    let before = seen();
    f.clock.0.fetch_add(120_000, Ordering::SeqCst);
    let later = seen();
    let ((work, question), (new_work, new_question)) = (scopes(&before), scopes(&later));
    assert!(work.is_string() && question.is_string());
    assert!(work != new_work && question != new_question, "renewed");
    assert_eq!(later["revision"], before["revision"]);
    revise_home(&f);
    assert_ne!(seen()["revision"], before["revision"]);
}

#[test]
fn the_general_revision_ignores_changes_a_device_cannot_see() {
    let f = launch::Launch::new(true);
    let narrow = launch::granted(&["general"]);
    let before = f.overview(&narrow)["view"]["revision"].clone();
    let full = f.overview(&launch::owner())["view"]["revision"].clone();
    revise_home(&f);
    assert_eq!(f.overview(&narrow)["view"]["revision"], before);
    assert_ne!(f.overview(&launch::owner())["view"]["revision"], full);
}

#[test]
fn a_decision_without_members_stays_hidden() {
    use sandy_core::work::impact::{InputKind, Purpose};
    let f = launch::Launch::new(true);
    let owner = launch::owner();
    let scope = f.overview(&owner)["view"]["questions"][0]["scopeRef"].clone();
    let exceptions: Vec<Value> = ["store", "app", "book"]
        .iter()
        .map(|work| json!({"kind":"detach","workRef":work,"value":launch::date(20)}))
        .collect();
    let answer = |command: &str, decision: &str, scope: &Value| json!({"protocol":{"major":1,"minor":0},"operation":"AnswerDecision","commandId":command,"authorityGeneration":"1","decisionId":decision,"expectedRevision":"1","scopeRef":scope,"choiceId":"feb-26","value":launch::date(26),"included":[],"exceptions":exceptions});
    let reply = f.send(&owner, &answer("all-leave", "launch", &scope));
    assert_eq!(reply["status"], "ok", "{reply}");

    f.db()
        .execute("UPDATE work SET state='pending' WHERE id='recover'", [])
        .unwrap();
    let narrow = launch::granted(&["general"]);
    let job = |decision: &str| MenuJob {
        source_id: "menu.csv".into(),
        title: "Menu".into(),
        language: "en".into(),
        lane: Lane::Interactive,
        uses: vec![sandy_host::workspace::Use {
            kind: InputKind::Decision,
            reference: decision.into(),
            purpose: Purpose::Mention,
        }],
    };
    let unknown = f
        .workspace
        .add_menu_job(&narrow, "recover", &job("nothing"));
    let hidden = f.workspace.add_menu_job(&narrow, "recover", &job("launch"));
    assert_eq!(unknown, Err(RefusalCode::Unavailable));
    assert_eq!(hidden, unknown);
    assert_eq!(
        f.send(&narrow, &answer("probe-hidden", "launch", &scope)),
        f.send(&narrow, &answer("probe-unknown", "nothing", &scope))
    );
}

#[test]
fn a_retry_sandy_starts_itself_keeps_the_follow_up() {
    for edit_after_finish in [false, true] {
        let d = Desk::new("Change banana bread to 48,000");
        let queue = || {
            let item = d.item();
            let request = json!({"protocol":{"major":1,"minor":0},"operation":"SubmitMessage","commandId":"then","authorityGeneration":"1","channelId":"general","clientMessageId":"then","draft":{"draftId":"then","revision":"1"},"parts":[{"kind":"text","text":"Then make it blue","marks":[]}],"timing":{"kind":"queue_next","targetWorkId":d.work,"targetRevision":item["revision"]}});
            let reply = serde_json::to_value(
                d.workspace
                    .submit(&Session::owner(), &serde_json::to_vec(&request).unwrap()),
            )
            .unwrap();
            assert_eq!(reply["status"], "ok", "{reply}");
        };
        let worker = FakeWorker::new();
        if edit_after_finish {
            assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
            queue();
            edit_price(&d.docs, "bakery", "18000", "21000");
        } else {
            worker.push(|assignment| {
                queue();
                let WorkerReply::Proposal(mut wrong) = fake_worker::honest(assignment) else {
                    unreachable!()
                };
                wrong.proposal.operation = "something else".into();
                Some(WorkerReply::Proposal(wrong))
            });
            assert_eq!(d.run(&worker), Ok(Step::Unfinished(d.work.clone())));
        }
        assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
        let view = serde_json::to_value(d.workspace.query(
            &Session::owner(),
            Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap();
        assert_eq!(view["view"]["queue"][0]["state"], "waiting");
        assert!(d.workspace.claim_next_queued(&d.work).unwrap().is_some());
    }
}

#[test]
fn a_restored_file_forgets_the_failed_redo() {
    for failures in [1, 2] {
        let d = Desk::new("Change banana bread to 48,000");
        let worker = FakeWorker::new();
        assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
        edit_price(&d.docs, "bakery", "18000", "21000");
        for _ in 0..failures {
            worker.push(|_| Some(WorkerReply::Failed));
            assert_eq!(d.run(&worker), Ok(Step::Unfinished(d.work.clone())));
        }
        edit_price(&d.docs, "bakery", "21000", "18000");
        assert_eq!(d.run(&worker), Ok(Step::Idle));
        assert_eq!(d.item()["state"], "finished", "after {failures} failures");
        edit_price(&d.docs, "bakery", "18000", "22000");
        worker.push(|_| Some(WorkerReply::Failed));
        assert_eq!(d.run(&worker), Ok(Step::Unfinished(d.work.clone())));
        assert_eq!(
            d.item()["state"],
            "interrupted",
            "after {failures} failures"
        );
    }
}

#[test]
fn a_direction_needs_its_channel() {
    use sandy_core::work::impact::Purpose;
    let f = launch::Launch::new(true);
    let (docs, work) = launch_menu(&f, Purpose::Basis);
    let worker = FakeWorker::new();
    let narrow = || launch::granted(&["general"]);
    assert_eq!(
        run_until_idle(&f.workspace, &narrow, &worker, &docs),
        vec![]
    );
    assert_eq!(
        work_item(&f.workspace, &launch::owner(), &work)["reason"],
        "input_hidden"
    );
}

#[test]
fn a_dependency_hidden_during_the_run_publishes_nothing_current() {
    use sandy_core::work::impact::Purpose;
    let f = launch::Launch::new(true);
    let (docs, work) = launch_menu(&f, Purpose::Basis);
    let lost = std::cell::Cell::new(false);
    let worker = FakeWorker::new();
    worker.push(|_| {
        lost.set(true);
        None
    });
    let session = || {
        if lost.get() {
            launch::granted(&["general"])
        } else {
            launch::owner()
        }
    };
    assert_eq!(
        run_next(&f.workspace, &session, &worker, &docs),
        Ok(Step::Unfinished(work.clone()))
    );
    assert_eq!(
        work_item(&f.workspace, &launch::owner(), &work)["reason"],
        "input_hidden"
    );
}

#[test]
fn a_restored_file_keeps_a_newer_request() {
    let d = Desk::new("Change banana bread to 48,000");
    let worker = FakeWorker::new();
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
    d.revise("Change banana bread to 42,000");
    worker.push(|_| {
        edit_price(&d.docs, "bakery", "18000", "21000");
        None
    });
    assert_eq!(d.run(&worker), Ok(Step::Unfinished(d.work.clone())));
    edit_price(&d.docs, "bakery", "21000", "18000");
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
    assert_eq!(d.amounts("3"), vec!["Rp42.000", "Rp30.000", "Rp18.000"]);
}

#[test]
fn a_revision_holds_its_dependent_at_once() {
    use sandy_core::work::impact::Purpose;
    let f = launch::Launch::new(true);
    let (docs, work) = launch_menu(&f, Purpose::Basis);
    run_until_idle(&f.workspace, &launch::owner, &FakeWorker::new(), &docs);
    revise_home(&f);
    assert_eq!(
        work_item(&f.workspace, &launch::owner(), &work)["state"],
        "changed"
    );
}

/// A menu in Book that depends on the directions of work in other channels.
fn book_menu(f: &launch::Launch, channel: &str, inputs: &[&str]) -> (Folder, String) {
    use sandy_core::work::impact::{InputKind, Purpose};
    let docs = Folder(f.temp.path().join("documents"));
    std::fs::create_dir(&docs.0).unwrap();
    write_bakery_copy(&docs, "menu.csv");
    let work = add_work_job(
        &f.workspace,
        &launch::owner(),
        channel,
        "menu",
        "Make the menu",
        &MenuJob {
            source_id: "menu.csv".into(),
            title: "Menu".into(),
            language: "en".into(),
            lane: Lane::Interactive,
            uses: inputs
                .iter()
                .map(|reference| sandy_host::workspace::Use {
                    kind: InputKind::Direction,
                    reference: (*reference).into(),
                    purpose: Purpose::Basis,
                })
                .collect(),
        },
    );
    (docs, work)
}

#[test]
fn a_device_without_the_channel_frees_nothing() {
    for finished_before in [true, false] {
        let f = launch::Launch::new(true);
        let (docs, work) = book_menu(&f, "book", &["home"]);
        let worker = FakeWorker::new();
        let look = |channels: &[&str]| {
            run_until_idle(&f.workspace, &|| launch::granted(channels), &worker, &docs)
        };
        if finished_before {
            look(&["general", "book", "home"]);
        }
        look(&["general", "book"]);
        let runs = worker.runs.get();
        let held = || {
            let item = work_item(&f.workspace, &launch::owner(), &work);
            (item["state"].clone(), item["reason"].clone())
        };
        let before = (json!("needs_review"), json!("input_hidden"));
        assert_eq!(held(), before, "finished before: {finished_before}");

        assert_eq!(look(&["general", "home"]), vec![]);
        assert_eq!(held(), before, "finished before: {finished_before}");
        assert_eq!(worker.runs.get(), runs);
    }
}

#[test]
fn first_time_work_stays_held_until_every_input_is_back() {
    let f = launch::Launch::new(true);
    let (docs, work) = book_menu(&f, "general", &["home", "store"]);
    let worker = FakeWorker::new();
    let look = |channels: &[&str]| {
        run_until_idle(&f.workspace, &|| launch::granted(channels), &worker, &docs)
    };
    let all = ["general", "home", "store"];
    let seen = || {
        let item = work_item(&f.workspace, &launch::owner(), &work);
        (
            item["state"].clone(),
            item["reason"].clone(),
            f.overview(&launch::owner())["view"]["revision"].clone(),
        )
    };
    look(&["general"]);
    let held = seen();
    assert_eq!(
        (&held.0, &held.1),
        (&json!("needs_review"), &json!("input_hidden"))
    );

    // One direction is still hidden. Nothing moves, not even for a moment.
    assert_eq!(look(&["general", "home"]), vec![]);
    assert_eq!(seen(), held);

    // Both directions show, but the file cannot be read.
    let file = docs.0.join("menu.csv");
    std::fs::rename(&file, docs.0.join("away")).unwrap();
    assert_eq!(look(&all), vec![]);
    assert_eq!(seen(), held);
    assert_eq!(worker.runs.get(), 0);

    std::fs::rename(docs.0.join("away"), &file).unwrap();
    assert_eq!(look(&all), vec![Step::Finished(work.clone())]);
}

#[test]
fn a_waiting_redo_is_held_when_an_input_is_hidden() {
    let d = Desk::new("Change banana bread to 48,000");
    add_other_work(&d, "private", "basis");
    let all = || launch::granted(&["general", "private"]);
    let redo = FakeWorker::new();
    let first = run_next(&d.workspace, &all, &redo, &d.docs);
    assert_eq!(first, Ok(Step::Finished(d.work.clone())));
    change_other_work(&d);
    d.add_job("second", "interactive");
    d.add_job("third", "interactive");

    // Two other menus take both places, so the redo has to wait.
    let third = FakeWorker::new();
    third.push(|_| {
        assert_eq!(d.run(&redo), Ok(Step::Idle));
        let item = work_item(&d.workspace, &all(), &d.work);
        assert_eq!(item["state"], "needs_review");
        assert_eq!(item["reason"], "input_hidden");
        None
    });
    let second = FakeWorker::new();
    second.push(|_| {
        let step = run_next(&d.workspace, &all, &third, &d.docs);
        assert_eq!(step, Ok(Step::Finished("third".into())));
        None
    });
    let step = run_next(&d.workspace, &all, &second, &d.docs);
    assert_eq!(step, Ok(Step::Finished("second".into())));
    assert_eq!(d.run(&redo), Ok(Step::Idle));
    assert_eq!(redo.runs.get(), 1);
}

/// Sends a follow-up for `work` and returns how the queue shows it.
fn follow_up(workspace: &Workspace, session: &Session, work: &str) -> Value {
    let item = work_item(workspace, session, work);
    let request = json!({"protocol":{"major":1,"minor":0},"operation":"SubmitMessage","commandId":"then","authorityGeneration":"1","channelId":"general","clientMessageId":"then","draft":{"draftId":"then","revision":"1"},"parts":[{"kind":"text","text":"Then make it blue","marks":[]}],"timing":{"kind":"queue_next","targetWorkId":work,"targetRevision":item["revision"]}});
    let reply =
        serde_json::to_value(workspace.submit(session, &serde_json::to_vec(&request).unwrap()))
            .unwrap();
    assert_eq!(reply["status"], "ok", "{reply}");
    let view = serde_json::to_value(workspace.query(
        session,
        Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    view["view"]["queue"][0]["state"].clone()
}

#[test]
fn a_follow_up_sent_during_a_redo_runs_after_it() {
    use sandy_core::work::impact::Purpose;
    let f = launch::Launch::new(true);
    let (docs, work) = launch_menu(&f, Purpose::Basis);
    let owner = launch::owner();
    let worker = FakeWorker::new();
    run_until_idle(&f.workspace, &launch::owner, &worker, &docs);
    revise_home(&f);
    assert_eq!(work_item(&f.workspace, &owner, &work)["state"], "changed");

    assert_eq!(follow_up(&f.workspace, &owner, &work), "waiting");
    run_until_idle(&f.workspace, &launch::owner, &worker, &docs);
    assert!(f.workspace.claim_next_queued(&work).unwrap().is_some());
}

/// How a redo can end without finishing.
#[derive(Clone, Copy, Debug)]
enum Setback {
    WorkerFailed,
    ChecksFailed,
    FileQuestion,
    Crash,
}

#[test]
fn a_redo_never_settles_the_wording_question_after_a_setback() {
    use Setback::*;
    for setback in [WorkerFailed, ChecksFailed, FileQuestion, Crash] {
        let mut d = Desk::new("Change banana bread to 48,000");
        add_other_work(&d, "general", "mention");
        let worker = FakeWorker::new();
        assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
        edit_price(&d.docs, "bakery", "18000", "21000");
        let good = std::fs::read(d.docs.0.join("bakery")).unwrap();
        match setback {
            WorkerFailed => {
                worker.push(|_| Some(WorkerReply::Failed));
                assert_eq!(d.run(&worker), Ok(Step::Unfinished(d.work.clone())));
            }
            ChecksFailed => {
                worker.push(|assignment| {
                    let WorkerReply::Proposal(mut wrong) = fake_worker::honest(assignment) else {
                        unreachable!()
                    };
                    wrong.proposal.operation = "something else".into();
                    Some(WorkerReply::Proposal(wrong))
                });
                assert_eq!(d.run(&worker), Ok(Step::Unfinished(d.work.clone())));
            }
            FileQuestion => {
                std::fs::write(d.docs.0.join("bakery"), "not a price list").unwrap();
                assert_eq!(d.run(&worker), Ok(Step::Asked(d.work.clone())));
                std::fs::write(d.docs.0.join("bakery"), &good).unwrap();
            }
            Crash => {
                worker.push(|_| panic!("the host dies"));
                let dead =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| d.run(&worker)));
                assert!(dead.is_err());
                drop(d.workspace);
                d.workspace = open_workspace_with_ids(
                    &d.temp.path().join("workspace"),
                    d.clock.clone(),
                    Ids(AtomicU64::new(1), "again_"),
                )
                .unwrap();
            }
        }
        change_other_work(&d);
        let runs = worker.runs.get();
        assert_eq!(d.run(&worker), Ok(Step::Idle), "{setback:?}");
        assert_eq!(d.item()["state"], "needs_review", "{setback:?}");
        assert_eq!(d.item()["reason"], "wording_check", "{setback:?}");
        assert_eq!(worker.runs.get(), runs, "{setback:?}");

        // The owner's answer holds for the retries that follow it.
        assert_eq!(d.control("resume", "resume")["status"], "ok");
        worker.push(|_| Some(WorkerReply::Failed));
        assert_eq!(d.run(&worker), Ok(Step::Unfinished(d.work.clone())));
        assert_eq!(
            d.run(&worker),
            Ok(Step::Finished(d.work.clone())),
            "{setback:?}"
        );
    }
}

#[test]
fn a_redo_that_fails_after_the_file_is_back_is_not_needed() {
    let d = Desk::new("Change banana bread to 48,000");
    let other = FakeWorker::new();
    let worker = FakeWorker::new();
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
    edit_price(&d.docs, "bakery", "18000", "21000");
    worker.push(|_| Some(WorkerReply::Failed));
    assert_eq!(d.run(&worker), Ok(Step::Unfinished(d.work.clone())));
    worker.push(|_| {
        edit_price(&d.docs, "bakery", "21000", "18000");
        assert_eq!(d.run(&other), Ok(Step::Idle));
        Some(WorkerReply::Failed)
    });
    assert_eq!(d.run(&worker), Ok(Step::Unfinished(d.work.clone())));
    assert_eq!(d.run(&worker), Ok(Step::Idle));
    assert_eq!(d.item()["state"], "finished");
    assert!(d.item().get("reason").is_none());
}

#[test]
fn hidden_work_does_not_move_the_general_revision() {
    // The work itself is at home and uses a direction in General.
    let f = launch::Launch::new(true);
    let (docs, _) = book_menu(&f, "home", &["ready1"]);
    let narrow = launch::granted(&["general"]);
    let before = f.overview(&narrow)["view"].clone();
    run_until_idle(&f.workspace, &launch::owner, &FakeWorker::new(), &docs);
    assert_eq!(f.overview(&narrow)["view"], before, "hidden work");

    // The work is in General and one of its two inputs is hidden.
    let f = launch::Launch::new(true);
    let (docs, _) = book_menu(&f, "general", &["home", "store"]);
    let partial = launch::granted(&["general", "store"]);
    run_until_idle(&f.workspace, &launch::owner, &FakeWorker::new(), &docs);
    let before = f.overview(&partial)["view"]["revision"].clone();
    let full = f.overview(&launch::owner())["view"]["revision"].clone();
    revise_home(&f);
    assert_eq!(
        f.overview(&partial)["view"]["revision"],
        before,
        "one hidden input of two"
    );
    assert_ne!(f.overview(&launch::owner())["view"]["revision"], full);
}

#[test]
fn a_device_that_may_not_read_an_input_cannot_control_the_work() {
    use sandy_core::work::impact::Purpose;
    for purpose in [Purpose::Basis, Purpose::Mention] {
        let f = launch::Launch::new(true);
        let (docs, work) = launch_menu(&f, purpose);
        run_until_idle(&f.workspace, &launch::owner, &FakeWorker::new(), &docs);
        let narrow = launch::granted(&["general"]);
        let attempt = |step: &str| {
            for target in [work.as_str(), "nothing"] {
                for control in ["pause", "resume", "stop"] {
                    let item = work_item(&f.workspace, &narrow, &work);
                    let revision = f.overview(&launch::owner())["view"]["revision"].clone();
                    let reply = f.send(&narrow, &json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":format!("{step}-{control}-{target}"),"authorityGeneration":"1","workId":target,"expectedRevision":item["revision"],"control":control}));
                    assert_eq!(reply["code"], "unavailable", "{step} {control} {target}");
                    assert_eq!(
                        f.overview(&launch::owner())["view"]["revision"],
                        revision,
                        "{step} {control}"
                    );
                }
            }
        };
        attempt("before");
        revise_home(&f);
        attempt("after");
    }
}

#[test]
fn a_job_with_a_hidden_input_refreshes_the_screen_that_shows_it() {
    use sandy_core::work::impact::{InputKind, Purpose};
    let f = launch::Launch::new(true);
    f.db()
        .execute("UPDATE work SET state='pending' WHERE id='recover'", [])
        .unwrap();
    let narrow = launch::granted(&["general"]);
    let seen = || {
        (
            f.overview(&narrow)["view"]["revision"].clone(),
            work_item(&f.workspace, &narrow, "recover")["state"].clone(),
        )
    };
    let before = seen();
    let job = MenuJob {
        source_id: "menu.csv".into(),
        title: "Menu".into(),
        language: "en".into(),
        lane: Lane::Interactive,
        uses: vec![sandy_host::workspace::Use {
            kind: InputKind::Direction,
            reference: "home".into(),
            purpose: Purpose::Basis,
        }],
    };
    f.workspace
        .add_menu_job(&launch::owner(), "recover", &job)
        .unwrap();
    let after = seen();
    assert_eq!(
        (&before.1, &after.1),
        (&json!("pending"), &json!("needs_review"))
    );
    assert_ne!(before.0, after.0);
}

#[test]
fn a_restart_does_not_move_the_general_revision_for_hidden_work() {
    let f = launch::Launch::new(true);
    let (docs, _) = book_menu(&f, "general", &["home"]);
    let narrow = launch::granted(&["general"]);
    // Fixture work that only claims to run would move General at the restart.
    f.db()
        .execute("UPDATE work SET state='finished' WHERE state='running'", [])
        .unwrap();
    let before = f.overview(&narrow)["view"]["revision"].clone();
    let worker = FakeWorker::new();
    worker.push(|_| panic!("the host dies"));
    let dead = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_next(&f.workspace, &launch::owner, &worker, &docs)
    }));
    assert!(dead.is_err());
    let launch::Launch {
        temp,
        workspace,
        clock,
    } = f;
    drop(workspace);
    let reopened = open_workspace_with_ids(
        &temp.path().join("workspace"),
        clock,
        Ids(AtomicU64::new(1), "again_"),
    )
    .unwrap();
    let view = serde_json::to_value(reopened.query(
        &narrow,
        Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    assert_eq!(view["view"]["revision"], before);
}

#[test]
fn a_version_number_does_not_tell_that_a_hidden_input_changed() {
    use sandy_core::work::impact::Purpose;
    let f = launch::Launch::new(true);
    let (docs, work) = launch_menu(&f, Purpose::Basis);
    let worker = FakeWorker::new();
    run_until_idle(&f.workspace, &launch::owner, &worker, &docs);
    let id = work_result_versions(&f.db(), &work)[0].0.clone();
    let open = |version: &str| {
        serde_json::to_value(f.workspace.query(
            &launch::granted(&["general"]),
            Query::OpenResult {
                result_id: id.clone(),
                version: version.into(),
            },
        ))
        .unwrap()
    };
    let unknown = open("9");
    assert_eq!(open("2"), unknown);
    revise_home(&f);
    worker.push(|_| {
        let owner = launch::owner();
        let item = work_item(&f.workspace, &owner, "home");
        let reply = f.send(&owner, &json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"home-again","authorityGeneration":"1","directionRef":"home","expectedRevision":item["revision"],"scopeRef":item["scopeRef"],"change":launch::march(6)}));
        assert_eq!(reply["status"], "ok", "{reply}");
        None
    });
    run_until_idle(&f.workspace, &launch::owner, &worker, &docs);
    assert!(work_result_versions(&f.db(), &work).len() > 1);
    assert_eq!(open("2"), unknown);
    assert_eq!(open("1"), unknown);
}

#[test]
fn a_resume_from_a_pause_does_not_answer_a_question_not_yet_asked() {
    let d = Desk::new("Change banana bread to 48,000");
    add_other_work(&d, "general", "mention");
    let worker = FakeWorker::new();
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
    edit_price(&d.docs, "bakery", "18000", "21000");
    worker.push(|_| {
        assert_eq!(d.control("pause", "pause")["status"], "ok");
        None
    });
    assert_eq!(d.run(&worker), Ok(Step::Late(d.work.clone())));
    change_other_work(&d);
    assert_eq!(d.control("resume", "resume")["status"], "ok");
    assert_eq!(d.run(&worker), Ok(Step::Idle));
    assert_eq!(d.item()["reason"], "wording_check");
}

#[test]
fn the_general_revision_moves_when_only_a_result_status_does() {
    let d = Desk::new("Change banana bread to 48,000");
    let worker = FakeWorker::new();
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
    d.revise("Change banana bread to 42,000");
    assert_eq!(d.control("pause", "pause")["status"], "ok");
    let seen = || {
        let query = Query::GetOverview {
            view_ref: "general".into(),
        };
        let view = serde_json::to_value(d.workspace.query(&Session::owner(), query)).unwrap();
        (
            view["view"]["results"][0]["status"].clone(),
            view["view"]["revision"].clone(),
        )
    };
    let before = seen();
    // The price list changes under paused work, so only the result goes old.
    edit_price(&d.docs, "bakery", "18000", "21000");
    assert_eq!(d.run(&worker), Ok(Step::Idle));
    let old = seen();
    assert_ne!(old.0, before.0);
    assert_ne!(old.1, before.1, "the result went old");

    let digest: String = d
        .db()
        .query_row("SELECT digest FROM results", [], |r| r.get(0))
        .unwrap();
    std::fs::remove_file(d.temp.path().join("workspace/files/objects").join(digest)).unwrap();
    let lost = seen();
    assert_eq!(lost.0, "unavailable");
    assert_ne!(lost.1, old.1, "the file was lost");
}

#[test]
fn an_answer_about_an_older_wording_does_not_settle_a_newer_one() {
    use sandy_core::work::impact::Purpose;
    let f = launch::Launch::new(true);
    let (docs, work) = launch_menu(&f, Purpose::Mention);
    let worker = FakeWorker::new();
    let run = || run_until_idle(&f.workspace, &launch::owner, &worker, &docs);
    let owner = launch::owner();
    run();
    revise_home(&f);
    let asked = work_item(&f.workspace, &owner, &work);
    assert_eq!(asked["reason"], "wording_check");

    // The date moves again before the answer to the first question arrives.
    let home = work_item(&f.workspace, &owner, "home");
    let again = json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"home-again","authorityGeneration":"1","directionRef":"home","expectedRevision":home["revision"],"scopeRef":home["scopeRef"],"change":launch::march(6)});
    assert_eq!(f.send(&owner, &again)["status"], "ok");

    let resume = |command: &str| {
        let item = work_item(&f.workspace, &owner, &work);
        let request = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":command,"authorityGeneration":"1","workId":work,"expectedRevision":item["revision"],"control":"resume"});
        assert_eq!(f.send(&owner, &request)["status"], "ok");
    };
    resume("late");
    assert_eq!(run(), vec![]);
    assert_eq!(
        work_item(&f.workspace, &owner, &work)["reason"],
        "wording_check"
    );
    resume("seen");
    assert_eq!(run(), vec![Step::Finished(work.clone())]);
}

#[test]
fn a_receipt_needs_everything_the_work_uses() {
    use sandy_core::work::impact::Purpose;
    let f = launch::Launch::new(true);
    let (docs, work) = launch_menu(&f, Purpose::Basis);
    let owner = launch::owner();
    run_until_idle(&f.workspace, &launch::owner, &FakeWorker::new(), &docs);
    let item = work_item(&f.workspace, &owner, &work);
    let stop = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"stop","authorityGeneration":"1","workId":work,"expectedRevision":item["revision"],"control":"stop"});
    assert_eq!(f.send(&owner, &stop)["status"], "ok");
    let receipt = |session: &Session| {
        let query = Query::GetReceipt {
            command_id: "stop".into(),
        };
        serde_json::to_value(f.workspace.query(session, query)).unwrap()
    };
    assert_eq!(receipt(&owner)["status"], "ok");
    // General alone cannot read the direction the menu was made from.
    assert_eq!(
        receipt(&launch::granted(&["general"]))["code"],
        "unavailable"
    );
}

#[test]
fn hidden_work_is_refused_like_unknown_work() {
    let f = launch::Launch::new(true);
    let (_docs, work) = book_menu(&f, "home", &["store"]);
    let narrow = launch::granted(&["general"]);
    let used = json!({"protocol":{"major":1,"minor":0},"operation":"SubmitMessage","commandId":"used","authorityGeneration":"1","channelId":"general","clientMessageId":"used","draft":{"draftId":"used","revision":"1"},"parts":[{"kind":"text","text":"hi","marks":[]}]});
    assert_eq!(f.send(&narrow, &used)["status"], "ok");
    for command in ["fresh", "used"] {
        let pause = |id: &str| {
            f.send(&narrow, &json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":command,"authorityGeneration":"1","workId":id,"expectedRevision":"1","control":"pause"}))
        };
        let unknown = pause("nothing");
        assert_eq!(pause(&work), unknown, "with a hidden input, {command}");
        assert_eq!(pause("home"), unknown, "without one, {command}");
    }
}

#[test]
fn a_missing_price_list_is_not_asked_about_as_wording() {
    let d = Desk::new("Change banana bread to 48,000");
    let worker = FakeWorker::new();
    assert_eq!(d.run(&worker), Ok(Step::Finished(d.work.clone())));
    edit_price(&d.docs, "bakery", "18000", "21000");
    worker.push(|_| Some(WorkerReply::Failed));
    assert_eq!(d.run(&worker), Ok(Step::Unfinished(d.work.clone())));
    std::fs::remove_file(d.docs.0.join("bakery")).unwrap();
    assert_eq!(d.run(&worker), Ok(Step::Idle));
    assert_eq!(d.item()["state"], "needs_review");
    assert_eq!(d.item()["reason"], "input_hidden");
}

/// A finished menu that mentions other work, and the price list it was made from.
fn menu_that_mentions_other_work() -> (Desk, Vec<u8>) {
    let d = Desk::new("Change banana bread to 48,000");
    add_other_work(&d, "general", "mention");
    assert_eq!(
        d.run(&FakeWorker::new()),
        Ok(Step::Finished(d.work.clone()))
    );
    let list = std::fs::read(d.docs.0.join("bakery")).unwrap();
    (d, list)
}
fn take_price_list_away(d: &Desk) {
    std::fs::remove_file(d.docs.0.join("bakery")).unwrap();
    assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Idle));
    assert_eq!(d.item()["reason"], "input_hidden");
}
fn put_price_list_back(d: &Desk, list: &[u8]) {
    std::fs::write(d.docs.0.join("bakery"), list).unwrap();
    assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Idle));
    assert_eq!(d.item()["reason"], "wording_check");
}
fn still_asks_about_the_wording(d: &Desk) {
    assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Idle));
    assert_eq!(d.item()["state"], "needs_review");
    assert_eq!(d.item()["reason"], "wording_check");
}

#[test]
fn a_resume_tapped_before_the_wording_question_was_shown_is_refused() {
    let (d, list) = menu_that_mentions_other_work();
    take_price_list_away(&d);
    change_other_work(&d);
    let seen = d.item();
    put_price_list_back(&d, &list);
    assert_eq!(
        d.tap("late", "resume", &seen["revision"])["code"],
        "conflict"
    );
    still_asks_about_the_wording(&d);
}

#[test]
fn a_stop_tapped_before_the_wording_question_was_shown_still_stops() {
    let (d, list) = menu_that_mentions_other_work();
    take_price_list_away(&d);
    change_other_work(&d);
    let seen = d.item();
    put_price_list_back(&d, &list);
    assert_eq!(d.tap("late", "stop", &seen["revision"])["status"], "ok");
    assert_eq!(d.item()["state"], "stopped");
}

#[test]
fn a_resume_for_the_question_asked_before_the_file_went_away_is_refused() {
    let (d, list) = menu_that_mentions_other_work();
    change_other_work(&d);
    still_asks_about_the_wording(&d);
    let seen = d.item();
    take_price_list_away(&d);
    d.db()
        .execute("UPDATE work SET revision='latest' WHERE id='other'", [])
        .unwrap();
    put_price_list_back(&d, &list);
    assert_eq!(
        d.tap("late", "resume", &seen["revision"])["code"],
        "conflict"
    );
    still_asks_about_the_wording(&d);
    assert_eq!(d.control("seen", "resume")["status"], "ok");
    assert_eq!(
        d.run(&FakeWorker::new()),
        Ok(Step::Finished(d.work.clone()))
    );
}

#[test]
fn a_resume_while_the_price_list_is_away_does_not_answer_the_wording_question() {
    let (d, list) = menu_that_mentions_other_work();
    change_other_work(&d);
    still_asks_about_the_wording(&d);
    take_price_list_away(&d);
    assert_eq!(d.control("resume", "resume")["status"], "ok");
    assert_eq!(d.run(&FakeWorker::new()), Ok(Step::Idle));
    put_price_list_back(&d, &list);
}

#[test]
fn a_device_that_cannot_read_an_input_still_follows_up_after_a_wording_question() {
    use sandy_core::work::impact::Purpose;
    let f = launch::Launch::new(true);
    let (docs, work) = launch_menu(&f, Purpose::Mention);
    run_until_idle(&f.workspace, &launch::owner, &FakeWorker::new(), &docs);
    revise_home(&f);
    let narrow = launch::granted(&["general"]);
    assert_eq!(follow_up(&f.workspace, &narrow, &work), "waiting");
    let item = work_item(&f.workspace, &narrow, &work);
    let mut request = json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"blue","authorityGeneration":"1","directionRef":work,"expectedRevision":item["revision"],"scopeRef":item["scopeRef"],"change":{"kind":"text_choice","text":"Change banana bread to 42,000"}});
    assert_eq!(f.send(&narrow, &request)["status"], "ok");
    // A command id used twice answers with the revision, as the screen shows it.
    request["change"]["text"] = json!("Change banana bread to 43,000");
    let again = f.send(&narrow, &request);
    assert_eq!(again["code"], "conflict");
    assert_eq!(
        again["difference"]["revision"],
        work_item(&f.workspace, &narrow, &work)["revision"]
    );
}
