use sandy_core::ports::{Clock, UnixMillis};
use std::path::Path;
use std::process::Command;
struct TestClock;
impl Clock for TestClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(1)
    }
}
fn run(args: &[&str], paths: &[&Path]) -> serde_json::Value {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sandy-host"));
    cmd.arg("backup");
    for (i, path) in paths.iter().enumerate() {
        cmd.arg(args[i]).arg(path);
    }
    for arg in &args[paths.len()..] {
        cmd.arg(arg);
    }
    serde_json::from_slice(&cmd.output().unwrap().stdout).unwrap()
}
fn backup(root: &Path, target: &Path) -> serde_json::Value {
    run(&["--workspace", "--to"], &[root, target])
}
fn command(root: &Path, source: &Path, extra: &[&str]) -> serde_json::Value {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sandy-host"));
    cmd.arg("restore")
        .arg("--workspace")
        .arg(root)
        .arg("--from")
        .arg(source)
        .args(extra);
    serde_json::from_slice(&cmd.output().unwrap().stdout).unwrap()
}
fn make(root: &Path, text: &str) {
    drop(sandy_host::workspace::open_workspace(root, TestClock).unwrap());
    let db = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
    db.execute("INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) SELECT 'm',id,'general','a','m','f',?1,1 FROM workspace", [format!("[{{\"kind\":\"text\",\"text\":\"{text}\",\"marks\":[]}}]")]).unwrap();
}
fn add_object(root: &Path, bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    let digest: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let db = rusqlite::Connection::open(root.join("state/workspace.db")).unwrap();
    db.execute(
        "INSERT INTO inputs VALUES('a',?2,'1',?1,?2,1)",
        rusqlite::params![bytes.len() as i64, digest],
    )
    .unwrap();
    let path = root.join("files/objects").join(&digest);
    std::fs::write(&path, bytes).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o400)).unwrap();
    digest
}
// Fault, U18: a saved chat can be inspected without creating the target and restored on another computer.
#[test]
fn restores_chat_and_check_does_not_open_workspace() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let archive = tmp.path().join("backup");
    assert_eq!(backup(&src, &archive)["status"], "ok");
    let dst = tmp.path().join("destination");
    let check = command(&dst, &archive, &["--check"]);
    assert_eq!(check["status"], "ok", "{check}");
    assert_eq!(check["messages"], 1);
    assert!(!dst.exists());
    let output = Command::new(env!("CARGO_BIN_EXE_sandy-host"))
        .arg("restore")
        .arg("--workspace")
        .arg(&dst)
        .arg("--from")
        .arg(&archive)
        .arg("--check")
        .arg("--keep-as")
        .arg(&archive)
        .output()
        .unwrap();
    let check: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(check["status"], "ok");
    assert!(!dst.exists());
    let out = command(&dst, &archive, &[]);
    assert_eq!(out["status"], "ok", "{out}");
    let db = rusqlite::Connection::open(dst.join("state/workspace.db")).unwrap();
    assert!(
        db.query_row("SELECT parts FROM messages", [], |r| r.get::<_, String>(0))
            .unwrap()
            .contains("hello")
    );
    assert_ne!(
        db.query_row("SELECT authority_generation FROM workspace", [], |r| r
            .get::<_, String>(
            0
        ))
        .unwrap(),
        "1"
    );
}
// Fault: an existing chat requires a separate copy before it can be replaced.
#[test]
fn keeps_existing_chat() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    let dst = tmp.path().join("destination");
    make(&src, "new");
    make(&dst, "old");
    let archive = tmp.path().join("backup");
    let kept = tmp.path().join("kept");
    assert_eq!(backup(&src, &archive)["status"], "ok");
    assert_eq!(command(&dst, &archive, &[])["why"], "keep_as_needed");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sandy-host"));
    let output = cmd
        .arg("restore")
        .arg("--workspace")
        .arg(&dst)
        .arg("--from")
        .arg(&archive)
        .arg("--keep-as")
        .arg(&kept)
        .output()
        .unwrap();
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["status"], "ok", "{result}");
    assert_eq!(result["kept"], true);
    let other = tmp.path().join("other");
    assert_eq!(command(&other, &kept, &[])["status"], "ok");
    let db = rusqlite::Connection::open(other.join("state/workspace.db")).unwrap();
    assert!(
        db.query_row("SELECT parts FROM messages", [], |r| r.get::<_, String>(0))
            .unwrap()
            .contains("old")
    );
}

fn rewrite_archive(path: &Path, change: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) {
    use std::io::{Read, Write};
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut entries = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        entries.push((name, bytes));
    }
    drop(zip);
    change(&mut entries);
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, bytes) in entries {
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&bytes).unwrap();
    }
    writer.finish().unwrap();
}
fn alter_database(archive: &Path, sql: &str) {
    rewrite_archive(archive, |entries| {
        let db = &mut entries
            .iter_mut()
            .find(|e| e.0 == "workspace.db")
            .unwrap()
            .1;
        let temp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(temp.path(), &*db).unwrap();
        let connection = rusqlite::Connection::open(temp.path()).unwrap();
        connection.execute_batch(sql).unwrap();
        drop(connection);
        *db = std::fs::read(temp.path()).unwrap();
    });
}
// Misuse: a prepared archive cannot install SQL or extract an unexpected path.
#[test]
fn rejects_changed_schema_and_unexpected_entries() {
    for sql in [
        "CREATE TRIGGER evil AFTER INSERT ON messages BEGIN DELETE FROM messages; END;",
        "CREATE VIEW evil AS SELECT * FROM messages;",
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("source");
        make(&src, "hello");
        let archive = tmp.path().join("backup");
        backup(&src, &archive);
        alter_database(&archive, sql);
        let dst = tmp.path().join("destination");
        assert_eq!(command(&dst, &archive, &[])["why"], "damaged");
        assert!(!dst.exists());
    }
    for name in ["../x", "extra"] {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("source");
        make(&src, "hello");
        let archive = tmp.path().join("backup");
        backup(&src, &archive);
        rewrite_archive(&archive, |entries| entries.push((name.into(), vec![1])));
        let dst = tmp.path().join("destination");
        assert_eq!(command(&dst, &archive, &[])["why"], "not_a_backup");
        assert!(!dst.exists());
    }
}
// Fault: a damaged or newer input is refused before the workspace is touched.
#[test]
fn rejects_bad_and_newer_archives() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let dst = tmp.path().join("destination");
    make(&dst, "old");
    let before = std::fs::read(dst.join("state/workspace.db")).unwrap();
    let raw = std::fs::read(&archive).unwrap();
    std::fs::write(&archive, &raw[..raw.len() / 2]).unwrap();
    assert_eq!(command(&dst, &archive, &[])["why"], "damaged");
    let gone = tmp.path().join("gone");
    assert_eq!(command(&dst, &gone, &[])["why"], "cannot_read");
    assert_eq!(
        std::fs::read(dst.join("state/workspace.db")).unwrap(),
        before
    );
    std::fs::write(&archive, &raw).unwrap();
    alter_database(
        &archive,
        "INSERT INTO schema_migrations VALUES(99,'future','x',1)",
    );
    assert_eq!(command(&dst, &archive, &[])["why"], "newer");
    assert_eq!(
        std::fs::read(dst.join("state/workspace.db")).unwrap(),
        before
    );
    std::fs::write(&archive, &raw).unwrap();
    rewrite_archive(&archive, |entries| {
        let info = &mut entries.iter_mut().find(|e| e.0 == "sandy.json").unwrap().1;
        let mut json: serde_json::Value = serde_json::from_slice(info).unwrap();
        json["format"] = 2.into();
        *info = serde_json::to_vec(&json).unwrap();
        entries.push(("something/new".into(), b"added later".to_vec()));
    });
    assert_eq!(command(&dst, &archive, &[])["why"], "newer");
    std::fs::write(&archive, b"not a backup").unwrap();
    assert_eq!(command(&dst, &archive, &[])["why"], "not_a_backup");
}
// Fault: the same restore done twice wrote the restored chat over the only copy of the old one.
#[test]
fn nothing_is_kept_over_another_file() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let dst = tmp.path().join("destination");
    make(&dst, "old");
    let kept = tmp.path().join("kept");
    let keep = ["--keep-as", kept.to_str().unwrap()];
    assert_eq!(command(&dst, &archive, &keep)["kept"], true);
    let before = std::fs::read(&kept).unwrap();
    let again = command(&dst, &archive, &keep);
    assert_eq!(again["why"], "keep_exists", "{again}");
    assert_eq!(std::fs::read(&kept).unwrap(), before);
}
// Fault: with one damaged page Sandy still showed the chat, and a restore over it lost its files.
#[test]
fn damaged_chat_stays_with_its_files() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    add_object(&src, b"restored file");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let dst = tmp.path().join("destination");
    make(&dst, "old");
    let old = add_object(&dst, b"old file");
    std::fs::write(dst.join("state/workspace.db"), b"broken").unwrap();
    let entries = || {
        let mut names: Vec<_> = std::fs::read_dir(&dst)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let before = entries();

    // The files cannot be written, so nothing changes.
    let staging = dst.join("files/staging");
    let writable = |mode| {
        std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    writable(0o500);
    assert_eq!(command(&dst, &archive, &[])["why"], "cannot_write");
    writable(0o700);
    assert_eq!(entries(), before);
    assert_eq!(
        std::fs::read(dst.join("state/workspace.db")).unwrap(),
        b"broken"
    );

    let out = command(&dst, &archive, &[]);
    assert_eq!(out["status"], "ok", "{out}");
    drop(sandy_host::workspace::open_workspace(&dst, TestClock).unwrap());
    assert!(!dst.join("files/objects").join(&old).exists());
    let aside = dst.join(out["set_aside"].as_str().unwrap());
    assert_eq!(
        std::fs::read(aside.join("state/workspace.db")).unwrap(),
        b"broken"
    );
    assert_eq!(
        std::fs::read(aside.join("files").join(old)).unwrap(),
        b"old file"
    );
}
// Fault: a file of the chat that is here could not be kept, and nobody was told.
#[test]
fn says_what_could_not_be_kept() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    add_object(&src, b"restored file");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let dst = tmp.path().join("destination");
    make(&dst, "old");
    let objects = dst.join("files/objects");
    let lost = add_object(&dst, b"lost file");
    std::fs::remove_file(objects.join(lost)).unwrap();
    let odd = add_object(&dst, b"odd file");
    std::fs::set_permissions(objects.join(&odd), std::fs::Permissions::from_mode(0o600)).unwrap();
    // Misuse: a prepared backup named one file with two sizes, and nothing could be restored
    // over it any more.
    rusqlite::Connection::open(dst.join("state/workspace.db"))
        .unwrap()
        .execute("INSERT INTO inputs VALUES('a','again','1',99,?1,1)", [&odd])
        .unwrap();
    let kept = tmp.path().join("kept");
    let out = command(&dst, &archive, &["--keep-as", kept.to_str().unwrap()]);
    assert_eq!(out["kept_left_out"], 1, "{out}");
    assert_eq!(out["kept_gone"], 1, "{out}");
    // Sandy removes what its database does not name, but not this one.
    drop(sandy_host::workspace::open_workspace(&dst, TestClock).unwrap());
    let aside = dst.join(out["set_aside"].as_str().unwrap());
    let still: Vec<_> = std::fs::read_dir(aside.join("files"))
        .unwrap()
        .map(|entry| std::fs::read(entry.unwrap().path()).unwrap())
        .collect();
    assert_eq!(still, [b"odd file"]);

    // It goes wrong after the chat was saved.
    let staging = dst.join("files/staging");
    std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o500)).unwrap();
    add_object(&src, b"another file");
    let next = tmp.path().join("next");
    backup(&src, &next);
    let kept = tmp.path().join("kept too");
    let out = command(&dst, &next, &["--keep-as", kept.to_str().unwrap()]);
    std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(out["status"], "refused");
    assert_eq!(out["kept"], true, "{out}");
}

// Fault: a missing old object is reported as gone, not as set aside.
#[test]
fn reports_only_gone_objects_without_set_aside() {
    use sha2::{Digest, Sha256};
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let dst = tmp.path().join("destination");
    make(&dst, "old");
    let digest: String = Sha256::digest(b"gone")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    rusqlite::Connection::open(dst.join("state/workspace.db"))
        .unwrap()
        .execute(
            "INSERT INTO inputs VALUES('a','gone','1',4,?1,1)",
            [&digest],
        )
        .unwrap();
    let kept = tmp.path().join("kept");
    let out = command(&dst, &archive, &["--keep-as", kept.to_str().unwrap()]);
    assert_eq!(out["status"], "ok", "{out}");
    assert_eq!(out["kept_left_out"], 0, "{out}");
    assert_eq!(out["kept_gone"], 1, "{out}");
    assert!(out["set_aside"].is_null(), "{out}");
}

// Fault: a newer live chat is reported separately from a newer backup file.
#[test]
fn refuses_newer_live_chat_as_newer_chat() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let dst = tmp.path().join("destination");
    make(&dst, "old");
    rusqlite::Connection::open(dst.join("state/workspace.db"))
        .unwrap()
        .execute(
            "INSERT INTO schema_migrations VALUES(99,'future','x',1)",
            [],
        )
        .unwrap();
    assert_eq!(command(&dst, &archive, &[])["why"], "newer_chat");
}
// Misuse: names in a prepared backup led out of Sandy's folders, to write one file there and to
// delete a whole folder.
#[test]
fn names_that_lead_elsewhere_are_refused() {
    let file = |folder: &str, name: &str| {
        format!(
            "INSERT INTO work(id,message_id,state) VALUES('w','m','finished'); INSERT INTO files(id,work_id,channel_id,ordinal,folder,name,version,media_type,size,digest) VALUES('f','w','general',1,'{folder}','{name}',1,'text/plain',1,'{}')",
            "0".repeat(64)
        )
    };
    for sql in [
        "INSERT INTO work(id,message_id,state) VALUES('../../Documents','m','paused')".into(),
        file("../../../LaunchAgents", "evil.plist"),
        file("/Library", "evil.plist"),
        file("reports", ".."),
        file("reports", "../../evil.plist"),
        format!(
            "INSERT INTO inputs VALUES('a','i','1',1,'{}evil',1)",
            "../".repeat(20)
        ),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("source");
        make(&src, "hello");
        let archive = tmp.path().join("backup");
        backup(&src, &archive);
        alter_database(&archive, &sql);
        let check = command(&tmp.path().join("destination"), &archive, &["--check"]);
        assert_eq!(check["why"], "damaged", "{sql}");
    }
}
// Misuse: a prepared backup held messages that the app never shows.
#[test]
fn messages_outside_the_chat_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    alter_database(
        &archive,
        "INSERT INTO channels SELECT 'hidden',id,'Hidden' FROM workspace; UPDATE messages SET channel_id='hidden';",
    );
    let check = command(&tmp.path().join("destination"), &archive, &["--check"]);
    assert_eq!(check["why"], "damaged", "{check}");
}
// Fault: the answer to a request was lost, and the chat that holds it is restored
// before the app hears of it. Sent again it stays one request and one job.
#[test]
fn a_message_that_was_restored_is_not_taken_twice() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("workspace");
    let mut request = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"SubmitMessage","commandId":"first","channelId":"general","clientMessageId":"message","draft":{"draftId":"draft","revision":"1"},"parts":[{"kind":"text","text":"Plan the trip","marks":[]}]});
    let send = |request: &mut serde_json::Value| {
        let workspace = sandy_host::workspace::open_workspace(&root, TestClock).unwrap();
        let session = workspace.local_session().unwrap();
        request["authorityGeneration"] = session.authority_generation.clone().into();
        let reply = workspace.submit(&session, &serde_json::to_vec(request).unwrap());
        serde_json::to_value(reply).unwrap()
    };
    let first = send(&mut request);
    assert_eq!(first["status"], "ok", "{first}");
    let archive = tmp.path().join("backup");
    backup(&root, &archive);
    let kept = tmp.path().join("kept");
    let kept = ["--keep-as", kept.to_str().unwrap()];
    assert_eq!(command(&root, &archive, &kept)["status"], "ok");
    request["commandId"] = "second".into();
    let second = send(&mut request);
    assert_ne!(request["authorityGeneration"], "1");
    assert_eq!(second["receipt"]["message"], first["receipt"]["message"]);
    let counts: (i64, i64) = rusqlite::Connection::open(root.join("state/workspace.db"))
        .unwrap()
        .query_row(
            "SELECT (SELECT count(*) FROM messages),(SELECT count(*) FROM work)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(counts, (1, 1));
}

// Fault, U04: a request from before restore expires and cannot append a message.
#[test]
fn old_authority_is_expired() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let dst = tmp.path().join("destination");
    assert_eq!(command(&dst, &archive, &[])["status"], "ok");
    let workspace = sandy_host::workspace::open_workspace(&dst, TestClock).unwrap();
    let session = workspace.local_session().unwrap();
    let chat = serde_json::to_value(workspace.submit(
        &session,
        br#"{"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"}"#,
    ))
    .unwrap();
    assert_ne!(session.authority_generation, "1");
    assert_eq!(
        chat["chat"]["authorityGeneration"],
        session.authority_generation
    );
    let request = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"SubmitMessage","commandId":"old","authorityGeneration":"1","channelId":"general","clientMessageId":"old","draft":{"draftId":"draft","revision":"1"},"parts":[{"kind":"text","text":"late","marks":[]}]});
    let reply =
        serde_json::to_value(workspace.submit(&session, &serde_json::to_vec(&request).unwrap()))
            .unwrap();
    assert_eq!(reply["code"], "expired", "{reply}");
    let db = rusqlite::Connection::open(dst.join("state/workspace.db")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM messages", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}
// Fault: stopping at either side of the database swap leaves one complete chat.
#[test]
fn crash_at_swap_keeps_whole_chat() {
    if let Some(root) = std::env::var_os("SANDY_RESTORE_CRASH_ROOT") {
        let root = std::path::PathBuf::from(root);
        let point = std::env::var("SANDY_RESTORE_CRASH_POINT").unwrap();
        let _ = sandy_host::restore::restore_with_hook(
            &root.join("destination"),
            &root.join("backup"),
            Some(&root.join("kept")),
            |name| {
                if name == point {
                    std::process::abort();
                }
            },
        );
        return;
    }
    for point in ["after_files", "after_swap"] {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("source");
        let dst = tmp.path().join("destination");
        make(&src, "new");
        make(&dst, "old");
        let new_object = add_object(&src, b"new file");
        let old_object = add_object(&dst, b"old file");
        backup(&src, &tmp.path().join("backup"));
        killed_at(tmp.path(), point);
        let _workspace = sandy_host::workspace::open_workspace(&dst, TestClock).unwrap();
        let db = rusqlite::Connection::open(dst.join("state/workspace.db")).unwrap();
        let parts: String = db
            .query_row("SELECT parts FROM messages", [], |r| r.get(0))
            .unwrap();
        assert!(
            parts.contains(if point == "after_files" { "old" } else { "new" }),
            "{parts}"
        );
        let (digest, expected) = if point == "after_files" {
            (old_object, b"old file")
        } else {
            (new_object, b"new file")
        };
        assert_eq!(
            std::fs::read(dst.join("files/objects").join(digest)).unwrap(),
            expected
        );
    }
}

fn set_aside(workspace: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(workspace)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains("d-"))
        .collect()
}

fn killed_at(root: &Path, point: &str) {
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "crash_at_swap_keeps_whole_chat", "--nocapture"])
        .env("SANDY_RESTORE_CRASH_ROOT", root)
        .env("SANDY_RESTORE_CRASH_POINT", point)
        .status()
        .unwrap();
    assert!(!status.success());
}

// Fault: killed over a damaged chat, a restore left copies that nothing removed, or the damaged
// chat under a name that the next restore removes.
#[test]
fn killed_over_a_damaged_chat_leaves_one_chat_and_no_copies() {
    for point in ["after_files", "before_swap", "after_swap"] {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("source");
        let dst = tmp.path().join("destination");
        make(&src, "new");
        make(&dst, "old");
        let old = add_object(&dst, b"old file");
        let database = dst.join("state/workspace.db");
        let log = dst.join("state/workspace.db-wal");
        std::fs::write(&database, b"broken").unwrap();
        std::fs::write(&log, b"its log").unwrap();
        let archive = tmp.path().join("backup");
        backup(&src, &archive);
        killed_at(tmp.path(), point);
        assert_eq!(log.exists(), point == "after_files");
        if point != "after_swap" {
            assert_eq!(std::fs::read(&database).unwrap(), b"broken");
        } else {
            let db = rusqlite::Connection::open(&database).unwrap();
            let parts: String = db
                .query_row("SELECT parts FROM messages", [], |r| r.get(0))
                .unwrap();
            assert!(parts.contains("new"), "{parts}");
        }
        if point != "after_files" {
            // Whatever the next restore can read of it.
            let mut lasting = set_aside(&dst);
            lasting.retain(|path| path.to_string_lossy().contains("damaged-"));
            let [aside] = &lasting[..] else {
                panic!("{point}: not one folder")
            };
            assert_eq!(
                std::fs::read(aside.join("state/workspace.db-wal")).unwrap(),
                b"its log"
            );
        }

        let kept = tmp.path().join("kept");
        let out = command(&dst, &archive, &["--keep-as", kept.to_str().unwrap()]);
        assert_eq!(out["status"], "ok", "{out}");
        // Killed just before the change, the damaged chat is set aside once more.
        let set_aside = set_aside(&dst);
        let folders = if point == "before_swap" { 2 } else { 1 };
        assert_eq!(set_aside.len(), folders, "{point}");
        for aside in set_aside {
            assert_eq!(
                std::fs::read(aside.join("state/workspace.db")).unwrap(),
                b"broken"
            );
            assert_eq!(
                std::fs::read(aside.join("files").join(&old)).unwrap(),
                b"old file"
            );
        }
    }
}

#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

// Fault, U18: answers and file versions survive, unfinished work waits for Resume.
#[test]
fn restores_files_and_waits_for_resume() {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let db = rusqlite::Connection::open(src.join("state/workspace.db")).unwrap();
    db.execute_batch("INSERT INTO work(id,message_id,state) VALUES('w','m','finished'); INSERT INTO steps(work_id,seq,speaker,say,created) VALUES('w',1,'brain','the answer',1); INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) SELECT 'm2',id,'general','a','m2','f','[{\"kind\":\"text\",\"text\":\"later\",\"marks\":[]}]',2 FROM workspace; INSERT INTO work(id,message_id,state) VALUES('w2','m2','pending');").unwrap();
    let mut digests = Vec::new();
    for (version, bytes) in [
        (1, b"first file".as_slice()),
        (2, b"second file".as_slice()),
    ] {
        let digest: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        db.execute("INSERT INTO files(id,work_id,channel_id,ordinal,folder,name,version,media_type,pages,size,digest) VALUES(?1,'w','general',?2,'','answer.txt',?2,'text/plain',NULL,?3,?4)", rusqlite::params![format!("f{version}"),version,bytes.len() as i64,digest]).unwrap();
        let file = src.join("files/objects").join(&digest);
        std::fs::write(&file, bytes).unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o400)).unwrap();
        digests.push((digest, bytes.to_vec()));
    }
    drop(db);
    let archive = tmp.path().join("backup");
    assert_eq!(backup(&src, &archive)["status"], "ok");
    let dst = tmp.path().join("destination");
    drop(sandy_host::workspace::open_workspace(&dst, TestClock).unwrap());
    let corrupt = dst.join("files/objects").join(&digests[0].0);
    std::fs::write(&corrupt, b"wrong").unwrap();
    std::fs::set_permissions(corrupt, std::fs::Permissions::from_mode(0o400)).unwrap();
    let out = command(&dst, &archive, &[]);
    assert_eq!(out["status"], "ok", "{out}");
    assert_eq!(out["files"], 2);
    for (digest, bytes) in digests {
        assert_eq!(
            std::fs::read(dst.join("files/objects").join(digest)).unwrap(),
            bytes
        );
    }
    let workspace = sandy_host::workspace::open_workspace(&dst, TestClock).unwrap();
    let brain = prepared::Prepared::new([prepared::say("finished after resume")]);
    let tools = desk::Bench::default();
    sandy_host::agent::run_until_idle(&workspace, &brain, &tools);
    assert!(brain.shown.lock().unwrap().is_empty());
    assert!(tools.ran().is_empty());
    let session = workspace.local_session().unwrap();
    let request = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"});
    let reply =
        serde_json::to_value(workspace.submit(&session, &serde_json::to_vec(&request).unwrap()))
            .unwrap();
    assert_eq!(reply["chat"]["turns"][0]["reply"]["text"], "the answer");
    assert_eq!(
        reply["chat"]["turns"][0]["reply"]["files"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let work = &reply["chat"]["turns"][1]["work"];
    assert_eq!(work["state"], "paused");
    let resume = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"resume","authorityGeneration":session.authority_generation,"workId":work["workId"],"expectedRevision":work["revision"],"control":"resume"});
    let response =
        serde_json::to_value(workspace.submit(&session, &serde_json::to_vec(&resume).unwrap()))
            .unwrap();
    assert_eq!(response["status"], "ok", "{response}");
    sandy_host::agent::run_until_idle(&workspace, &brain, &tools);
    assert_eq!(brain.shown.lock().unwrap().len(), 1);
}
// Misuse: even a copy edited after backup cannot revive a job or a yes.
#[test]
fn restored_copy_is_made_quiet_again() {
    use sandy_core::work::state::WorkState;
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let db = rusqlite::Connection::open(src.join("state/workspace.db")).unwrap();
    for state in WorkState::ALL {
        let id = state.as_str();
        db.execute("INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) SELECT ?1,id,'general','a',?1,'f','[]',1 FROM workspace", [id]).unwrap();
        db.execute(
            "INSERT INTO work(id,message_id,state) VALUES(?1,?1,?1)",
            [id],
        )
        .unwrap();
    }
    drop(db);
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    alter_database(
        &archive,
        r#"UPDATE work SET state='running' WHERE id='pending'; INSERT INTO lasting VALUES('search',1,'[]',1); INSERT INTO questions VALUES('yes','pending',1,'address','https://example.com/page','{"kind":"address","why":"composed","site":"example.com","address":"https://example.com/page"}',1,'yes',1),('open','pending',2,'address','https://example.com/other','{"kind":"address","why":"composed","site":"example.com","address":"https://example.com/other"}',1,NULL,NULL); UPDATE workspace SET authority_generation='1';"#,
    );
    let dst = tmp.path().join("destination");
    let result = command(&dst, &archive, &[]);
    assert_eq!(result["status"], "ok", "{result}");
    let db = rusqlite::Connection::open(dst.join("state/workspace.db")).unwrap();
    for state in WorkState::ALL {
        let id = state.as_str();
        let got: String = db
            .query_row("SELECT state FROM work WHERE id=?1", [id], |r| r.get(0))
            .unwrap();
        assert_eq!(
            got,
            if id == "finished" || id == "stopped" {
                id
            } else {
                "paused"
            }
        );
    }
    for table in ["questions", "lasting"] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    assert_ne!(
        db.query_row("SELECT authority_generation FROM workspace", [], |r| r
            .get::<_, String>(
            0
        ))
        .unwrap(),
        "1"
    );
}

// Misuse: whoever prepared a backup cannot choose which addresses open without a question, by an
// old yes, by an old message or by what an old search found.
#[test]
fn nothing_restored_authorizes_an_address() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "See https://example.com/typed");
    let db = rusqlite::Connection::open(src.join("state/workspace.db")).unwrap();
    db.execute(
        "INSERT INTO work(id,message_id,state) VALUES('w','m','finished')",
        [],
    )
    .unwrap();
    drop(db);
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    alter_database(
        &archive,
        r#"INSERT INTO questions VALUES('yes','w',1,'address','https://example.com/page','{"kind":"address","why":"composed","site":"example.com","address":"https://example.com/page"}',1,'yes',1); INSERT INTO lasting VALUES('search',1,'[]',1); INSERT INTO steps(work_id,seq,speaker,say,keep,created) VALUES('w',1,'sandy','{"words":"page","asked":["exa"],"failed":false,"pages":[{"title":"Found","address":"https://example.com/found"}],"hosts":[]}','sent',1),('w',2,'brain','',NULL,1); INSERT INTO calls(work_id,step,ordinal,call_id,tool,arguments,kind,files,begun,ended,outcome,refused) VALUES('w',2,0,'c','read_file','{"path":"attached/letter.pdf"}','read','["letter.pdf"]',1,1,'https://example.com/read',0);"#,
    );
    let dst = tmp.path().join("destination");
    assert_eq!(command(&dst, &archive, &[])["status"], "ok");
    for (turn, page) in [(1, "page"), (2, "typed"), (3, "found"), (4, "read")] {
        let workspace = sandy_host::workspace::open_workspace(&dst, TestClock).unwrap();
        let session = workspace.local_session().unwrap();
        let request = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"SubmitMessage","commandId":page,"authorityGeneration":session.authority_generation,"channelId":"general","clientMessageId":page,"draft":{"draftId":"draft","revision":"1"},"parts":[{"kind":"text","text":"Open that page again","marks":[]}]});
        let reply = serde_json::to_value(
            workspace.submit(&session, &serde_json::to_vec(&request).unwrap()),
        )
        .unwrap();
        assert_eq!(reply["status"], "ok", "{reply}");
        let brain = prepared::Prepared::new([prepared::call(
            "open",
            "open_address",
            serde_json::json!({"address":format!("https://example.com/{page}")}),
        )]);
        let tools = desk::Bench::default();
        sandy_host::agent::run_until_idle(&workspace, &brain, &tools);
        let get = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"});
        let reply =
            serde_json::to_value(workspace.submit(&session, &serde_json::to_vec(&get).unwrap()))
                .unwrap();
        assert_eq!(
            reply["chat"]["turns"][turn]["work"]["state"], "needs_permission",
            "{reply}"
        );
        let questions = &reply["chat"]["turns"][turn]["work"]["questions"];
        assert_eq!(questions.as_array().unwrap().len(), 1);
        // Nor does it say that the address stands in a file of the person.
        assert_eq!(questions[0]["why"], "composed", "{questions}");
        assert!(tools.ran().is_empty());
    }
}

// Fault: a bad object, oversized object, or changed database byte leaves the live chat intact.
#[test]
fn rejects_bad_objects_and_crc() {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let data = b"object data";
    let digest: String = Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let db = rusqlite::Connection::open(src.join("state/workspace.db")).unwrap();
    db.execute(
        "INSERT INTO inputs VALUES('a','item','1',?1,?2,1)",
        rusqlite::params![data.len() as i64, digest],
    )
    .unwrap();
    drop(db);
    let object = src.join("files/objects").join(&digest);
    std::fs::write(&object, data).unwrap();
    std::fs::set_permissions(object, std::fs::Permissions::from_mode(0o400)).unwrap();
    let original = tmp.path().join("original");
    assert_eq!(backup(&src, &original)["files"], 1);
    let dst = tmp.path().join("destination");
    make(&dst, "old");
    let live = std::fs::read(dst.join("state/workspace.db")).unwrap();
    for mode in ["object", "oversize", "database", "duplicate"] {
        let archive = tmp.path().join(mode);
        std::fs::copy(&original, &archive).unwrap();
        match mode {
            "object" => rewrite_archive(&archive, |entries| {
                let object = entries
                    .iter_mut()
                    .find(|e| e.0.starts_with("files/objects/"))
                    .unwrap();
                object.1[0] ^= 1;
            }),
            "oversize" => rewrite_archive(&archive, |entries| {
                entries
                    .iter_mut()
                    .find(|e| e.0.starts_with("files/objects/"))
                    .unwrap()
                    .1
                    .push(1);
            }),
            "duplicate" => {
                rewrite_archive(&archive, |entries| {
                    entries.push(("sandy.jsox".into(), b"{}".to_vec()))
                });
                let mut bytes = std::fs::read(&archive).unwrap();
                for i in 0..=bytes.len() - 10 {
                    if &bytes[i..i + 10] == b"sandy.jsox" {
                        bytes[i..i + 10].copy_from_slice(b"sandy.json");
                    }
                }
                std::fs::write(&archive, bytes).unwrap();
            }
            _ => {
                let mut zip = zip::ZipArchive::new(std::fs::File::open(&archive).unwrap()).unwrap();
                let offset = zip.by_name("workspace.db").unwrap().data_start().unwrap();
                drop(zip);
                let mut bytes = std::fs::read(&archive).unwrap();
                bytes[offset as usize + 8] ^= 1;
                std::fs::write(&archive, bytes).unwrap();
            }
        }
        let result = command(&dst, &archive, &[]);
        assert_eq!(
            result["why"],
            if mode == "duplicate" {
                "not_a_backup"
            } else {
                "damaged"
            },
            "{mode}: {result}"
        );
        assert_eq!(std::fs::read(dst.join("state/workspace.db")).unwrap(), live);
    }
}
// Fault: an unwritable preservation path does not replace the current chat.
#[test]
fn failed_preservation_leaves_chat_alone() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    let dst = tmp.path().join("destination");
    make(&src, "new");
    make(&dst, "old");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let before = std::fs::read(dst.join("state/workspace.db")).unwrap();
    let folder = tmp.path().join("locked");
    std::fs::create_dir(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500)).unwrap();
    let keep = folder.join("backup");
    let output = Command::new(env!("CARGO_BIN_EXE_sandy-host"))
        .arg("restore")
        .arg("--workspace")
        .arg(&dst)
        .arg("--from")
        .arg(&archive)
        .arg("--keep-as")
        .arg(&keep)
        .output()
        .unwrap();
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["why"], "cannot_write");
    assert_eq!(
        std::fs::read(dst.join("state/workspace.db")).unwrap(),
        before
    );
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
}
// Fault, U18: restoring onto a computer preserves that computer's host identity.
#[test]
fn host_identity_belongs_to_target_computer() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let dst = tmp.path().join("destination");
    drop(sandy_host::workspace::open_workspace(&dst, TestClock).unwrap());
    let id = |path: &Path| {
        rusqlite::Connection::open(path.join("state/workspace.db"))
            .unwrap()
            .query_row("SELECT host_id FROM workspace", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap()
    };
    let own = id(&dst);
    let copied = id(&src);
    assert_ne!(own, copied);
    assert_eq!(command(&dst, &archive, &[])["status"], "ok");
    assert_eq!(id(&dst), own);
    let new = tmp.path().join("new");
    assert_eq!(command(&new, &archive, &[])["status"], "ok");
    assert_eq!(id(&new), copied);
}

// Fault: a holder that cannot be stopped is reported as busy without replacing its data.
#[test]
fn locked_workspace_is_busy() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let dst = tmp.path().join("destination");
    let _workspace = sandy_host::workspace::open_workspace(&dst, TestClock).unwrap();
    let before = std::fs::read(dst.join("state/workspace.db")).unwrap();
    assert_eq!(command(&dst, &archive, &[])["why"], "busy");
    assert_eq!(
        std::fs::read(dst.join("state/workspace.db")).unwrap(),
        before
    );
}

// Fault: a backup that omitted a damaged local file still restores its chat and available files.
#[test]
fn restores_backup_with_left_out_file() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    make(&src, "hello");
    let digest = add_object(&src, b"available");
    let db = rusqlite::Connection::open(src.join("state/workspace.db")).unwrap();
    db.execute(
        "INSERT INTO inputs VALUES('a','missing','1',3,?1,1)",
        ["f".repeat(64)],
    )
    .unwrap();
    db.execute(
        "INSERT INTO inputs VALUES('a','wrong-size','1',3,?1,1)",
        [&digest],
    )
    .unwrap();
    drop(db);
    let archive = tmp.path().join("backup");
    let saved = backup(&src, &archive);
    assert_eq!(saved["files"], 1);
    assert_eq!(saved["left_out"], 2);
    let dst = tmp.path().join("destination");
    let result = command(&dst, &archive, &[]);
    assert_eq!(result["status"], "ok", "{result}");
    assert_eq!(result["left_out"], 2);
    assert_eq!(
        std::fs::read(dst.join("files/objects").join(digest)).unwrap(),
        b"available"
    );
}

// Fault: the backup had to leave out a file that was gone. The app still has it, but
// the restored chat said that it was there.
#[test]
fn a_file_that_was_left_out_can_be_given_again() {
    let desk = desk::Desk::new();
    let bytes = b"Day 1: the museum";
    desk.ask("Plan the trip", &[("days.txt", bytes)]);
    let object = |root: &Path| {
        let [file] = &std::fs::read_dir(root.join("files/objects"))
            .unwrap()
            .map(|file| file.unwrap().path())
            .collect::<Vec<_>>()[..]
        else {
            panic!("not one file")
        };
        file.clone()
    };
    std::fs::remove_file(object(&desk.root())).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("backup");
    assert_eq!(backup(&desk.root(), &archive)["left_out"], 1);
    let root = tmp.path().join("destination");
    assert_eq!(command(&root, &archive, &[])["status"], "ok");
    let workspace = desk::Desk::at(&root);
    let session = workspace.local_session().unwrap();
    let mut put = desk::put("days.txt", bytes);
    put["itemId"] = "item1-0".into();
    put["authorityGeneration"] = session.authority_generation.clone().into();
    let give = || {
        let reply = workspace.submit(&session, &serde_json::to_vec(&put).unwrap());
        let reply = serde_json::to_value(reply).unwrap();
        assert_eq!(reply["input"]["state"], "available", "{reply}");
        std::fs::read(object(&root)).unwrap()
    };
    assert_eq!(give(), bytes);
    // Damaged since then.
    let damaged = object(&root);
    std::fs::remove_file(&damaged).unwrap();
    std::fs::write(damaged, b"Day 1").unwrap();
    assert_eq!(give(), bytes);
}

// Fault: an independently locked database is not mistaken for a broken one.
#[test]
fn locked_live_database_is_not_renamed() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    let dst = tmp.path().join("destination");
    make(&src, "new");
    make(&dst, "old");
    let archive = tmp.path().join("backup");
    backup(&src, &archive);
    let db = rusqlite::Connection::open(dst.join("state/workspace.db")).unwrap();
    db.execute_batch("PRAGMA journal_mode=DELETE; BEGIN EXCLUSIVE;")
        .unwrap();
    let result = command(&dst, &archive, &[]);
    assert_eq!(result["why"], "cannot_write", "{result}");
    assert!(dst.join("state/workspace.db").exists());
    assert!(
        !std::fs::read_dir(&dst)
            .unwrap()
            .map(Result::unwrap)
            .any(|e| e.file_name().to_string_lossy().starts_with("state-broken-"))
    );
}
