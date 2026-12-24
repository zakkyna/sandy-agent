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
        let req = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":command,"authorityGeneration":"1","workId":self.work,"expectedRevision":self.item()["revision"],"control":control});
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
    assert_eq!(
        view["view"]["questions"][0]["detail"],
        json!({"code":"missing_product","named":"croissant"})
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
