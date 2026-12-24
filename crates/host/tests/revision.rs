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
struct Ids(AtomicU64);
impl IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        Ok(format!("{prefix}{}", self.0.fetch_add(1, Ordering::SeqCst)))
    }
}
struct Desk {
    temp: tempfile::TempDir,
    workspace: Workspace,
    docs: Folder,
    work: String,
    message: String,
}
impl Desk {
    fn new(text: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let clock = TestClock(Arc::new(AtomicU64::new(1234)));
        let workspace = open_workspace_with_ids(
            &temp.path().join("workspace"),
            clock,
            Ids(AtomicU64::new(1)),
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
        }
    }
    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.temp.path().join("workspace/state/workspace.db")).unwrap()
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
