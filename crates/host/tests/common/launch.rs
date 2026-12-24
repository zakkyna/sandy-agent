use sandy_core::ports::{Clock, Session, UnixMillis};
use sandy_core::protocol::Query;
use sandy_host::workspace::{Workspace, open_workspace_with_ids};
use serde_json::{Value, json};
use std::sync::{Arc, atomic::Ordering};

#[derive(Clone)]
pub struct TestClock(pub Arc<std::sync::atomic::AtomicU64>);
impl Clock for TestClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(self.0.load(Ordering::SeqCst))
    }
}
struct Ids(std::sync::atomic::AtomicU64);
impl sandy_core::ports::IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        Ok(format!(
            "{}{}",
            prefix,
            self.0.fetch_add(1, Ordering::SeqCst)
        ))
    }
}
pub struct Launch {
    pub temp: tempfile::TempDir,
    pub workspace: Workspace,
    pub clock: TestClock,
}
impl Launch {
    pub fn new(book_member: bool) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let clock = TestClock(Arc::new(std::sync::atomic::AtomicU64::new(1234)));
        let workspace = open_workspace_with_ids(
            &temp.path().join("workspace"),
            clock.clone(),
            Ids(std::sync::atomic::AtomicU64::new(1)),
        )
        .unwrap();
        let _ = workspace.query(
            &Session::owner(),
            Query::GetOverview {
                view_ref: "general".into(),
            },
        );
        let db =
            rusqlite::Connection::open(temp.path().join("workspace/state/workspace.db")).unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        for channel in ["store", "app", "book", "home"] {
            if channel == "book" && !book_member {
                continue;
            }
            db.execute(
                "INSERT INTO channels SELECT ?1,id,?1 FROM workspace",
                [channel],
            )
            .unwrap();
        }
        for (id, channel, state) in [
            ("store", "store", "waiting"),
            ("app", "app", "waiting"),
            ("book", "book", "waiting"),
            ("home", "home", "running"),
            ("ready1", "general", "finished"),
            ("ready2", "general", "finished"),
            ("run1", "general", "running"),
            ("run2", "general", "running"),
            ("run3", "general", "running"),
            ("run4", "general", "running"),
            ("run5", "general", "running"),
            ("run6", "general", "running"),
            ("recover", "general", "interrupted"),
        ] {
            if id == "book" && !book_member {
                continue;
            }
            db.execute("INSERT INTO messages SELECT ?1,id,?2,'owner',?1,'fixture','{\"parts\":[]}',NULL,0,0 FROM workspace",rusqlite::params![format!("m-{id}"),channel]).unwrap();
            db.execute(
                "INSERT INTO work(id,message_id,channel_id,state,revision) VALUES(?1,?2,?3,?4,'1')",
                rusqlite::params![id, format!("m-{id}"), channel, state],
            )
            .unwrap();
            db.execute(
                "INSERT INTO directions VALUES(?1,'1',?2)",
                rusqlite::params![id, date(12).to_string()],
            )
            .unwrap();
            db.execute(
                "INSERT INTO previews VALUES(?1,?2,'1','active')",
                rusqlite::params![format!("p-{id}"), id],
            )
            .unwrap();
        }
        db.execute(
            "INSERT INTO decisions(id,current_revision) VALUES('launch','1')",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO decision_revisions VALUES('launch','1','launch.question',?1)",
            [date(12).to_string()],
        )
        .unwrap();
        for (id, day) in [("feb-26", 26), ("mar-5", 5), ("same-label-other-id", 26)] {
            let value = if day == 5 { march(5) } else { date(day) };
            db.execute(
                "INSERT INTO decision_choices VALUES('launch','1',?1,'launch.choice',?2)",
                rusqlite::params![id, value.to_string()],
            )
            .unwrap();
        }
        for work in ["store", "app"] {
            db.execute(
                "INSERT INTO decision_memberships VALUES('launch',?1,'1',NULL)",
                [work],
            )
            .unwrap();
        }
        if book_member {
            db.execute(
                "INSERT INTO decision_memberships VALUES('launch','book','1',NULL)",
                [],
            )
            .unwrap();
        }
        for channel in ["store", "app", "book"] {
            if channel != "book" || book_member {
                db.execute(
                    "INSERT INTO decision_shares VALUES('launch',?1,'summary')",
                    [channel],
                )
                .unwrap();
            }
        }
        drop(db);
        if book_member {
            let cover_owner = owner();
            workspace
                .publish_result(
                    &cover_owner,
                    sandy_host::workspace::PublishResult {
                        result_id: "cover".into(),
                        version: "1".into(),
                        outcome_id: "book".into(),
                        message_id: "m-book".into(),
                        expected_current: None,
                        direction_revision: "1".into(),
                        source_id: "cover-source".into(),
                        source_version: "1".into(),
                        source_digest: "cover-source-digest".into(),
                        language: "en".into(),
                        media_type: "text/plain".into(),
                        purpose: "cover".into(),
                        checks: vec![sandy_host::workspace::Check {
                            name: "cover".into(),
                            outcome: sandy_host::workspace::CheckOutcome::Pass,
                            evidence: "finished".into(),
                        }],
                        verdict: sandy_host::workspace::Verdict::Checked,
                        bytes: b"finished cover".to_vec(),
                    },
                )
                .unwrap();
        }
        Self {
            temp,
            workspace,
            clock,
        }
    }
    pub fn reset_decision(&self) {
        let db = self.db();
        db.execute_batch(r#"PRAGMA foreign_keys=OFF; BEGIN IMMEDIATE;
            DELETE FROM decision_shares; DELETE FROM decision_exclusions; DELETE FROM decision_answers; DELETE FROM decision_memberships; DELETE FROM decision_choices; DELETE FROM decision_revisions; DELETE FROM decisions; DELETE FROM pending_work; DELETE FROM receipts; DELETE FROM changes;
            DELETE FROM directions WHERE revision!='1'; UPDATE work SET revision='1', state=CASE WHEN id IN ('store','app','book') THEN 'waiting' ELSE state END; UPDATE previews SET state='active';
            INSERT INTO decisions(id,current_revision) VALUES('launch','1');
            INSERT INTO decision_revisions VALUES('launch','1','launch.question','{"kind":"date","year":2027,"month":2,"day":12}');
            INSERT INTO decision_choices VALUES('launch','1','feb-26','launch.choice','{"kind":"date","year":2027,"month":2,"day":26}');
            INSERT INTO decision_choices VALUES('launch','1','same-label-other-id','launch.choice','{"kind":"date","year":2027,"month":2,"day":26}');
            INSERT INTO decision_choices VALUES('launch','1','mar-5','launch.choice','{"kind":"date","year":2027,"month":3,"day":5}');
            INSERT INTO decision_memberships VALUES('launch','store','1',NULL); INSERT INTO decision_memberships VALUES('launch','app','1',NULL); INSERT INTO decision_memberships VALUES('launch','book','1',NULL);
            INSERT INTO decision_shares VALUES('launch','store','summary'); INSERT INTO decision_shares VALUES('launch','app','summary'); INSERT INTO decision_shares VALUES('launch','book','summary'); COMMIT;"#).unwrap();
        self.clock.0.store(1234, Ordering::SeqCst);
    }
    pub fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.temp.path().join("workspace/state/workspace.db")).unwrap()
    }
    pub fn overview(&self, session: &Session) -> Value {
        serde_json::to_value(self.workspace.query(
            session,
            Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap()
    }
    pub fn answer(&self, _session: &Session, scope: &str, id: &str) -> Value {
        json!({"protocol":{"major":1,"minor":0},"operation":"AnswerDecision","commandId":id,"authorityGeneration":"1","decisionId":"launch","expectedRevision":"1","scopeRef":scope,"choiceId":"feb-26","value":date(26),"included":["store","app"],"exceptions":[{"kind":"detach","workRef":"book","value":{"kind":"month","year":2027,"month":4}}]})
    }
    pub fn send(&self, session: &Session, body: &Value) -> Value {
        serde_json::to_value(
            self.workspace
                .submit(session, &serde_json::to_vec(body).unwrap()),
        )
        .unwrap()
    }
    pub fn value(&self, work: &str) -> Value {
        let db = self.db();
        let body:String=db.query_row("SELECT d.body FROM directions d JOIN work w ON w.id=d.work_id AND w.revision=d.revision WHERE w.id=?1",[work],|r|r.get(0)).unwrap();
        serde_json::from_str(&body).unwrap()
    }
    pub fn count(&self, table: &str) -> i64 {
        self.db()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }
}
/// The owner on a computer that may use every channel of the launch.
pub fn owner() -> Session {
    granted(&["general", "store", "app", "book", "home"])
}
/// The owner on a device that may use only these channels.
pub fn granted(channels: &[&str]) -> Session {
    Session {
        grants: channels.iter().map(|c| c.to_string()).collect(),
        ..Session::owner()
    }
}
pub fn date(day: u8) -> Value {
    json!({"kind":"date","year":2027,"month":2,"day":day})
}
pub fn march(day: u8) -> Value {
    json!({"kind":"date","year":2027,"month":3,"day":day})
}
