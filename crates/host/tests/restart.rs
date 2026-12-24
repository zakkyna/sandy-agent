use sandy_core::ports::{Clock, Session, UnixMillis};
use sandy_host::workspace::open_workspace;
use serde_json::{Value, json};

struct FixedClock;
impl Clock for FixedClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(1234)
    }
}

#[test]
fn keeps_one_receipt_across_crash_points() {
    use sandy_core::ports::IdSource;
    struct TestIds(std::sync::atomic::AtomicUsize);
    impl IdSource for TestIds {
        fn id(&self, prefix: &str) -> std::io::Result<String> {
            Ok(format!(
                "{prefix}{:032x}",
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            ))
        }
    }
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let request = serde_json::to_vec(&fixture["frozenRequest"]).unwrap();
    if let Ok(path) = std::env::var("SANDY_CRASH_WORKSPACE") {
        let point = std::env::var("SANDY_CRASH_POINT").unwrap();
        let workspace = sandy_host::workspace::open_workspace_with_hook(
            std::path::Path::new(&path),
            FixedClock,
            TestIds(std::sync::atomic::AtomicUsize::new(0)),
            move |name| {
                if name == point {
                    std::process::abort()
                }
            },
        )
        .unwrap();
        workspace.submit(&Session::owner(), &request);
        return;
    }
    for point in ["before_commit", "after_commit_before_reply"] {
        let temp = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "keeps_one_receipt_across_crash_points",
                "--nocapture",
            ])
            .env("SANDY_CRASH_WORKSPACE", temp.path())
            .env("SANDY_CRASH_POINT", point)
            .status()
            .unwrap();
        assert!(!status.success(), "child must abort at {point}");
        let workspace = open_workspace(temp.path(), FixedClock).unwrap();
        let lookup =
            json!({"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":"c1"});
        let prior = serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&lookup).unwrap()),
        )
        .unwrap();
        if point == "before_commit" {
            assert_eq!(prior["code"], "unavailable");
        } else {
            assert_eq!(prior["status"], "ok");
        }
        let retry = serde_json::to_value(workspace.submit(&Session::owner(), &request)).unwrap();
        assert_eq!(retry["status"], "ok");
        if point == "after_commit_before_reply" {
            assert_eq!(prior["receipt"], retry["receipt"]);
        }
        let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
        let counts: (i64, i64) = db
            .query_row(
                "SELECT (SELECT count(*) FROM messages), (SELECT count(*) FROM receipts)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(counts, (1, 1));
    }
}

#[test]
fn refuses_a_newer_or_altered_schema_without_touching_it() {
    for alteration in [
        "UPDATE schema_migrations SET sha256='altered' WHERE version=1",
        "INSERT INTO schema_migrations VALUES(2,'future','digest',0)",
    ] {
        let temp = tempfile::tempdir().unwrap();
        drop(open_workspace(temp.path(), FixedClock).unwrap());
        let path = temp.path().join("state/workspace.db");
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute(alteration, []).unwrap();
        drop(db);
        let before = std::fs::read(&path).unwrap();
        assert!(
            open_workspace(temp.path(), FixedClock).is_err(),
            "incompatible schema must be refused: {alteration}"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            before,
            "refusal must preserve the database"
        );
    }
}

#[test]
fn keeps_the_message_when_the_disk_is_full() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    let pages: u32 = db.query_row("PRAGMA page_count", [], |r| r.get(0)).unwrap();
    drop(db);
    workspace.set_test_max_page_count(pages).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = fixture["frozenRequest"].clone();
    request["parts"] = json!([{ "kind":"text", "text":"x".repeat(48 * 1024), "marks":[] }]);
    let bytes = serde_json::to_vec(&request).unwrap();
    let refused = serde_json::to_value(workspace.submit(&Session::owner(), &bytes)).unwrap();
    assert_eq!(
        refused["code"], "storage_unavailable",
        "full disk must refuse the submission"
    );
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    let counts: (i64, i64) = db
        .query_row(
            "SELECT (SELECT count(*) FROM messages), (SELECT count(*) FROM receipts)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(counts, (0, 0));
    drop(db);
    workspace.set_test_max_page_count(1_000_000).unwrap();
    let retry = serde_json::to_value(workspace.submit(&Session::owner(), &bytes)).unwrap();
    assert_eq!(retry["status"], "ok");
    assert_eq!(
        serde_json::to_value(workspace.submit(&Session::owner(), &bytes)).unwrap(),
        retry
    );
}

#[test]
fn twenty_contenders_leave_one_writer() {
    use std::time::{Duration, Instant};
    if let Ok(root) = std::env::var("SANDY_LOCK_WORKSPACE") {
        let path = std::path::Path::new(&root);
        let index = std::env::var("SANDY_LOCK_INDEX").unwrap();
        std::fs::write(path.join(format!("ready-{index}")), "").unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while !path.join("start").exists() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        match open_workspace(path, FixedClock) {
            Ok(_owner) => {
                std::fs::write(path.join(format!("owner-{index}")), "").unwrap();
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            Err(error) => {
                assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
                std::fs::write(path.join(format!("loser-{index}")), "").unwrap();
            }
        }
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let mut children: Vec<_> = (0..20)
        .map(|index| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "twenty_contenders_leave_one_writer"])
                .env("SANDY_LOCK_WORKSPACE", temp.path())
                .env("SANDY_LOCK_INDEX", index.to_string())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    let count = |prefix: &str| {
        std::fs::read_dir(temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
            .count()
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while count("ready-") < 20 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    std::fs::write(temp.path().join("start"), "").unwrap();
    while count("owner-") + count("loser-") < 20 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(count("owner-"), 1);
    assert_eq!(count("loser-"), 19);
    let owner = (0..20)
        .find(|index| temp.path().join(format!("owner-{index}")).exists())
        .unwrap();
    children[owner].kill().unwrap();
    for (index, child) in children.iter_mut().enumerate() {
        let status = child.wait().unwrap();
        if index != owner {
            assert!(status.success());
        }
    }
    assert!(open_workspace(temp.path(), FixedClock).is_ok());
}

#[test]
fn recovers_a_committed_request_after_acknowledgment_loss() {
    let temp = tempfile::tempdir().unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let request = serde_json::to_vec(&fixture["frozenRequest"]).unwrap();
    let first = {
        let workspace = open_workspace(temp.path(), FixedClock).unwrap();
        serde_json::to_value(workspace.submit(&Session::owner(), &request)).unwrap()
    };
    assert_eq!(
        first["status"],
        json!("ok"),
        "the first message must be accepted"
    );
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let retry = serde_json::to_value(workspace.submit(&Session::owner(), &request)).unwrap();
    assert_eq!(
        retry["receipt"], first["receipt"],
        "retry must not create a second message"
    );
    let lookup =
        json!({"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":"c1"});
    assert_eq!(
        serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&lookup).unwrap())
        )
        .unwrap()["receipt"],
        first["receipt"]
    );
    let db = rusqlite::Connection::open_with_flags(
        temp.path().join("state/workspace.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let counts: (i64, i64) = db
        .query_row(
            "SELECT (SELECT COUNT(*) FROM messages), (SELECT COUNT(*) FROM receipts)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(counts, (1, 1));
}

#[test]
fn a_changed_body_under_the_same_id_conflicts() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let first = &fixture["frozenRequest"];
    assert_eq!(
        serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(first).unwrap())
        )
        .unwrap()["status"],
        "ok"
    );
    let changed = &fixture["changedReferenceRequest"];
    assert_eq!(
        serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(changed).unwrap())
        )
        .unwrap()["code"],
        "conflict"
    );
    let mut same = first.clone();
    same["commandId"] = json!("c2");
    let first_receipt = serde_json::to_value(
        workspace.submit(&Session::owner(), &serde_json::to_vec(first).unwrap()),
    )
    .unwrap();
    let second = serde_json::to_value(
        workspace.submit(&Session::owner(), &serde_json::to_vec(&same).unwrap()),
    )
    .unwrap();
    assert_eq!(second["status"], "ok");
    assert_eq!(
        second["receipt"]["message"],
        first_receipt["receipt"]["message"]
    );
    let db = rusqlite::Connection::open_with_flags(
        temp.path().join("state/workspace.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let counts: (i64, i64) = db
        .query_row(
            "SELECT (SELECT COUNT(*) FROM messages), (SELECT COUNT(*) FROM receipts)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(counts, (1, 2));
    drop(db);
    let mut changed = changed.clone();
    changed["commandId"] = json!("c3");
    assert_eq!(
        serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&changed).unwrap())
        )
        .unwrap()["code"],
        "conflict"
    );
}

#[test]
fn submit_and_receipt_decode_as_closed_requests() {
    use sandy_core::protocol::decode_request;
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    assert!(decode_request(&serde_json::to_vec(&fixture["frozenRequest"]).unwrap()).is_ok());
    let receipt =
        json!({"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":"c1"});
    assert!(decode_request(&serde_json::to_vec(&receipt).unwrap()).is_ok());
    let mut extra = receipt.clone();
    extra["actor"] = json!("owner");
    assert!(decode_request(&serde_json::to_vec(&extra).unwrap()).is_err());
    let mut missing = receipt;
    missing.as_object_mut().unwrap().remove("commandId");
    assert!(decode_request(&serde_json::to_vec(&missing).unwrap()).is_err());
}

#[test]
fn retains_text_marks_and_references_verbatim() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = fixture["frozenRequest"].clone();
    request["parts"][0]["text"] = json!("Emoji 📎, e\u{301}, مرحبا");
    request["parts"][0]["marks"] = json!(["bold", "italic", "code", "code_block", "heading", "bullet", {"kind":"link","url":"https://example.test/a"}]);
    let response = serde_json::to_value(
        workspace.submit(&Session::owner(), &serde_json::to_vec(&request).unwrap()),
    )
    .unwrap();
    assert_eq!(response["status"], "ok");
    let id = response["receipt"]["message"]["messageId"]
        .as_str()
        .unwrap();
    let db = rusqlite::Connection::open_with_flags(
        temp.path().join("state/workspace.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let attachments: i64 = db.query_row("SELECT COUNT(*) FROM message_parts WHERE message_id=?1 AND attachment_state='attached_not_transferred'", [id], |r| r.get(0)).unwrap();
    assert_eq!(attachments, 2);
    drop(db);
    let stored = workspace.read_message(&Session::owner(), id).unwrap();
    assert_eq!(serde_json::to_value(stored).unwrap(), request["parts"]);
    drop(workspace);
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    assert_eq!(
        serde_json::to_value(workspace.read_message(&Session::owner(), id).unwrap()).unwrap(),
        request["parts"]
    );
}

#[test]
fn checks_authority_before_returning_an_old_receipt() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let request = serde_json::to_vec(&fixture["frozenRequest"]).unwrap();
    assert_eq!(
        serde_json::to_value(workspace.submit(&Session::owner(), &request)).unwrap()["status"],
        "ok"
    );
    let query = serde_json::to_vec(
        &json!({"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":"c1"}),
    )
    .unwrap();
    let mut other = Session::owner();
    other.actor = "other".into();
    for bytes in [&request, &query] {
        let response = serde_json::to_value(workspace.submit(&other, bytes)).unwrap();
        assert_eq!(response["code"], "unavailable");
        assert!(response.get("receipt").is_none());
    }
    let mut old = Session::owner();
    old.authority_generation = "0".into();
    for bytes in [&request, &query] {
        let response = serde_json::to_value(workspace.submit(&old, bytes)).unwrap();
        assert_eq!(response["code"], "expired");
        assert!(response.get("receipt").is_none());
    }
    let mut no_grants = Session::owner();
    no_grants.grants.clear();
    assert_eq!(
        serde_json::to_value(workspace.submit(&no_grants, &query)).unwrap()["code"],
        "unavailable"
    );
}

#[test]
fn refuses_stale_authority_and_hidden_targets_without_committing() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = fixture["frozenRequest"].clone();
    let before = workspace.query(
        &Session::owner(),
        sandy_core::protocol::Query::GetOverview {
            view_ref: "general".into(),
        },
    );
    request["authorityGeneration"] = json!("0");
    assert_eq!(
        serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&request).unwrap())
        )
        .unwrap()["code"],
        "expired"
    );
    request["authorityGeneration"] = json!("1");
    request["replyTo"] = json!("hidden");
    assert_eq!(
        serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&request).unwrap())
        )
        .unwrap()["code"],
        "unavailable"
    );
    request.as_object_mut().unwrap().remove("replyTo");
    request["channelId"] = json!("missing");
    assert_eq!(
        serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&request).unwrap())
        )
        .unwrap()["code"],
        "unavailable"
    );
    assert_eq!(
        workspace.query(
            &Session::owner(),
            sandy_core::protocol::Query::GetOverview {
                view_ref: "general".into()
            }
        ),
        before
    );
}

#[test]
fn opens_private_store_and_holds_workspace_lock() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    assert_eq!(
        open_workspace(temp.path(), FixedClock)
            .err()
            .unwrap()
            .kind(),
        std::io::ErrorKind::WouldBlock
    );
    let state = temp.path().join("state");
    assert_eq!(
        std::fs::metadata(&state).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let path = state.join("workspace.db");
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let row: (i64, String, String) = db
        .query_row(
            "SELECT version,name,sha256 FROM schema_migrations",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(row.0, 1);
    assert_eq!(row.1, "001-work.sql");
    assert_eq!(row.2.len(), 64);
    drop(db);
    drop(workspace);
    assert!(open_workspace(temp.path(), FixedClock).is_ok());
}

#[test]
fn replay_does_not_depend_on_new_random_ids() {
    use sandy_core::ports::IdSource;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct LimitedIds(AtomicUsize);
    impl IdSource for LimitedIds {
        fn id(&self, prefix: &str) -> std::io::Result<String> {
            let n = self.0.fetch_add(1, Ordering::SeqCst);
            if n >= 4 {
                return Err(std::io::Error::other("random source unavailable"));
            }
            Ok(format!("{prefix}{n:032x}"))
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let workspace = sandy_host::workspace::open_workspace_with_ids(
        temp.path(),
        FixedClock,
        LimitedIds(AtomicUsize::new(0)),
    )
    .unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let request = serde_json::to_vec(&fixture["frozenRequest"]).unwrap();
    let first = workspace.submit(&Session::owner(), &request);
    assert!(matches!(
        first,
        sandy_core::protocol::Reply::Accepted { .. }
    ));
    assert_eq!(
        workspace.submit(&Session::owner(), &request),
        first,
        "replay must return the receipt without new IDs"
    );
}

#[test]
fn reply_round_trips_with_its_receipt() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let reply = workspace.submit(
        &Session::owner(),
        &serde_json::to_vec(&fixture["frozenRequest"]).unwrap(),
    );
    let decoded: sandy_core::protocol::Reply =
        serde_json::from_slice(&serde_json::to_vec(&reply).unwrap()).unwrap();
    assert_eq!(reply, decoded);
}

#[test]
fn migration_has_result_provenance_columns() {
    let temp = tempfile::tempdir().unwrap();
    let _workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let db = rusqlite::Connection::open_with_flags(
        temp.path().join("state/workspace.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let mut statement = db.prepare("PRAGMA table_info(results)").unwrap();
    let columns: Vec<String> = statement
        .query_map([], |row| row.get(1))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for column in [
        "source_id",
        "source_version",
        "direction_revision",
        "language",
        "artifact_ref",
        "size",
        "digest",
        "status",
    ] {
        assert!(
            columns.iter().any(|name| name == column),
            "missing result provenance column: {column}"
        );
    }
}

#[test]
fn rejects_invalid_parts_and_enforces_request_limits() {
    use sandy_core::protocol::{RefusalCode, decode_request};
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = fixture["frozenRequest"].clone();
    request["parts"] = json!([{ "kind":"text", "text":"x".repeat(48 * 1024), "marks":[] }]);
    assert!(decode_request(&serde_json::to_vec(&request).unwrap()).is_ok());
    request["parts"][0]["text"] = json!("x".repeat(48 * 1024 + 1));
    assert_eq!(
        decode_request(&serde_json::to_vec(&request).unwrap()),
        Err(RefusalCode::InvalidRequest)
    );
    request["parts"] = json!(vec![json!({"kind":"text","text":"x","marks":[]}); 200]);
    assert!(decode_request(&serde_json::to_vec(&request).unwrap()).is_ok());
    request["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"text","text":"x","marks":[]}));
    assert_eq!(
        decode_request(&serde_json::to_vec(&request).unwrap()),
        Err(RefusalCode::InvalidRequest)
    );
    request = fixture["frozenRequest"].clone();
    request["commandId"] = json!("x".repeat(129));
    assert_eq!(
        decode_request(&serde_json::to_vec(&request).unwrap()),
        Err(RefusalCode::InvalidRequest)
    );
    request["commandId"] = json!("é");
    assert_eq!(
        decode_request(&serde_json::to_vec(&request).unwrap()),
        Err(RefusalCode::InvalidRequest)
    );
    request = fixture["frozenRequest"].clone();
    request["parts"][0]["marks"] =
        json!([{"kind":"link","url":"https://example.test", "extra":true}]);
    assert_eq!(
        decode_request(&serde_json::to_vec(&request).unwrap()),
        Err(RefusalCode::InvalidRequest)
    );
    let duplicate = br#"{"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":"a","commandId":"b"}"#;
    assert_eq!(decode_request(duplicate), Err(RefusalCode::InvalidRequest));
}

#[test]
fn reopens_a_committed_receipt_without_new_random_ids() {
    use sandy_core::ports::IdSource;
    struct NoIds;
    impl IdSource for NoIds {
        fn id(&self, _prefix: &str) -> std::io::Result<String> {
            Err(std::io::Error::other("random source unavailable"))
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let request = serde_json::to_vec(&fixture["frozenRequest"]).unwrap();
    let first = {
        let workspace = open_workspace(temp.path(), FixedClock).unwrap();
        workspace.submit(&Session::owner(), &request)
    };
    let workspace =
        sandy_host::workspace::open_workspace_with_ids(temp.path(), FixedClock, NoIds).unwrap();
    assert_eq!(workspace.submit(&Session::owner(), &request), first);
}

#[test]
fn relates_three_outcomes_to_one_message() {
    use sandy_core::protocol::{Query, RefusalCode};
    use sandy_host::workspace::Interpretation;
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let request = serde_json::to_vec(&fixture["frozenRequest"]).unwrap();
    let first = serde_json::to_value(workspace.submit(&Session::owner(), &request)).unwrap();
    let id = first["receipt"]["message"]["messageId"].as_str().unwrap();
    let overview = || {
        serde_json::to_value(workspace.query(
            &Session::owner(),
            Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap()["view"]
            .clone()
    };
    let before = overview();
    {
        let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
        db.execute("INSERT INTO channels(id,workspace_id,name) SELECT 'private',id,'Private' FROM workspace", []).unwrap();
        db.execute(
            "INSERT INTO changes(change_id,channel_id) VALUES('hidden-change','private')",
            [],
        )
        .unwrap();
    }
    assert_eq!(
        overview(),
        before,
        "hidden activity must not change the visible revision"
    );
    assert_eq!(
        before["revision"], first["receipt"]["change"],
        "overview revision must be the opaque visible change ID"
    );
    workspace
        .attach_work(
            id,
            Interpretation::Outcomes(vec![None, Some("Which date?".into()), None]),
        )
        .unwrap();
    let after = overview();
    assert_ne!(before["revision"], after["revision"]);
    assert_eq!(after, overview());
    let work = after["work"].as_array().unwrap();
    assert_eq!(work.len(), 3);
    assert!(work.iter().all(|w| w["messageId"] == id));
    assert_eq!(work.iter().filter(|w| w["state"] == "waiting").count(), 1);
    assert_eq!(after["questions"].as_array().unwrap().len(), 1);
    assert_eq!(after["questions"][0]["messageId"], id);
    assert_eq!(
        workspace.attach_work(id, Interpretation::None),
        Err(RefusalCode::Conflict)
    );
    assert_eq!(
        serde_json::to_value(workspace.submit(&Session::owner(), &request)).unwrap()["receipt"],
        first["receipt"]
    );
    let mut chat = fixture["frozenRequest"].clone();
    chat["commandId"] = json!("chat-command");
    chat["clientMessageId"] = json!("chat-message");
    let chat_reply = serde_json::to_value(
        workspace.submit(&Session::owner(), &serde_json::to_vec(&chat).unwrap()),
    )
    .unwrap();
    let chat_id = chat_reply["receipt"]["message"]["messageId"]
        .as_str()
        .unwrap();
    workspace
        .attach_work(chat_id, Interpretation::None)
        .unwrap();
    assert_eq!(
        workspace.attach_work(chat_id, Interpretation::None),
        Err(RefusalCode::Conflict)
    );
    assert_eq!(overview()["work"].as_array().unwrap().len(), 3);
    let persisted = overview();
    drop(workspace);
    let reopened = open_workspace(temp.path(), FixedClock).unwrap();
    let reopened_view = serde_json::to_value(reopened.query(
        &Session::owner(),
        Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    assert_eq!(reopened_view["view"], persisted);
    assert_eq!(
        reopened.attach_work(id, Interpretation::None),
        Err(RefusalCode::Conflict)
    );
}

#[test]
fn never_points_at_missing_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let request = json!({"protocol":{"major":1,"minor":0},"operation":"OpenResult","resultId":"missing","version":"1"});
    let reply = serde_json::to_value(
        workspace.submit(&Session::owner(), &serde_json::to_vec(&request).unwrap()),
    )
    .unwrap();
    assert_eq!(
        reply["code"], "unavailable",
        "missing result must be unavailable"
    );
    let result = result_fixture(&workspace);
    workspace.publish_result(&Session::owner(), result).unwrap();
    let opened = query_result(&workspace, &Session::owner(), "1");
    std::fs::remove_file(object_path(temp.path(), &opened)).unwrap();
    assert_eq!(
        query_result(&workspace, &Session::owner(), "1")["code"],
        "unavailable"
    );
    let view = serde_json::to_value(workspace.query(
        &Session::owner(),
        sandy_core::protocol::Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    assert_eq!(view["view"]["results"][0]["status"], "unavailable");
}

fn result_fixture(
    workspace: &sandy_host::workspace::Workspace,
) -> sandy_host::workspace::PublishResult {
    use sandy_host::workspace::{Check, Interpretation, PublishResult, Verdict};
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let reply = serde_json::to_value(workspace.submit(
        &Session::owner(),
        &serde_json::to_vec(&fixture["frozenRequest"]).unwrap(),
    ))
    .unwrap();
    let message = reply["receipt"]["message"]["messageId"]
        .as_str()
        .unwrap()
        .to_owned();
    workspace
        .attach_work(&message, Interpretation::Outcomes(vec![None]))
        .unwrap();
    let view = serde_json::to_value(workspace.query(
        &Session::owner(),
        sandy_core::protocol::Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    PublishResult {
        result_id: "result".into(),
        version: "1".into(),
        outcome_id: view["view"]["work"][0]["workId"].as_str().unwrap().into(),
        message_id: message,
        expected_current: None,
        direction_revision: view["view"]["work"][0]["revision"].as_str().unwrap().into(),
        source_id: "source".into(),
        source_version: "1".into(),
        source_digest: "source-digest".into(),
        language: "en".into(),
        media_type: "text/plain".into(),
        purpose: "check text".into(),
        checks: vec![Check {
            name: "content".into(),
            outcome: "passed".into(),
            evidence: "matched".into(),
        }],
        verdict: Verdict::Checked,
        bytes: b"first bytes".to_vec(),
    }
}
fn query_result(
    workspace: &sandy_host::workspace::Workspace,
    session: &Session,
    version: &str,
) -> Value {
    let req = json!({"protocol":{"major":1,"minor":0},"operation":"OpenResult","resultId":"result","version":version});
    serde_json::to_value(workspace.submit(session, &serde_json::to_vec(&req).unwrap())).unwrap()
}
fn object_path(root: &std::path::Path, response: &Value) -> std::path::PathBuf {
    root.join("files/objects")
        .join(response["result"]["artifact"]["digest"].as_str().unwrap())
}

#[test]
fn a_failed_flush_publishes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let result = result_fixture(&workspace);
    workspace.set_test_flush_failure(true);
    assert!(
        workspace
            .publish_result(&Session::owner(), result.clone())
            .is_err()
    );
    assert_eq!(
        query_result(&workspace, &Session::owner(), "1")["code"],
        "unavailable"
    );
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM current_results", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    workspace.set_test_flush_failure(false);
    workspace
        .publish_result(&Session::owner(), result.clone())
        .unwrap();
    let mut next = result;
    next.version = "2".into();
    next.expected_current = Some("1".into());
    workspace.set_test_flush_failure(true);
    assert!(workspace.publish_result(&Session::owner(), next).is_err());
    assert_eq!(
        query_result(&workspace, &Session::owner(), "1")["result"]["current"],
        true
    );
    assert_eq!(
        query_result(&workspace, &Session::owner(), "2")["code"],
        "unavailable"
    );
}
#[test]
fn opens_the_exact_version_or_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let mut result = result_fixture(&workspace);
    workspace
        .publish_result(&Session::owner(), result.clone())
        .unwrap();
    let first = query_result(&workspace, &Session::owner(), "1");
    assert_eq!(
        std::fs::metadata(object_path(temp.path(), &first))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o400
    );
    for name in ["files", "files/staging", "files/objects"] {
        assert_eq!(
            std::fs::metadata(temp.path().join(name))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
    result.version = "2".into();
    result.expected_current = Some("1".into());
    result.bytes = vec![b'x'; 40000];
    workspace
        .publish_result(&Session::owner(), result.clone())
        .unwrap();
    let second = query_result(&workspace, &Session::owner(), "2");
    assert_eq!(
        query_result(&workspace, &Session::owner(), "1")["result"]["status"],
        "historical"
    );
    assert_eq!(
        query_result(&workspace, &Session::owner(), "3")["code"],
        "unavailable"
    );
    let mut other = Session::owner();
    other.actor = "other".into();
    assert_eq!(query_result(&workspace, &other, "2")["code"], "unavailable");
    let request = |offset, length| json!({"protocol":{"major":1,"minor":0},"operation":"ReadArtifact","resultId":"result","version":"2","offset":offset,"length":length});
    let mut encoded = String::new();
    for (offset, length) in [(0, 32766), (32766, 7234)] {
        let reply = serde_json::to_value(workspace.submit(
            &Session::owner(),
            &serde_json::to_vec(&request(offset, length)).unwrap(),
        ))
        .unwrap();
        encoded.push_str(reply["data"].as_str().unwrap());
    }
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut decoded = Vec::new();
    for chunk in encoded.as_bytes().as_chunks::<4>().0 {
        let mut value = 0u32;
        for byte in chunk {
            value = (value << 6)
                | if *byte == b'=' {
                    0
                } else {
                    alphabet.iter().position(|b| b == byte).unwrap() as u32
                };
        }
        decoded.push((value >> 16) as u8);
        if chunk[2] != b'=' {
            decoded.push((value >> 8) as u8);
        }
        if chunk[3] != b'=' {
            decoded.push(value as u8);
        }
    }
    assert_eq!(decoded, result.bytes);
    let path = object_path(temp.path(), &second);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    for bad in [vec![b'y'; 40000], vec![b'x'; 3]] {
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::write(&path, bad).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o400)).unwrap();
        assert_eq!(
            query_result(&workspace, &Session::owner(), "2")["code"],
            "unavailable"
        );
        assert_eq!(
            query_result(&workspace, &Session::owner(), "1")["status"],
            "ok"
        );
    }
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        query_result(&workspace, &Session::owner(), "2")["code"],
        "unavailable"
    );
    assert!(object_path(temp.path(), &first).exists());
}
#[test]
fn keeps_one_current_pointer_per_outcome() {
    use std::sync::Arc;
    let temp = tempfile::tempdir().unwrap();
    let workspace = Arc::new(open_workspace(temp.path(), FixedClock).unwrap());
    let result = result_fixture(&workspace);
    workspace
        .publish_result(&Session::owner(), result.clone())
        .unwrap();
    let threads: Vec<_> = ["2", "3"]
        .into_iter()
        .map(|version| {
            let workspace = Arc::clone(&workspace);
            let mut result = result.clone();
            result.version = version.into();
            result.expected_current = Some("1".into());
            result.bytes = version.as_bytes().to_vec();
            std::thread::spawn(move || workspace.publish_result(&Session::owner(), result))
        })
        .collect();
    let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM current_results", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        query_result(&workspace, &Session::owner(), "1")["result"]["status"],
        "historical"
    );
    let current: String = db
        .query_row("SELECT result_version FROM current_results", [], |r| {
            r.get(0)
        })
        .unwrap();
    let mut candidate = result.clone();
    candidate.version = "incomplete".into();
    candidate.expected_current = Some(current.clone());
    candidate.verdict = sandy_host::workspace::Verdict::Incomplete;
    workspace
        .publish_result(&Session::owner(), candidate)
        .unwrap();
    assert_eq!(
        query_result(&workspace, &Session::owner(), "incomplete")["result"]["current"],
        false
    );
    assert_eq!(
        query_result(&workspace, &Session::owner(), &current)["result"]["current"],
        true
    );
}
#[test]
fn collects_only_real_orphans() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let result = result_fixture(&workspace);
    workspace.publish_result(&Session::owner(), result).unwrap();
    let objects = temp.path().join("files/objects");
    let staging = temp.path().join("files/staging");
    std::fs::write(staging.join("stage-old"), b"orphan").unwrap();
    std::fs::write(staging.join("stage-live"), b"live").unwrap();
    for name in ["stage-old", "stage-live"] {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(staging.join(name))
            .unwrap();
        file.set_times(
            std::fs::FileTimes::new()
                .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1)),
        )
        .unwrap();
    }
    for name in ["old", "held", "live", "fresh"] {
        std::fs::write(objects.join(name), b"orphan").unwrap();
    }
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    db.execute("INSERT INTO artifact_holds VALUES('held')", [])
        .unwrap();
    db.execute("INSERT INTO live_artifacts VALUES('live')", [])
        .unwrap();
    db.execute("INSERT INTO live_artifacts VALUES('stage-live')", [])
        .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert_eq!(
        workspace
            .collect_orphans(UnixMillis(now), std::time::Duration::from_secs(60))
            .unwrap(),
        1
    );
    assert!(!staging.join("stage-old").exists());
    assert!(staging.join("stage-live").exists());
    for name in ["old", "held", "live"] {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(objects.join(name))
            .unwrap();
        file.set_times(
            std::fs::FileTimes::new().set_modified(
                std::time::UNIX_EPOCH + std::time::Duration::from_millis(now - 120_000),
            ),
        )
        .unwrap();
    }
    assert_eq!(
        workspace
            .collect_orphans(UnixMillis(now), std::time::Duration::from_secs(60))
            .unwrap(),
        1
    );
    assert!(objects.join("fresh").exists());
    assert!(objects.join("held").exists());
    assert!(objects.join("live").exists());
    assert!(!objects.join("old").exists());
}

#[test]
fn survives_each_publish_crash_point() {
    use sandy_core::ports::IdSource;
    struct Ids;
    impl IdSource for Ids {
        fn id(&self, prefix: &str) -> std::io::Result<String> {
            Ok(format!("{prefix}unused"))
        }
    }
    if let Ok(path) = std::env::var("SANDY_PUBLISH_CRASH_WORKSPACE") {
        let point = std::env::var("SANDY_PUBLISH_CRASH_POINT").unwrap();
        let workspace = sandy_host::workspace::open_workspace_with_hook(
            std::path::Path::new(&path),
            FixedClock,
            Ids,
            move |name| {
                if name == point {
                    std::process::abort();
                }
            },
        )
        .unwrap();
        let db = rusqlite::Connection::open(std::path::Path::new(&path).join("state/workspace.db"))
            .unwrap();
        let (outcome, message, direction): (String, String, String) = db
            .query_row("SELECT id,message_id,revision FROM work LIMIT 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        drop(db);
        let result = sandy_host::workspace::PublishResult {
            result_id: "result".into(),
            version: "2".into(),
            outcome_id: outcome,
            message_id: message,
            expected_current: Some("1".into()),
            direction_revision: direction,
            source_id: "source".into(),
            source_version: "1".into(),
            source_digest: "source-digest".into(),
            language: "en".into(),
            media_type: "text/plain".into(),
            purpose: "check text".into(),
            checks: vec![sandy_host::workspace::Check {
                name: "content".into(),
                outcome: "passed".into(),
                evidence: "matched".into(),
            }],
            verdict: sandy_host::workspace::Verdict::Checked,
            bytes: b"new bytes".to_vec(),
        };
        workspace.publish_result(&Session::owner(), result).unwrap();
        panic!("crash hook was not reached");
    }
    for point in [
        "before_promote",
        "after_promote_before_commit",
        "after_commit_before_reply",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let workspace = open_workspace(temp.path(), FixedClock).unwrap();
        let result = result_fixture(&workspace);
        workspace.publish_result(&Session::owner(), result).unwrap();
        drop(workspace);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "survives_each_publish_crash_point",
                "--nocapture",
            ])
            .env("SANDY_PUBLISH_CRASH_WORKSPACE", temp.path())
            .env("SANDY_PUBLISH_CRASH_POINT", point)
            .status()
            .unwrap();
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(nix::libc::SIGABRT));
        let workspace = open_workspace(temp.path(), FixedClock).unwrap();
        let old = query_result(&workspace, &Session::owner(), "1");
        let new = query_result(&workspace, &Session::owner(), "2");
        if point == "after_commit_before_reply" {
            assert_eq!(new["result"]["current"], true);
            assert_eq!(old["result"]["status"], "historical");
        } else {
            assert_eq!(old["result"]["current"], true);
            assert_eq!(new["code"], "unavailable");
        }
    }
}

#[test]
fn opens_populated_schema_001() {
    use sandy_core::ports::IdSource;
    struct FixedIds(std::sync::atomic::AtomicUsize);
    impl IdSource for FixedIds {
        fn id(&self, prefix: &str) -> std::io::Result<String> {
            Ok(format!(
                "{prefix}{:04}",
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            ))
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let workspace = sandy_host::workspace::open_workspace_with_ids(
        temp.path(),
        FixedClock,
        FixedIds(std::sync::atomic::AtomicUsize::new(0)),
    )
    .unwrap();
    let result = result_fixture(&workspace);
    workspace.publish_result(&Session::owner(), result).unwrap();
    drop(workspace);
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    assert_eq!(
        query_result(&workspace, &Session::owner(), "1")["result"]["current"],
        true
    );
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    let (version, created, message): (i64,i64,String) = db.query_row("SELECT (SELECT version FROM schema_migrations),(SELECT created FROM messages),(SELECT id FROM messages)", [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!((version, created, message.as_str()), (1, 1234, "msg_0002"));
}

#[test]
fn result_exchange_fixtures_match() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/result-exchanges.json"
    ))
    .unwrap();
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let mut result = result_fixture(&workspace);
    result.bytes = b"abc".to_vec();
    workspace
        .publish_result(&Session::owner(), result.clone())
        .unwrap();
    for case in cases {
        let request = serde_json::to_vec(&case["request"]).unwrap();
        assert!(sandy_core::protocol::decode_request(&request).is_ok());
        let actual = serde_json::to_value(workspace.submit(&Session::owner(), &request)).unwrap();
        let mut expected = case["reply"].clone();
        if expected.get("result").is_some() {
            expected["result"]["outcomeId"] = json!(result.outcome_id);
            expected["result"]["messageId"] = json!(result.message_id);
            expected["result"]["directionRevision"] = json!(result.direction_revision);
        }
        assert_eq!(actual, expected, "{}", case["name"]);
        let decoded: sandy_core::protocol::Reply = serde_json::from_value(actual.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), actual);
    }
}
