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
        "INSERT INTO schema_migrations VALUES(5,'future','digest',0)",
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
fn keeps_every_part_and_mark_the_app_can_send() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let app: Value = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/message-parts.json"
    ))
    .unwrap();
    let mut request = fixture["frozenRequest"].clone();
    request["parts"] = app["parts"].clone();
    let session = Session::owner();
    let reply =
        serde_json::to_value(workspace.submit(&session, &serde_json::to_vec(&request).unwrap()))
            .unwrap();
    assert_eq!(reply["status"], "ok", "{reply}");
    let id = reply["receipt"]["message"]["messageId"].as_str().unwrap();
    let stored = serde_json::to_value(workspace.read_message(&session, id).unwrap()).unwrap();
    assert_eq!(stored, app["parts"]);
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
    assert_ne!(
        before["revision"], "0",
        "a visible message must move the revision of an empty view"
    );
    for item in ["a1", "a2"] {
        workspace.verify_test_input(id, item).unwrap();
    }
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
    for item in ["a1", "a2"] {
        workspace.verify_test_input(chat_id, item).unwrap();
    }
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
    for item in ["a1", "a2"] {
        workspace.verify_test_input(&message, item).unwrap();
    }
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
            outcome: sandy_host::workspace::CheckOutcome::Pass,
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
    {
        let name = "stage-old";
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
    for name in ["old", "held", "fresh"] {
        std::fs::write(objects.join(name), b"orphan").unwrap();
    }
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    db.execute("INSERT INTO artifact_holds VALUES('held')", [])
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
    for name in ["old", "held"] {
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
                outcome: sandy_host::workspace::CheckOutcome::Pass,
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
        "before_publish_commit",
        "after_commit_before_reply",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let workspace = open_workspace(temp.path(), FixedClock).unwrap();
        let result = result_fixture(&workspace);
        workspace.publish_result(&Session::owner(), result).unwrap();
        let before = serde_json::to_value(workspace.query(
            &Session::owner(),
            sandy_core::protocol::Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap()["view"]["revision"]
            .clone();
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
        let after = serde_json::to_value(workspace.query(
            &Session::owner(),
            sandy_core::protocol::Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap()["view"]["revision"]
            .clone();
        assert_eq!(before != after, point == "after_commit_before_reply");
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

#[test]
fn old_evidence_stays_readable() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let result = result_fixture(&workspace);
    workspace.publish_result(&Session::owner(), result).unwrap();
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    let old = r#"{"name":"content","outcome":"pass","evidence":"matched"}"#;
    db.execute("UPDATE checks SET body=?1", [old]).unwrap();
    drop(db);
    let opened = query_result(&workspace, &Session::owner(), "1");
    assert_eq!(
        opened["result"]["checks"][0]["evidence"],
        json!({"found":"matched"})
    );
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    let stored: String = db
        .query_row("SELECT body FROM checks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stored, old);
}

#[test]
fn queues_the_next_request_once_and_in_order() {
    use sandy_host::workspace::Interpretation;
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = fixture["frozenRequest"].clone();
    let submit = |request: &Value| {
        serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(request).unwrap()),
        )
        .unwrap()
    };
    let first = submit(&request);
    let id = first["receipt"]["message"]["messageId"].as_str().unwrap();
    for item in ["a1", "a2"] {
        workspace.verify_test_input(id, item).unwrap();
    }
    workspace
        .attach_work(id, Interpretation::Outcomes(vec![None]))
        .unwrap();
    let overview = submit(
        &json!({"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":"general"}),
    );
    let target = &overview["view"]["work"][0];
    request["commandId"] = json!("queue-command");
    request["clientMessageId"] = json!("queue-message");
    request["timing"] = json!({"kind":"queue_next","targetWorkId":target["workId"],"targetRevision":target["revision"]});
    let original_request = request.clone();
    let queued = submit(&request);
    assert_eq!(queued["status"], "ok", "queue submission must be accepted");
    assert_eq!(submit(&request), queued);
    assert_eq!(queued["receipt"]["queue"].as_array().unwrap().len(), 1);
    let first_id = queued["receipt"]["queue"][0]["queueEntryId"]
        .as_str()
        .unwrap();
    request["commandId"] = json!("queue-command-2");
    request["clientMessageId"] = json!("queue-message-2");
    let second = submit(&request);
    let second_id = second["receipt"]["queue"][0]["queueEntryId"]
        .as_str()
        .unwrap();
    assert_ne!(first_id, second_id);
    assert_eq!(
        workspace
            .claim_next_queued(target["workId"].as_str().unwrap())
            .unwrap(),
        None
    );
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    db.execute(
        "UPDATE work SET state='finished' WHERE id=?1",
        [target["workId"].as_str().unwrap()],
    )
    .unwrap();
    let view = submit(
        &json!({"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":"general"}),
    );
    assert_eq!(view["view"]["queue"][0]["queueEntryId"], first_id);
    assert_eq!(view["view"]["queue"][1]["queueEntryId"], second_id);
    assert_eq!(
        workspace
            .claim_next_queued(target["workId"].as_str().unwrap())
            .unwrap()
            .as_deref(),
        Some(first_id)
    );
    assert_eq!(
        workspace
            .claim_next_queued(target["workId"].as_str().unwrap())
            .unwrap()
            .as_deref(),
        Some(second_id)
    );
    assert_eq!(
        workspace
            .claim_next_queued(target["workId"].as_str().unwrap())
            .unwrap(),
        None
    );
    request["commandId"] = json!("stale");
    request["clientMessageId"] = json!("stale-message");
    request["timing"]["targetRevision"] = json!("old");
    assert_eq!(submit(&request)["code"], "conflict");
    drop(db);
    drop(workspace);
    let reopened = open_workspace(temp.path(), FixedClock).unwrap();
    let replay = serde_json::to_value(reopened.submit(
        &Session::owner(),
        &serde_json::to_vec(&original_request).unwrap(),
    ))
    .unwrap();
    assert_eq!(replay, queued);
    assert_eq!(
        reopened
            .claim_next_queued(target["workId"].as_str().unwrap())
            .unwrap(),
        None
    );
}

#[test]
fn waits_for_missing_inputs_without_losing_the_message() {
    use sandy_host::workspace::Interpretation;
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut pending_request = fixture["frozenRequest"].clone();
    pending_request["parts"][1]["transferState"] = json!("transferring");
    let request = serde_json::to_vec(&pending_request).unwrap();
    let reply = serde_json::to_value(workspace.submit(&Session::owner(), &request)).unwrap();
    assert_eq!(
        reply["status"], "ok",
        "a transferring input must be accepted as pending"
    );
    let id = reply["receipt"]["message"]["messageId"].as_str().unwrap();
    assert!(
        workspace
            .attach_work(id, Interpretation::Outcomes(vec![None]))
            .is_err(),
        "interpretation must wait for missing inputs"
    );
    let initial = serde_json::to_value(workspace.query(
        &Session::owner(),
        sandy_core::protocol::Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    assert_eq!(
        initial["view"]["messages"][0]["inputs"],
        json!([{"itemId":"a1","state":"pending"},{"itemId":"a2","state":"pending"}]),
        "each input must report its own state"
    );
    assert_eq!(
        workspace.read_message(&Session::owner(), id).unwrap().len(),
        4
    );
    for item in ["a1", "a2"] {
        workspace.verify_test_input(id, item).unwrap();
    }
    let verified = serde_json::to_value(workspace.query(
        &Session::owner(),
        sandy_core::protocol::Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    assert_eq!(
        verified["view"]["messages"][0]["inputs"],
        json!([{"itemId":"a1","state":"available"},{"itemId":"a2","state":"available"}]),
        "a verified input must not stay pending"
    );
    workspace
        .attach_work(id, Interpretation::Outcomes(vec![None]))
        .unwrap();
    let send = |v: &Value| {
        serde_json::to_value(workspace.submit(&Session::owner(), &serde_json::to_vec(v).unwrap()))
            .unwrap()
    };
    let overview = || {
        send(
            &json!({"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":"general"}),
        )
    };
    let target = overview()["view"]["work"][0].clone();
    let mut follow = fixture["frozenRequest"].clone();
    follow["commandId"] = json!("follow");
    follow["clientMessageId"] = json!("follow-msg");
    follow["timing"] = json!({"kind":"queue_next","targetWorkId":target["workId"],"targetRevision":target["revision"]});
    let queued = send(&follow);
    let q = &queued["receipt"]["queue"][0];
    let mut parts = follow["parts"].as_array().unwrap().clone();
    parts.pop();
    let edit = json!({"protocol":{"major":1,"minor":0},"operation":"EditQueued","commandId":"remove-input","authorityGeneration":"1","queueEntryId":q["queueEntryId"],"expectedRevision":q["revision"],"change":{"kind":"replace_parts","parts":parts}});
    let edited = send(&edit);
    assert_eq!(edited["status"], "ok");
    let now = json!({"protocol":{"major":1,"minor":0},"operation":"EditQueued","commandId":"now","authorityGeneration":"1","queueEntryId":q["queueEntryId"],"expectedRevision":edited["receipt"]["queue"][0]["revision"],"change":{"kind":"send_now"}});
    let started = send(&now);
    let follow_id = queued["receipt"]["message"]["messageId"].as_str().unwrap();
    assert_eq!(overview()["view"]["work"][1]["state"], "pending_inputs");
    assert!(
        workspace
            .attach_work(follow_id, Interpretation::None)
            .is_err()
    );
    let before_revision = overview()["view"]["revision"].clone();
    workspace.verify_test_input(follow_id, "a1").unwrap();
    assert_ne!(
        overview()["view"]["revision"],
        before_revision,
        "input verification must advance the visible revision"
    );
    assert_eq!(
        overview()["view"]["work"][1]["state"],
        "pending",
        "verified inputs must release pending work"
    );
    let message = overview()["view"]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["messageId"] == follow_id)
        .unwrap()
        .clone();
    assert_eq!(
        message["inputState"], "available",
        "removed input must not remain pending"
    );
    assert_eq!(message["parts"], edit["change"]["parts"]);
    assert_eq!(started["status"], "ok");
    workspace
        .attach_work(follow_id, Interpretation::None)
        .unwrap();
}

#[test]
fn a_late_receipt_cannot_change_a_newer_draft() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let reply = serde_json::to_value(workspace.submit(
        &Session::owner(),
        &serde_json::to_vec(&fixture["frozenRequest"]).unwrap(),
    ))
    .unwrap();
    assert_eq!(reply["receipt"]["draft"], fixture["lateReceiptDraft"]);
    assert_eq!(reply["receipt"]["draft"], fixture["frozenRequest"]["draft"]);
    assert_ne!(
        reply["receipt"]["draft"]["revision"],
        fixture["successorDraft"]["revision"]
    );
}

#[test]
fn edits_and_removals_win_only_before_dispatch() {
    use sandy_host::workspace::Interpretation;
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = fixture["frozenRequest"].clone();
    request["parts"] = json!([{"kind":"text","text":"start","marks":[]}]);
    let send = |v: &Value| {
        serde_json::to_value(workspace.submit(&Session::owner(), &serde_json::to_vec(v).unwrap()))
            .unwrap()
    };
    let first = send(&request);
    workspace
        .attach_work(
            first["receipt"]["message"]["messageId"].as_str().unwrap(),
            Interpretation::Outcomes(vec![None]),
        )
        .unwrap();
    let overview = send(
        &json!({"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":"general"}),
    );
    let target = &overview["view"]["work"][0];
    request["commandId"] = json!("q");
    request["clientMessageId"] = json!("qm");
    request["timing"] = json!({"kind":"queue_next","targetWorkId":target["workId"],"targetRevision":target["revision"]});
    let queued = send(&request);
    let q = &queued["receipt"]["queue"][0];
    let edit = json!({"protocol":{"major":1,"minor":0},"operation":"EditQueued","commandId":"edit","authorityGeneration":"1","queueEntryId":q["queueEntryId"],"expectedRevision":q["revision"],"change":{"kind":"replace_parts","parts":[{"kind":"text","text":"revised","marks":[]}]}});
    let edited = send(&edit);
    assert_eq!(
        edited["status"], "ok",
        "waiting queue entry must be editable"
    );
    assert_eq!(send(&edit), edited);
    assert_eq!(queued["receipt"]["queue"][0]["parts"], request["parts"]);
    assert_eq!(
        edited["receipt"]["queue"][0]["parts"],
        edit["change"]["parts"]
    );
    let mut altered = edit.clone();
    altered["change"]["parts"][0]["text"] = json!("different");
    assert_eq!(send(&altered)["code"], "conflict");
    request["commandId"] = json!("q2");
    request["clientMessageId"] = json!("qm2");
    let second = send(&request);
    let q2 = &second["receipt"]["queue"][0];
    let make = |command: &str, id: &Value, revision: &Value, change: Value| json!({"protocol":{"major":1,"minor":0},"operation":"EditQueued","commandId":command,"authorityGeneration":"1","queueEntryId":id,"expectedRevision":revision,"change":change});
    let moved = send(&make(
        "move",
        &q2["queueEntryId"],
        &q2["revision"],
        json!({"kind":"move_before","queueEntryId":q["queueEntryId"]}),
    ));
    assert_eq!(moved["status"], "ok");
    let view = send(
        &json!({"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":"general"}),
    );
    assert_eq!(view["view"]["queue"][0]["queueEntryId"], q2["queueEntryId"]);
    let back = send(&make(
        "back",
        &q2["queueEntryId"],
        &moved["receipt"]["queue"][0]["revision"],
        json!({"kind":"move_to_end"}),
    ));
    assert_eq!(back["status"], "ok");
    let removed = send(&make(
        "remove",
        &q2["queueEntryId"],
        &back["receipt"]["queue"][0]["revision"],
        json!({"kind":"remove"}),
    ));
    assert_eq!(removed["status"], "ok");
    let now = make(
        "send-now",
        &q["queueEntryId"],
        &edited["receipt"]["queue"][0]["revision"],
        json!({"kind":"send_now"}),
    );
    let started = send(&now);
    assert_eq!(started["status"], "ok");
    assert_eq!(send(&now), started);
    let id = queued["receipt"]["message"]["messageId"].as_str().unwrap();
    assert_eq!(
        serde_json::to_value(workspace.read_message(&Session::owner(), id).unwrap()).unwrap(),
        edit["change"]["parts"],
        "dispatch must see the edited frozen body"
    );
    for (index, change) in [
        json!({"kind":"replace_parts","parts":[]}),
        json!({"kind":"move_to_end"}),
        json!({"kind":"move_before","queueEntryId":q2["queueEntryId"]}),
        json!({"kind":"remove"}),
        json!({"kind":"send_now"}),
    ]
    .into_iter()
    .enumerate()
    {
        let refused = send(&make(
            &format!("late-{index}"),
            &q["queueEntryId"],
            &edited["receipt"]["queue"][0]["revision"],
            change,
        ));
        assert_eq!(refused["code"], "conflict");
        assert_eq!(refused["started"], true);
        assert_eq!(refused["work"], started["receipt"]["work"][0]);
        let decoded: sandy_core::protocol::Reply = serde_json::from_value(refused.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), refused);
    }
}

#[test]
fn holds_followers_when_the_target_stops() {
    use sandy_host::workspace::Interpretation;
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = fixture["frozenRequest"].clone();
    request["parts"] = json!([{"kind":"text","text":"start","marks":[]}]);
    let send = |v: &Value| {
        serde_json::to_value(workspace.submit(&Session::owner(), &serde_json::to_vec(v).unwrap()))
            .unwrap()
    };
    let first = send(&request);
    workspace
        .attach_work(
            first["receipt"]["message"]["messageId"].as_str().unwrap(),
            Interpretation::Outcomes(vec![None]),
        )
        .unwrap();
    let overview = || {
        send(
            &json!({"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":"general"}),
        )
    };
    let target = overview()["view"]["work"][0].clone();
    request["commandId"] = json!("q");
    request["clientMessageId"] = json!("qm");
    request["timing"] = json!({"kind":"queue_next","targetWorkId":target["workId"],"targetRevision":target["revision"]});
    assert_eq!(send(&request)["status"], "ok");
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    db.execute(
        "UPDATE work SET state='stopped' WHERE id=?1",
        [target["workId"].as_str().unwrap()],
    )
    .unwrap();
    db.execute(
        "UPDATE work SET state='finished' WHERE id=?1",
        [target["workId"].as_str().unwrap()],
    )
    .unwrap();
    assert_eq!(
        overview()["view"]["queue"][0]["state"],
        "held",
        "a stopped follower must remain held for review"
    );
    assert_eq!(
        workspace
            .claim_next_queued(target["workId"].as_str().unwrap())
            .unwrap(),
        None
    );
    db.execute(
        "UPDATE work SET state='needs_permission' WHERE id=?1",
        [target["workId"].as_str().unwrap()],
    )
    .unwrap();
    request["commandId"] = json!("q2");
    request["clientMessageId"] = json!("qm2");
    assert_eq!(send(&request)["status"], "ok");
    db.execute(
        "UPDATE work SET state='finished' WHERE id=?1",
        [target["workId"].as_str().unwrap()],
    )
    .unwrap();
    assert_eq!(
        overview()["view"]["queue"][1]["state"],
        "held",
        "a follower accepted during permission review must remain held"
    );
    request["commandId"] = json!("q3");
    request["clientMessageId"] = json!("qm3");
    assert_eq!(send(&request)["status"], "ok");
    assert_eq!(
        workspace
            .claim_next_queued(target["workId"].as_str().unwrap())
            .unwrap(),
        None,
        "later requests cannot overtake held followers"
    );
    // Nothing starts by itself, but the person who reviews it can send it.
    let held = overview()["view"]["queue"][0].clone();
    let mut now = json!({"protocol":{"major":1,"minor":0},"operation":"EditQueued","commandId":"held-stale","authorityGeneration":"1","queueEntryId":held["queueEntryId"],"expectedRevision":"older","change":{"kind":"send_now"}});
    assert_eq!(send(&now)["code"], "conflict");
    now["commandId"] = json!("held-now");
    now["expectedRevision"] = held["revision"].clone();
    let sent = send(&now);
    assert_eq!(
        sent["status"], "ok",
        "a reviewed follower must not be a dead end"
    );
    assert_eq!(send(&now), sent, "a retry starts nothing new");
    assert_eq!(overview()["view"]["queue"][0]["state"], "claimed");
    db.execute(
        "UPDATE work SET revision='new-direction' WHERE id=?1",
        [target["workId"].as_str().unwrap()],
    )
    .unwrap();
    db.execute(
        "UPDATE work SET revision=?2 WHERE id=?1",
        rusqlite::params![
            target["workId"].as_str().unwrap(),
            target["revision"].as_str().unwrap()
        ],
    )
    .unwrap();
    assert_eq!(
        overview()["view"]["queue"][2]["state"],
        "held",
        "changed targets require review even if reverted"
    );
}

#[test]
fn races_never_start_a_removed_entry() {
    use sandy_host::workspace::Interpretation;
    use std::sync::{Arc, Barrier};
    for seed in 0..200 {
        let temp = tempfile::tempdir().unwrap();
        let workspace = Arc::new(open_workspace(temp.path(), FixedClock).unwrap());
        let fixture: Value =
            serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json"))
                .unwrap();
        let mut request = fixture["frozenRequest"].clone();
        request["parts"] = json!([{"kind":"text","text":"start","marks":[]}]);
        let send = |v: &Value| {
            serde_json::to_value(
                workspace.submit(&Session::owner(), &serde_json::to_vec(v).unwrap()),
            )
            .unwrap()
        };
        let first = send(&request);
        workspace
            .attach_work(
                first["receipt"]["message"]["messageId"].as_str().unwrap(),
                Interpretation::Outcomes(vec![None]),
            )
            .unwrap();
        let view = send(
            &json!({"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":"general"}),
        );
        let target = view["view"]["work"][0].clone();
        request["commandId"] = json!("q");
        request["clientMessageId"] = json!("qm");
        request["timing"] = json!({"kind":"queue_next","targetWorkId":target["workId"],"targetRevision":target["revision"]});
        let queued = send(&request);
        let q = queued["receipt"]["queue"][0].clone();
        assert_eq!(
            q["parts"], request["parts"],
            "seed {seed}: receipt must preserve the frozen queue body"
        );
        let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
        db.execute(
            "UPDATE work SET state='finished' WHERE id=?1",
            [target["workId"].as_str().unwrap()],
        )
        .unwrap();
        let barrier = Arc::new(Barrier::new(4));
        let mut threads = Vec::new();
        for index in 0..3 {
            let workspace = Arc::clone(&workspace);
            let barrier = Arc::clone(&barrier);
            let q = q.clone();
            let target = target.clone();
            threads.push(std::thread::spawn(move || {
                barrier.wait();
                let mut random = (seed as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15) ^ ((index as u64 + 1).wrapping_mul(0xbf58476d1ce4e5b9));
                random ^= random >> 30;
                random = random.wrapping_mul(0x94d049bb133111eb);
                for _ in 0..(random % 32) { std::thread::yield_now(); }
                if index==0 { return json!({"claimed":workspace.claim_next_queued(target["workId"].as_str().unwrap()).unwrap()}); }
                let change=if index==1 {json!({"kind":"remove"})} else {json!({"kind":"replace_parts","parts":[{"kind":"text","text":"edit","marks":[]}]})};
                let cmd=json!({"protocol":{"major":1,"minor":0},"operation":"EditQueued","commandId":format!("edit-{index}"),"authorityGeneration":"1","queueEntryId":q["queueEntryId"],"expectedRevision":q["revision"],"change":change});
                let bytes=serde_json::to_vec(&cmd).unwrap(); let first=serde_json::to_value(workspace.submit(&Session::owner(), &bytes)).unwrap();
                let retry=serde_json::to_value(workspace.submit(&Session::owner(), &bytes)).unwrap();
                if first["status"]=="ok" { assert_eq!(first,retry,"seed {seed}"); }
                first
            }));
        }
        barrier.wait();
        let results: Vec<_> = threads
            .into_iter()
            .map(|t| {
                t.join()
                    .unwrap_or_else(|_| panic!("thread failed for seed {seed}"))
            })
            .collect();
        let (state, count):(String,i64)=db.query_row("SELECT state,(SELECT count(*) FROM work WHERE message_id=q.message_id) FROM queued_messages q WHERE id=?1",[q["queueEntryId"].as_str().unwrap()],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert!(
            matches!(state.as_str(), "removed" | "claimed"),
            "seed {seed}: {results:?}; state={state}"
        );
        assert_eq!(
            count,
            i64::from(state == "claimed"),
            "seed {seed}: {results:?}"
        );
    }
}

#[test]
fn a_new_result_moves_the_view_revision() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let result = result_fixture(&workspace);
    let overview = || {
        serde_json::to_value(workspace.query(
            &Session::owner(),
            sandy_core::protocol::Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap()
    };
    let before = overview()["view"]["revision"].clone();
    workspace
        .publish_result(&Session::owner(), result.clone())
        .unwrap();
    let after = overview()["view"]["revision"].clone();
    assert_ne!(before, after, "publication must advance the view revision");
    assert!(workspace.publish_result(&Session::owner(), result).is_err());
    assert_eq!(overview()["view"]["revision"], after);
}

#[test]
fn a_checked_verdict_needs_every_check_to_pass() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let mut result = result_fixture(&workspace);
    let overview = || {
        serde_json::to_value(workspace.query(
            &Session::owner(),
            sandy_core::protocol::Query::GetOverview {
                view_ref: "general".into(),
            },
        ))
        .unwrap()
    };
    workspace
        .publish_result(&Session::owner(), result.clone())
        .unwrap();
    let revision = overview()["view"]["revision"].clone();
    result.version = "2".into();
    result.expected_current = Some("1".into());
    for outcome in [
        sandy_host::workspace::CheckOutcome::Fail,
        sandy_host::workspace::CheckOutcome::Missing,
    ] {
        result.checks[0].outcome = outcome;
        assert_eq!(
            workspace.publish_result(&Session::owner(), result.clone()),
            Err(sandy_core::protocol::RefusalCode::InvalidRequest)
        );
    }
    result.checks.clear();
    assert_eq!(
        workspace.publish_result(&Session::owner(), result.clone()),
        Err(sandy_core::protocol::RefusalCode::InvalidRequest)
    );
    result.checks = vec![sandy_host::workspace::Check {
        name: "check".into(),
        outcome: sandy_host::workspace::CheckOutcome::Pass,
        evidence: "evidence".into(),
    }];
    result.purpose = " ".into();
    assert_eq!(
        workspace.publish_result(&Session::owner(), result.clone()),
        Err(sandy_core::protocol::RefusalCode::InvalidRequest)
    );
    assert_eq!(overview()["view"]["revision"], revision);
    assert_eq!(
        query_result(&workspace, &Session::owner(), "2")["code"],
        "unavailable"
    );
    assert_eq!(
        query_result(&workspace, &Session::owner(), "1")["result"]["current"],
        true
    );
    for (version, verdict, outcome) in [
        (
            "draft",
            sandy_host::workspace::Verdict::Draft,
            sandy_host::workspace::CheckOutcome::Fail,
        ),
        (
            "incomplete",
            sandy_host::workspace::Verdict::Incomplete,
            sandy_host::workspace::CheckOutcome::Missing,
        ),
    ] {
        result.version = version.into();
        result.verdict = verdict;
        result.checks[0].outcome = outcome;
        workspace
            .publish_result(&Session::owner(), result.clone())
            .unwrap();
        assert_eq!(
            query_result(&workspace, &Session::owner(), version)["result"]["current"],
            false
        );
    }
    assert_eq!(overview()["view"]["results"].as_array().unwrap().len(), 3);
}

#[test]
fn the_overview_stays_small_with_a_long_history() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let mut result = result_fixture(&workspace);
    for version in 1..=200 {
        result.version = version.to_string();
        result.expected_current = (version > 1).then(|| (version - 1).to_string());
        workspace
            .publish_result(&Session::owner(), result.clone())
            .unwrap();
    }
    let view = serde_json::to_value(workspace.query(
        &Session::owner(),
        sandy_core::protocol::Query::GetOverview {
            view_ref: "general".into(),
        },
    ))
    .unwrap();
    assert_eq!(
        view["view"]["results"].as_array().unwrap().len(),
        1,
        "only the current version belongs in overview"
    );
    assert!(serde_json::to_vec(&view).unwrap().len() < 65536);
    assert_eq!(
        query_result(&workspace, &Session::owner(), "1")["result"]["version"],
        "1"
    );
    let bytes = workspace.query(
        &Session::owner(),
        sandy_core::protocol::Query::ReadArtifact {
            result_id: "result".into(),
            version: "1".into(),
            offset: 0,
            length: 11,
        },
    );
    assert_eq!(
        serde_json::to_value(bytes).unwrap()["data"],
        "Zmlyc3QgYnl0ZXM="
    );
}

#[test]
fn a_chosen_reference_keeps_its_kind_and_version() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = fixture["frozenRequest"].clone();
    request["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"reference","target":"skill","id":"skill-1","version":"1"}));
    let send = |v: &Value| {
        serde_json::to_value(workspace.submit(&Session::owner(), &serde_json::to_vec(v).unwrap()))
            .unwrap()
    };
    let reply = send(&request);
    assert_eq!(reply["status"], "ok", "a chosen reference must be accepted");
    let id = reply["receipt"]["message"]["messageId"].as_str().unwrap();
    assert_eq!(
        serde_json::to_value(workspace.read_message(&Session::owner(), id).unwrap()).unwrap(),
        request["parts"]
    );
    request["parts"][4]["version"] = json!("2");
    assert_eq!(send(&request)["code"], "conflict");
    request["parts"][4]["target"] = json!("unknown");
    assert_eq!(send(&request)["code"], "invalid_request");
    request["parts"][4]["target"] = json!("skill");
    request["parts"][4]["label"] = json!("extra");
    assert_eq!(send(&request)["code"], "invalid_request");
}

#[test]
fn an_understood_follow_up_keeps_the_work_it_started_with() {
    use sandy_host::workspace::Interpretation;
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = fixture["frozenRequest"].clone();
    request["parts"] = json!([{"kind":"text","text":"Make the list","marks":[]}]);
    let question = Some("Which list?".to_string());
    for (interpretation, states, next) in [
        (Interpretation::None, vec!["finished"], "waiting"),
        (
            Interpretation::Outcomes(vec![None]),
            vec!["pending"],
            "waiting",
        ),
        (
            Interpretation::Outcomes(vec![question, None]),
            vec!["waiting", "pending"],
            "held",
        ),
        (
            Interpretation::Outcomes(vec![None]),
            vec!["stopped"],
            "held",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let overview =
            json!({"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":"general"});
        let (message, started) = {
            let workspace = open_workspace(temp.path(), FixedClock).unwrap();
            let send = |v: &Value| {
                serde_json::to_value(
                    workspace.submit(&Session::owner(), &serde_json::to_vec(v).unwrap()),
                )
                .unwrap()
            };
            let queue = |name: &str, target: &Value| {
                let mut follow = request.clone();
                follow["commandId"] = json!(name);
                follow["clientMessageId"] = json!(format!("{name}-message"));
                follow["timing"] = json!({"kind":"queue_next","targetWorkId":target["workId"],"targetRevision":target["revision"]});
                send(&follow)["receipt"].clone()
            };
            let first = send(&request);
            let id = first["receipt"]["message"]["messageId"].as_str().unwrap();
            workspace
                .attach_work(id, Interpretation::Outcomes(vec![None]))
                .unwrap();
            let queued = queue("follow", &send(&overview)["view"]["work"][0]);
            let entry = &queued["queue"][0];
            let sent = send(
                &json!({"protocol":{"major":1,"minor":0},"operation":"EditQueued","commandId":"now","authorityGeneration":"1","queueEntryId":entry["queueEntryId"],"expectedRevision":entry["revision"],"change":{"kind":"send_now"}}),
            );
            queue("last", &send(&overview)["view"]["work"][1]);
            (
                queued["message"]["messageId"].as_str().unwrap().to_string(),
                sent["receipt"]["work"][0]["workId"].clone(),
            )
        };
        // The host restarts before the started follow-up is understood.
        let workspace = open_workspace(temp.path(), FixedClock).unwrap();
        let stopped = states == ["stopped"];
        if stopped {
            rusqlite::Connection::open(temp.path().join("state/workspace.db"))
                .unwrap()
                .execute(
                    "UPDATE work SET state='stopped' WHERE id=?1",
                    [started.as_str().unwrap()],
                )
                .unwrap();
        }
        assert_eq!(
            workspace.attach_work(&message, interpretation).is_err(),
            stopped,
            "a late reading must not restart stopped work"
        );
        let view = serde_json::to_value(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&overview).unwrap()),
        )
        .unwrap()["view"]
            .clone();
        let work: Vec<_> = view["work"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|w| w["messageId"] == message.as_str())
            .collect();
        assert_eq!(
            work.iter().map(|w| &w["state"]).collect::<Vec<_>>(),
            states,
            "a started follow-up must not gain a second work item"
        );
        assert_eq!(work[0]["workId"], started, "its receipt must stay true");
        if states.contains(&"waiting") {
            assert_eq!(view["questions"][0]["workId"], started);
        }
        assert_eq!(view["queue"][1]["state"], next);
        let claimed = workspace
            .claim_next_queued(started.as_str().unwrap())
            .unwrap();
        assert_eq!(claimed.is_some(), states == ["finished"]);
    }
}

#[test]
fn opens_schema_001_and_adds_decisions_once() {
    struct Ids;
    impl sandy_core::ports::IdSource for Ids {
        fn id(&self, prefix: &str) -> std::io::Result<String> {
            Ok(format!("{prefix}test"))
        }
    }
    if let Ok(path) = std::env::var("SANDY_MIGRATION_CRASH_WORKSPACE") {
        sandy_host::workspace::open_workspace_with_hook(
            std::path::Path::new(&path),
            FixedClock,
            Ids,
            |point| {
                if point == "before_decisions_migration_commit" {
                    std::process::abort();
                }
            },
        )
        .unwrap();
        panic!("migration hook was not reached");
    }
    let temp = tempfile::tempdir().unwrap();
    drop(open_workspace(temp.path(), FixedClock).unwrap());
    let path = temp.path().join("state/workspace.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA foreign_keys=OFF; DROP TABLE decision_shares; DROP TABLE pending_work; DROP TABLE previews; DROP TABLE decision_exclusions; DROP TABLE decision_answers; DROP TABLE decision_memberships; DROP TABLE decision_choices; DROP TABLE decision_revisions; DROP TABLE decisions; DELETE FROM schema_migrations WHERE version=2; INSERT INTO messages SELECT 'preserved',id,'general','owner','fixture','fixture','{\"parts\":[]}',NULL,0,0 FROM workspace;").unwrap();
    drop(db);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "opens_schema_001_and_adds_decisions_once"])
        .env("SANDY_MIGRATION_CRASH_WORKSPACE", temp.path())
        .status()
        .unwrap();
    assert!(!status.success());
    let db = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM schema_migrations WHERE version=2",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM messages WHERE id='preserved'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    drop(db);
    for _ in 0..2 {
        drop(open_workspace(temp.path(), FixedClock).unwrap());
        let db = rusqlite::Connection::open(&path).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM schema_migrations WHERE version=2",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM messages WHERE id='preserved'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
    }
}

#[test]
fn opens_schema_002_and_adds_attempts_once() {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    struct Ids;
    impl sandy_core::ports::IdSource for Ids {
        fn id(&self, prefix: &str) -> std::io::Result<String> {
            Ok(format!("{prefix}new"))
        }
    }
    if let Ok(path) = std::env::var("SANDY_ATTEMPTS_MIGRATION_CRASH") {
        sandy_host::workspace::open_workspace_with_hook(
            std::path::Path::new(&path),
            FixedClock,
            Ids,
            |point| {
                if point == "before_attempts_migration_commit" {
                    std::process::abort()
                }
            },
        )
        .unwrap();
        panic!("migration hook was not reached");
    }
    let temp = tempfile::tempdir().unwrap();
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(temp.path().join("state"))
        .unwrap();
    let path = temp.path().join("state/workspace.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let sql1 = include_str!("../src/store/migrations/001-work.sql");
    let sql2 = include_str!("../src/store/migrations/002-decisions.sql");
    db.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY,name TEXT NOT NULL,sha256 TEXT NOT NULL,applied_at INTEGER NOT NULL) STRICT;").unwrap();
    for (version, name, sql) in [(1, "001-work.sql", sql1), (2, "002-decisions.sql", sql2)] {
        db.execute_batch(sql).unwrap();
        let digest: String = Sha256::digest(sql.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        db.execute(
            "INSERT INTO schema_migrations VALUES(?1,?2,?3,0)",
            rusqlite::params![version, name, digest],
        )
        .unwrap();
    }
    db.execute_batch("INSERT INTO workspace VALUES('w','h',1,'1','active'); INSERT INTO channels VALUES('general','w','General'); INSERT INTO messages VALUES('m','w','general','owner','c','f','{\"parts\":[]}',NULL,0,1); INSERT INTO work VALUES('job','m','general','finished','r'); INSERT INTO directions VALUES('job','r','{}'); INSERT INTO sources VALUES('s','1','digest'); INSERT INTO results VALUES('result','1','m','job','s','1','r','en','artifact','application/pdf','menu',1,'digest','checked'); INSERT INTO current_results VALUES('job','result','1');").unwrap();
    drop(db);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "opens_schema_002_and_adds_attempts_once"])
        .env("SANDY_ATTEMPTS_MIGRATION_CRASH", temp.path())
        .status()
        .unwrap();
    assert!(!status.success());
    let db = rusqlite::Connection::open(&path).unwrap();
    let versions: i64 = db
        .query_row("SELECT count(*) FROM schema_migrations", [], |r| r.get(0))
        .unwrap();
    assert_eq!(versions, 2);
    let rows: i64 = db
        .query_row("SELECT count(*) FROM current_results", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);
    let preserved: (i64, i64, i64) = db.query_row("SELECT (SELECT count(*) FROM messages WHERE id='m'),(SELECT count(*) FROM work WHERE id='job'),(SELECT count(*) FROM results WHERE id='result')", [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(preserved, (1, 1, 1));
    drop(db);
    for _ in 0..2 {
        drop(open_workspace(temp.path(), FixedClock).unwrap());
        let db = rusqlite::Connection::open(&path).unwrap();
        let values:(i64,i64,String)=db.query_row("SELECT (SELECT count(*) FROM schema_migrations WHERE version=3),(SELECT count(*) FROM results),standing FROM current_results",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
        assert_eq!(values, (1, 1, "valid".into()));
    }
}

#[test]
fn opens_schema_003_and_adds_inputs_once() {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    struct Ids;
    impl sandy_core::ports::IdSource for Ids {
        fn id(&self, prefix: &str) -> std::io::Result<String> {
            Ok(format!("{prefix}new"))
        }
    }
    if let Ok(path) = std::env::var("SANDY_INPUTS_MIGRATION_CRASH") {
        sandy_host::workspace::open_workspace_with_hook(
            std::path::Path::new(&path),
            FixedClock,
            Ids,
            |point| {
                if point == "before_inputs_migration_commit" {
                    std::process::abort()
                }
            },
        )
        .unwrap();
        panic!("migration hook was not reached");
    }
    let temp = tempfile::tempdir().unwrap();
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(temp.path().join("state"))
        .unwrap();
    let path = temp.path().join("state/workspace.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    db.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY,name TEXT NOT NULL,sha256 TEXT NOT NULL,applied_at INTEGER NOT NULL) STRICT;").unwrap();
    for (version, name, sql) in [
        (
            1,
            "001-work.sql",
            include_str!("../src/store/migrations/001-work.sql"),
        ),
        (
            2,
            "002-decisions.sql",
            include_str!("../src/store/migrations/002-decisions.sql"),
        ),
        (
            3,
            "003-attempts.sql",
            include_str!("../src/store/migrations/003-attempts.sql"),
        ),
    ] {
        db.execute_batch(sql).unwrap();
        let digest: String = Sha256::digest(sql.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        db.execute(
            "INSERT INTO schema_migrations VALUES(?1,?2,?3,0)",
            rusqlite::params![version, name, digest],
        )
        .unwrap();
    }
    db.execute_batch("INSERT INTO workspace VALUES('w','h',1,'1','active'); INSERT INTO channels VALUES('general','w','General'); INSERT INTO messages VALUES('m','w','general','owner','c','f','{\"parts\":[]}',NULL,0,1); INSERT INTO work(id,message_id,channel_id,state,revision) VALUES('job','m','general','finished','r');").unwrap();
    drop(db);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "opens_schema_003_and_adds_inputs_once"])
        .env("SANDY_INPUTS_MIGRATION_CRASH", temp.path())
        .status()
        .unwrap();
    assert!(!status.success());
    let db = rusqlite::Connection::open(&path).unwrap();
    let values: (i64, i64) = db
        .query_row(
            "SELECT (SELECT count(*) FROM schema_migrations),(SELECT count(*) FROM sqlite_schema WHERE name='inputs')",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(values, (3, 0));
    drop(db);
    for _ in 0..2 {
        drop(open_workspace(temp.path(), FixedClock).unwrap());
        let db = rusqlite::Connection::open(&path).unwrap();
        let values: (i64, i64, i64) = db
            .query_row(
                "SELECT (SELECT count(*) FROM schema_migrations WHERE version=4),(SELECT count(*) FROM inputs),(SELECT count(*) FROM work WHERE id='job')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(values, (1, 0, 1));
    }
}
