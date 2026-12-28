#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use sandy_core::ports::{Clock, Session, UnixMillis};
use sandy_host::workspace::open_workspace;
use serde_json::{Value, json};

struct FixedClock;
impl Clock for FixedClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(1234)
    }
}

// Fault: the program is killed around the write of a message.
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

// Fault: the workspace was written by another build.
#[test]
fn refuses_a_newer_or_altered_schema_without_touching_it() {
    for alteration in [
        "UPDATE schema_migrations SET sha256='altered' WHERE version=1",
        "INSERT INTO schema_migrations VALUES(1000,'future','digest',0)",
        // A workspace of the development builds before the first schema.
        "UPDATE schema_migrations SET name='001-work.sql' WHERE version=1",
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

// Fault: the disk is full.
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

// Use: everything the composer can put into a message.
#[test]
fn keeps_every_part_and_mark_the_app_can_send() {
    // Give the fixture's result-1 a real earlier answer and file in this chat.
    let desk = desk::Desk::new();
    desk.ask("Keep last week's menu.", &[]);
    let brain = prepared::Prepared::new([
        prepared::call("a", "write_file", json!({"name":"menu.txt","text":"Bread"})),
        prepared::say("Done."),
    ]);
    let workspace = desk.workspace();
    sandy_host::agent::run_until_idle(workspace, &brain, &desk::Bench::default());
    assert_eq!(
        desk.db()
            .execute("UPDATE files SET id='result-1'", [])
            .unwrap(),
        1
    );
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

// Fault: many windows start the program at once.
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

// Fault: the reply to a sent message is lost.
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

// Fault: a resent command carries something else.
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

// Misuse: a request claims more than it may.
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

// Use: what was written stands as it was after a restart.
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
    let state: String = db
        .query_row("SELECT state FROM work WHERE message_id=?1", [id], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(state, "pending_inputs");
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

// Misuse: another actor asks for a receipt.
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

// Misuse: a request from before a restore, or about a hidden message.
#[test]
fn refuses_stale_authority_and_hidden_targets_without_committing() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = fixture["frozenRequest"].clone();
    let before = workspace.query(
        &Session::owner(),
        sandy_core::protocol::Query::GetChat {
            channel_id: "general".into(),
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
            sandy_core::protocol::Query::GetChat {
                channel_id: "general".into(),
            }
        ),
        before
    );
}

// Owner: the store is private to the person.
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
    assert_eq!(row.1, "001-chat.sql");
    assert_eq!(row.2.len(), 64);
    drop(db);
    drop(workspace);
    assert!(open_workspace(temp.path(), FixedClock).is_ok());
}

// Use: a person updates Sandy and opens the workspace of the version before.
#[test]
fn a_workspace_of_the_version_before_opens_with_its_files() {
    let temp = tempfile::tempdir().unwrap();
    drop(open_workspace(temp.path(), FixedClock).unwrap());
    let path = temp.path().join("state/workspace.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    let first = include_str!("../src/store/migrations/001-chat.sql");
    let files = &first[first.find("CREATE TABLE files").unwrap()..];
    db.execute_batch(&format!(
        "DROP TABLE files; {files} DELETE FROM schema_migrations WHERE version>1;
         DROP TABLE memory;
         DROP TABLE remembered;
         DROP TABLE skills;
         DROP TABLE plugins;
         DROP TABLE tool_setups;
         DROP TABLE guest_sends;
         DROP TABLE reviews; DROP TABLE review_setting;
         DROP TABLE simulated_sends; DROP TABLE send_checkpoint; DROP TABLE simulation_warnings;
         DROP TABLE deleted_ways; DROP TABLE ways; DROP TABLE forgotten;
         DROP TABLE schedules; ALTER TABLE messages DROP COLUMN clock;
         ALTER TABLE pictures DROP COLUMN name; ALTER TABLE calls DROP COLUMN unread;
         ALTER TABLE calls DROP COLUMN web; DROP TABLE questions; DROP TABLE lasting;
         ALTER TABLE work DROP COLUMN taken; ALTER TABLE messages DROP COLUMN pace;
         ALTER TABLE messages DROP COLUMN research;
         ALTER TABLE steps DROP COLUMN thought;
         ALTER TABLE work DROP COLUMN billing_unknown;
         ALTER TABLE work DROP COLUMN stopped_writing;
         ALTER TABLE work DROP COLUMN waits_for;
         ALTER TABLE workspace DROP COLUMN restored;
         INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) SELECT 'm',id,'general','owner','c','f','[]',1 FROM workspace;
         INSERT INTO work(id,message_id,state) VALUES('w','m','finished');
         INSERT INTO files VALUES('file','w','general',0,'March - a.txt',1,'text/plain',NULL,1,'{}');",
        "0".repeat(64)
    ))
    .unwrap();
    drop(db);
    drop(open_workspace(temp.path(), FixedClock).unwrap());
    drop(open_workspace(temp.path(), FixedClock).unwrap());
    let db = rusqlite::Connection::open(&path).unwrap();
    let kept: (String, String, i64) = db
        .query_row("SELECT folder,name,version FROM files", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap();
    assert_eq!(kept, (String::new(), "March - a.txt".into(), 1));
}

// Use: a person updates Sandy and opens the workspace of the version that could
// not yet say what changed in a file.
#[test]
fn a_workspace_without_the_names_of_changes_opens_with_its_files() {
    let temp = tempfile::tempdir().unwrap();
    drop(open_workspace(temp.path(), FixedClock).unwrap());
    let path = temp.path().join("state/workspace.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(&format!(
        "ALTER TABLE files DROP COLUMN changed; ALTER TABLE pictures DROP COLUMN name;
         DELETE FROM schema_migrations WHERE version=3;
         INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) SELECT 'm',id,'general','owner','c','f','[]',1 FROM workspace;
         INSERT INTO work(id,message_id,state) VALUES('w','m','finished');
         INSERT INTO files VALUES('file','w','general',0,'March','a.txt',1,'text/plain',NULL,1,'{}');",
        "0".repeat(64)
    ))
    .unwrap();
    drop(db);
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let chat = workspace.submit(
        &Session::owner(),
        br#"{"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"}"#,
    );
    let chat = serde_json::to_value(chat).unwrap();
    assert_eq!(
        chat["chat"]["turns"][0]["reply"]["files"][0],
        serde_json::json!({"fileId":"file","name":"a.txt","folder":"March","version":1,"mediaType":"text/plain","size":1}),
        "{chat}"
    );
}

// Fault: no randomness when a command is replayed.
#[test]
fn replay_does_not_depend_on_new_random_ids() {
    use sandy_core::ports::IdSource;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct LimitedIds(AtomicUsize);
    impl IdSource for LimitedIds {
        fn id(&self, prefix: &str) -> std::io::Result<String> {
            let n = self.0.fetch_add(1, Ordering::SeqCst);
            // Two for the new workspace, three for the message and its job.
            if n >= 5 {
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

// Owner: the app and the program read the same reply.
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

// Misuse: oversized or malformed parts.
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

// Fault: no randomness after a restart.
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

// Use: a chosen thing in a message stays what it was.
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

// Fault: a newer program opens the chats that the version at 710fff4 wrote,
// kept as it left them: a made-up chat with one file added and one made.
#[test]
fn chats_written_before_the_installable_app_open_with_their_file() {
    use std::os::unix::fs::PermissionsExt;
    let kept =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workspace-710fff4");
    let temp = tempfile::tempdir().unwrap();
    let folder = |name: &str| {
        let path = temp.path().join(name);
        std::fs::create_dir(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    let private = |path: &std::path::Path| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap()
    };
    let database = folder("state").join("workspace.db");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch(&std::fs::read_to_string(kept.join("workspace.sql")).unwrap())
        .unwrap();
    private(&database);
    folder("files");
    let objects = folder("files/objects");
    for object in std::fs::read_dir(kept.join("objects")).unwrap() {
        let object = object.unwrap();
        let copy = objects.join(object.file_name());
        std::fs::copy(object.path(), &copy).unwrap();
        std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o400)).unwrap();
    }
    let workspace = open_workspace(temp.path(), FixedClock).unwrap();
    let ask = |request: Value| {
        let request = serde_json::to_vec(&request).unwrap();
        serde_json::to_value(workspace.submit(&Session::owner(), &request)).unwrap()
    };
    let protocol = json!({"major":1,"minor":0});
    let chat = ask(json!({"protocol":protocol,"operation":"GetChat","channelId":"general"}));
    let turn = &chat["chat"]["turns"][0];
    assert_eq!(turn["parts"][0]["text"], "Ubah harga beras jadi 78000");
    assert_eq!(
        turn["reply"]["text"],
        "Harga beras sudah saya ubah menjadi Rp78000."
    );
    let file = &turn["reply"]["files"][0];
    assert_eq!(file["name"], "harga-baru.csv");
    let read = ask(
        json!({"protocol":protocol,"operation":"ReadFile","fileId":file["fileId"],
        "offset":0,"length":1024}),
    );
    // "barang,harga (Rp)\nberas 5 kg,78000\n"
    assert_eq!(
        read["data"], "YmFyYW5nLGhhcmdhIChScCkKYmVyYXMgNSBrZyw3ODAwMAo=",
        "{read}"
    );
}
