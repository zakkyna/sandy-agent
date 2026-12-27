use sandy_core::ports::{Clock, UnixMillis};
use std::process::Command;

struct TestClock;
impl Clock for TestClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(1)
    }
}

// Fault, U04: a local session follows the workspace authority after it changes.
#[test]
fn local_session_uses_current_authority() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = sandy_host::workspace::open_workspace(temp.path(), TestClock).unwrap();
    let db = rusqlite::Connection::open(temp.path().join("state/workspace.db")).unwrap();
    db.execute("UPDATE workspace SET authority_generation='new'", [])
        .unwrap();
    assert_eq!(
        workspace.local_session().unwrap().authority_generation,
        "new"
    );
}

// Fault, U18: a saved workspace opens as one zip file.
#[test]
fn saves_a_workspace() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    let workspace = sandy_host::workspace::open_workspace(&root, TestClock).unwrap();
    let target = temp.path().join("backup.zip");
    let output = run_backup(&root, &target);
    assert_eq!(output["status"], "ok");
    let mut zip = zip::ZipArchive::new(std::fs::File::open(target).unwrap()).unwrap();
    assert!(zip.by_name("sandy.json").is_ok());
    workspace.close();
}

// Fault: a missing workspace is refused without creating it.
#[test]
fn refuses_missing_workspace() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("missing");
    let output = run_backup(&root, &temp.path().join("backup"));
    assert_eq!(output["why"], "no_workspace");
    assert!(!root.exists());
}

// Misuse: old permissions and unfinished jobs cannot become active in a copy.
#[test]
fn quiet_removes_authority_and_preserves_no() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    let workspace = sandy_host::workspace::open_workspace(&root, TestClock).unwrap();
    let mut db = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
    db.execute_batch("INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) SELECT 'm',id,'general','a','m','f','[]',1 FROM workspace; INSERT INTO work(id,message_id,state) VALUES('w','m','running'); INSERT INTO lasting VALUES('search',1,'[]',1); INSERT INTO questions VALUES('yes','w',1,'address','yes','{}',1,'yes',1),('no','w',2,'address','no','{}',1,'no',1),('open','w',3,'address','open','{}',1,NULL,NULL);").unwrap();
    sandy_host::quiet(&mut db, "new-authority").unwrap();
    assert_eq!(
        db.query_row("SELECT state FROM work", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "paused"
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM lasting", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        db.query_row("SELECT answer FROM questions", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "no"
    );
    assert_eq!(
        db.query_row("SELECT authority_generation FROM workspace", [], |r| r
            .get::<_, String>(
            0
        ))
        .unwrap(),
        "new-authority"
    );
    workspace.close();
}

// Misuse: a new migration requires a fresh review of what can wake up.
#[test]
fn quiet_was_reviewed_against_latest_migration() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    let workspace = sandy_host::workspace::open_workspace(&root, TestClock).unwrap();
    let db = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
    let newest: i64 = db
        .query_row("SELECT max(version) FROM schema_migrations", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(newest, sandy_host::QUIET_CHECKED_MIGRATION);
    workspace.close();
}

// Fault: a directory at the destination is refused and remains in place.
#[test]
fn refuses_a_directory_as_destination() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    let workspace = sandy_host::workspace::open_workspace(&root, TestClock).unwrap();
    let target = temp.path().join("destination");
    std::fs::create_dir(&target).unwrap();
    let output = run_backup(&root, &target);
    assert_eq!(output["why"], "cannot_write");
    assert!(target.is_dir());
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 2);
    workspace.close();
}

// Fault: a missing and a damaged object are counted while the intact one is kept.
#[test]
fn leaves_out_broken_objects() {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    let workspace = sandy_host::workspace::open_workspace(&root, TestClock).unwrap();
    let db = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
    for (n, bytes) in [(1, b"good".as_slice()), (2, b"bad"), (3, b"lost")] {
        let digest = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        db.execute(
            "INSERT INTO inputs VALUES('a',?1,'1',?2,?3,1)",
            rusqlite::params![n.to_string(), bytes.len() as i64, digest],
        )
        .unwrap();
        if n != 3 {
            let path = root.join("files/objects").join(digest);
            std::fs::write(&path, if n == 2 { b"wrong" } else { bytes }).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o400)).unwrap();
        }
    }
    let target = temp.path().join("backup");
    let output = run_backup(&root, &target);
    let result = output;
    assert_eq!(result["status"], "ok");
    assert_eq!(result["files"], 1);
    assert_eq!(result["left_out"], 2);
    let mut zip = zip::ZipArchive::new(std::fs::File::open(target).unwrap()).unwrap();
    let digest = Sha256::digest(b"good")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut zip.by_name(&format!("files/objects/{digest}")).unwrap(),
        &mut bytes,
    )
    .unwrap();
    assert_eq!(bytes, b"good");
    workspace.close();
}

// Fault: a partial backup cannot replace the only complete copy.
#[test]
fn partial_backup_keeps_existing_file_and_leaves_no_temporary_file() {
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    drop(sandy_host::workspace::open_workspace(&root, TestClock).unwrap());
    let missing = Sha256::digest(b"missing")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    rusqlite::Connection::open(root.join("state/workspace.db"))
        .unwrap()
        .execute(
            "INSERT INTO inputs VALUES('a','missing','1',7,?1,1)",
            [&missing],
        )
        .unwrap();
    let target = temp.path().join("backup");
    std::fs::write(&target, b"complete backup").unwrap();
    let out = run_backup(&root, &target);
    assert_eq!(out["why"], "would_lose", "{out}");
    assert_eq!(std::fs::read(&target).unwrap(), b"complete backup");
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 2);
}

// Misuse: private files and deleted text never enter the saved archive.
#[test]
fn excludes_private_and_deleted_content() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    let workspace = sandy_host::workspace::open_workspace(&root, TestClock).unwrap();
    let secret = "unique-private-word-5286363";
    for name in [
        "brain/account.json",
        "brain/openrouter.json",
        "jobs/private",
        "files/staging/private",
    ] {
        std::fs::write(root.join(name), secret).unwrap();
    }
    let db = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
    db.execute("INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) SELECT 'deleted',id,'general','a','d','f',?1,1 FROM workspace", [format!("[\"{secret}\"]")]).unwrap();
    db.execute("DELETE FROM messages WHERE id='deleted'", [])
        .unwrap();
    let target = temp.path().join("backup");
    let output = run_backup(&root, &target);
    assert_eq!(output["status"], "ok");
    let raw = std::fs::read(&target).unwrap();
    assert!(!raw.windows(secret.len()).any(|w| w == secret.as_bytes()));
    let mut zip = zip::ZipArchive::new(std::fs::File::open(target).unwrap()).unwrap();
    for i in 0..zip.len() {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_index(i).unwrap(), &mut bytes).unwrap();
        assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()));
    }
    workspace.close();
}

// Fault, U18: messages committed together stay together while another connection writes.
#[test]
fn concurrent_writes_produce_a_consistent_snapshot() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    let workspace = sandy_host::workspace::open_workspace(&root, TestClock).unwrap();
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    let stop = Arc::new(AtomicBool::new(false));
    let done = stop.clone();
    let db_path = root.join("state/workspace.db");
    let objects = root.join("files/objects");
    let (ready, started) = std::sync::mpsc::channel();
    let writer = std::thread::spawn(move || {
        let mut db = rusqlite::Connection::open(db_path).unwrap();
        db.busy_timeout(std::time::Duration::from_secs(10)).unwrap();
        let mut n = 0;
        while !done.load(Ordering::Relaxed) {
            let id = format!("message-{n}");
            let mut versions = Vec::new();
            for version in 1..=2 {
                let bytes = format!("file {n} version {version}").into_bytes();
                let digest: String = Sha256::digest(&bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                let path = objects.join(&digest);
                std::fs::write(&path, &bytes).unwrap();
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o400)).unwrap();
                versions.push((version, bytes.len(), digest));
            }
            let tx = db.transaction().unwrap();
            tx.execute("INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) SELECT ?1,id,'general','a',?1,'f','[]',1 FROM workspace", [&id]).unwrap();
            tx.execute(
                "INSERT INTO work(id,message_id,state) VALUES(?1,?1,'finished')",
                [&id],
            )
            .unwrap();
            tx.execute("INSERT INTO steps(work_id,seq,speaker,say,created) VALUES(?1,1,'sandy','answer',1)", [&id]).unwrap();
            for (version, size, digest) in versions {
                tx.execute("INSERT INTO files(id,work_id,channel_id,ordinal,folder,name,version,media_type,pages,size,digest) VALUES(?1,?2,'general',?3,'',?4,?5,'text/plain',NULL,?6,?7)", rusqlite::params![format!("{id}-{version}"), id, version, format!("{id}.txt"), version, size as i64, digest]).unwrap();
            }
            tx.commit().unwrap();
            n += 1;
            if n == 1 {
                ready.send(()).unwrap();
            }
        }
    });
    started.recv().unwrap();
    let target = temp.path().join("backup");
    assert_eq!(run_backup(&root, &target)["status"], "ok");
    stop.store(true, Ordering::Relaxed);
    writer.join().unwrap();
    let db = extracted(&target, &temp.path().join("copy.db"));
    let live = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
    let count: i64 = db
        .query_row("SELECT count(*) FROM messages", [], |r| r.get(0))
        .unwrap();
    let live_count: i64 = live
        .query_row("SELECT count(*) FROM messages", [], |r| r.get(0))
        .unwrap();
    assert!(
        count > 0 && live_count > count,
        "copy={count}, live={live_count}"
    );
    let broken: i64 = db.query_row("SELECT count(*) FROM messages m WHERE NOT EXISTS(SELECT 1 FROM work w WHERE w.message_id=m.id AND w.state='finished') OR NOT EXISTS(SELECT 1 FROM steps s WHERE s.work_id=m.id AND s.say='answer') OR (SELECT count(*) FROM files f WHERE f.work_id=m.id)!=2", [], |r| r.get(0)).unwrap();
    assert_eq!(broken, 0);
    let mut zip = zip::ZipArchive::new(std::fs::File::open(target).unwrap()).unwrap();
    let mut stmt = db
        .prepare("SELECT work_id,version,digest FROM files")
        .unwrap();
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .unwrap();
    for row in rows {
        let (id, version, digest) = row.unwrap();
        let n = id.strip_prefix("message-").unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut zip.by_name(&format!("files/objects/{digest}")).unwrap(),
            &mut bytes,
        )
        .unwrap();
        assert_eq!(bytes, format!("file {n} version {version}").as_bytes());
    }

    workspace.close();
}

// Fault: a damaged database cannot replace an older backup.
#[test]
fn damaged_database_keeps_old_backup() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    std::fs::create_dir_all(root.join("state")).unwrap();
    std::fs::write(root.join("state/workspace.db"), b"not sqlite").unwrap();
    let target = temp.path().join("backup");
    std::fs::write(&target, b"older backup").unwrap();
    let output = run_backup(&root, &target);
    assert_eq!(output["why"], "damaged");
    assert_eq!(std::fs::read(target).unwrap(), b"older backup");
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 2);
}

// Fault: a locked database is unavailable rather than damaged.
#[test]
fn busy_database_is_not_damaged() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    drop(sandy_host::workspace::open_workspace(&root, TestClock).unwrap());
    let db = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
    db.execute_batch("PRAGMA journal_mode=DELETE; BEGIN EXCLUSIVE;")
        .unwrap();
    let output = run_backup(&root, &temp.path().join("backup"));
    assert_eq!(output["why"], "cannot_write");
}

// Fault: a save that was killed left a hidden copy of the chat beside the chosen file, and the
// first mend of that also removed what the person had called nearly the same.
#[test]
fn removes_what_a_killed_save_left() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    drop(sandy_host::workspace::open_workspace(&root, TestClock).unwrap());
    let folder = temp.path().join("folder");
    std::fs::create_dir(&folder).unwrap();
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(25 * 60 * 60);
    for (name, old) in [
        (".sandy-backup-left01", true),
        (".sandy-backup-goeson", false),
        ("sandy-backup-261225", true),
    ] {
        let file = std::fs::File::create(folder.join(name)).unwrap();
        if old {
            file.set_modified(long_ago).unwrap();
        }
    }
    let photos = folder.join("sandy-backup-201612");
    std::fs::create_dir(&photos).unwrap();
    std::fs::File::open(&photos)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    assert_eq!(run_backup(&root, &folder.join("chat"))["status"], "ok");
    let mut left: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            ".sandy-backup-goeson",
            "chat",
            "sandy-backup-201612",
            "sandy-backup-261225"
        ]
    );
}

// Fault: a newer schema must not be saved by an older Sandy.
#[test]
fn refuses_newer_schema() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    drop(sandy_host::workspace::open_workspace(&root, TestClock).unwrap());
    let db = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
    db.execute(
        "INSERT INTO schema_migrations VALUES(99,'future','x',1)",
        [],
    )
    .unwrap();
    let target = temp.path().join("backup");
    std::fs::write(&target, b"older").unwrap();
    let output = run_backup(&root, &target);
    assert_eq!(output["why"], "newer_chat");
    assert_eq!(std::fs::read(target).unwrap(), b"older");
}

fn run_backup(root: &std::path::Path, target: &std::path::Path) -> serde_json::Value {
    let output = Command::new(env!("CARGO_BIN_EXE_sandy-host"))
        .arg("backup")
        .arg("--workspace")
        .arg(root)
        .arg("--to")
        .arg(target)
        .output()
        .unwrap();
    serde_json::from_slice(&output.stdout).unwrap()
}
fn extracted(target: &std::path::Path, path: &std::path::Path) -> rusqlite::Connection {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(target).unwrap()).unwrap();
    std::io::copy(
        &mut zip.by_name("workspace.db").unwrap(),
        &mut std::fs::File::create(path).unwrap(),
    )
    .unwrap();
    rusqlite::Connection::open(path).unwrap()
}

// Fault: an empty database is not a workspace.
#[test]
fn empty_database_is_damaged() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    std::fs::create_dir_all(root.join("state")).unwrap();
    std::fs::write(root.join("state/workspace.db"), []).unwrap();
    assert_eq!(
        run_backup(&root, &temp.path().join("out"))["why"],
        "damaged"
    );
}

// Owner: the saved backup is private to its owner.
#[test]
fn backup_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    drop(sandy_host::workspace::open_workspace(&root, TestClock).unwrap());
    let target = temp.path().join("out");
    assert_eq!(run_backup(&root, &target)["status"], "ok");
    assert_eq!(
        std::fs::metadata(target).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

// Fault: an older workspace is upgraded only inside the backup.
#[test]
fn upgrades_old_fixture_only_in_backup() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    std::fs::create_dir_all(root.join("state")).unwrap();
    let source = root.join("state/workspace.db");
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workspace-710fff4");
    let db = rusqlite::Connection::open(&source).unwrap();
    db.execute_batch(&std::fs::read_to_string(fixture.join("workspace.sql")).unwrap())
        .unwrap();
    let messages: String = db
        .query_row(
            "SELECT json_group_array(json_object('id',id,'parts',parts)) FROM messages",
            [],
            |r| r.get(0),
        )
        .unwrap();
    drop(db);
    let before = std::fs::read(&source).unwrap();
    std::fs::create_dir_all(root.join("files/objects")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    for entry in std::fs::read_dir(fixture.join("objects")).unwrap() {
        let entry = entry.unwrap();
        let dest = root.join("files/objects").join(entry.file_name());
        std::fs::copy(entry.path(), &dest).unwrap();
        std::fs::set_permissions(dest, std::fs::Permissions::from_mode(0o400)).unwrap();
    }
    let target = temp.path().join("out");
    assert_eq!(run_backup(&root, &target)["status"], "ok");
    let db = extracted(&target, &temp.path().join("copy.db"));
    assert_eq!(
        db.query_row("SELECT max(version) FROM schema_migrations", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        sandy_host::QUIET_CHECKED_MIGRATION
    );
    assert_eq!(
        db.query_row(
            "SELECT json_group_array(json_object('id',id,'parts',parts)) FROM messages",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        messages
    );
    assert_eq!(std::fs::read(source).unwrap(), before);
}

// Misuse: every job and permission is made safe by the backup command.
#[test]
fn command_quiets_all_states_and_keeps_live_tables() {
    use sandy_core::work::state::WorkState;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    drop(sandy_host::workspace::open_workspace(&root, TestClock).unwrap());
    let db = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
    for state in WorkState::ALL {
        let id = state.as_str();
        db.execute("INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) SELECT ?1,id,'general','a',?1,'f','[]',1 FROM workspace", [id]).unwrap();
        db.execute("INSERT INTO work(id,message_id,state,trouble,go_on_at) VALUES(?1,?1,?1,CASE WHEN ?1='needs_review' THEN 'busy' END,CASE WHEN ?1='needs_review' THEN 5 END)", [id]).unwrap();
        db.execute(
            "INSERT INTO steps(work_id,seq,speaker,say,created) VALUES(?1,1,'brain','answer',1)",
            [id],
        )
        .unwrap();
        db.execute("INSERT INTO calls(work_id,step,ordinal,call_id,tool,arguments,begun,web) VALUES(?1,1,0,'c','search','{}',1,'{}')", [id]).unwrap();
        db.execute("INSERT INTO pictures(work_id,step,call,ordinal,media_type,bytes) VALUES(?1,1,0,0,'image/png',X'01')", [id]).unwrap();
    }
    db.execute_batch("INSERT INTO lasting VALUES('search',1,'[]',1); INSERT INTO questions VALUES('yes','running',1,'address','yes','{}',1,'yes',1),('no','running',2,'address','no','{}',1,'no',1),('open','running',3,'address','open','{}',1,NULL,NULL)").unwrap();
    let dump = |db: &rusqlite::Connection| -> Vec<(String, Vec<Vec<rusqlite::types::Value>>)> {
        let mut names = db.prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name").unwrap();
        let names: Vec<String> = names
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        names
            .into_iter()
            .map(|name| {
                let mut stmt = db
                    .prepare(&format!(
                        "SELECT * FROM \"{}\" ORDER BY rowid",
                        name.replace('"', "\"\"")
                    ))
                    .unwrap();
                let cols = stmt.column_count();
                let rows = stmt
                    .query_map([], |r| (0..cols).map(|i| r.get(i)).collect())
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                (name, rows)
            })
            .collect()
    };
    let before = dump(&db);
    let old: String = db
        .query_row("SELECT authority_generation FROM workspace", [], |r| {
            r.get(0)
        })
        .unwrap();
    let mut authorities = Vec::new();
    for n in 0..2 {
        db.execute("UPDATE lasting SET allowed=?1", [1 - n])
            .unwrap();
        let before = dump(&db);
        let target = temp.path().join(format!("backup{n}"));
        assert_eq!(run_backup(&root, &target)["status"], "ok");
        let copy = extracted(&target, &temp.path().join(format!("copy{n}.db")));
        authorities.push(
            copy.query_row("SELECT authority_generation FROM workspace", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
        );
        assert_eq!(
            copy.query_row("SELECT count(*) FROM lasting", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            copy.query_row("SELECT group_concat(answer) FROM questions", [], |r| r
                .get::<_, String>(
                0
            ))
            .unwrap(),
            "no"
        );
        for state in WorkState::ALL {
            let id = state.as_str();
            let done = id == "finished" || id == "stopped";
            let row: (String, i64, Option<String>, Option<i64>) = copy
                .query_row(
                    "SELECT state,revision,trouble,go_on_at FROM work WHERE id=?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(
                row,
                (
                    if done { id } else { "paused" }.into(),
                    if done { 1 } else { 2 },
                    None,
                    None
                )
            );
            let counts: (i64,i64,i64,i64) = copy.query_row("SELECT (SELECT count(*) FROM steps WHERE work_id=?1 AND keep IS 'sent'),(SELECT count(*) FROM steps WHERE work_id=?1 AND keep IS NOT 'sent'),(SELECT count(*) FROM calls WHERE work_id=?1),(SELECT count(*) FROM pictures WHERE work_id=?1)", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
            assert_eq!(counts, if done { (0, 1, 1, 1) } else { (1, 0, 0, 0) });
            let text: String = copy
                .query_row("SELECT say FROM steps WHERE work_id=?1", [id], |r| r.get(0))
                .unwrap();
            assert_eq!(text, if done { "answer" } else { "{}" });
        }
        assert_eq!(dump(&db), before);
    }
    db.execute("UPDATE lasting SET allowed=1", []).unwrap();
    assert_ne!(authorities[0], old);
    assert_ne!(authorities[1], old);
    assert_ne!(authorities[0], authorities[1]);
    assert_eq!(dump(&db), before);
}

// Fault: an unwritable destination leaves an existing backup untouched.
#[test]
fn unwritable_folder_leaves_no_temporary_files() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("workspace");
    drop(sandy_host::workspace::open_workspace(&root, TestClock).unwrap());
    let folder = temp.path().join("locked");
    std::fs::create_dir(&folder).unwrap();
    let old = folder.join("old");
    std::fs::write(&old, b"older").unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500)).unwrap();
    assert_eq!(
        run_backup(&root, &folder.join("new"))["why"],
        "cannot_write"
    );
    assert_eq!(std::fs::read(&old).unwrap(), b"older");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
}
