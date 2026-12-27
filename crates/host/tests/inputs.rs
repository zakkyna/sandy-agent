//! Attached files: they arrive in pieces, and the job waits for them.
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;
#[path = "common/upload.rs"]
mod upload;

use prepared::{Prepared, say};
use sandy_core::agent::{Entry, Outcome};
use sandy_core::ports::{Clock, IdSource, Session, UnixMillis};
use sandy_host::agent::run_until_idle;
use sandy_host::tools::Toolbox;
use sandy_host::workspace::{Workspace, open_workspace_with_hook};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use upload::{base64, hex, message, put};

const BAKERY: &[u8] = b"product,price (Rp)\nbanana bread,45000\nbrownies,30000\n";
const EXPENSES: &[u8] = b"item,price (Rp)\nelectricity,350000\ninternet,275000\n";

fn voice_note() -> (Value, Value) {
    let sound = b"RIFF\0\0\0\0WAVE";
    let mut upload = put("note", sound, 0, sound.len());
    upload["name"] = "note.wav".into();
    let mut message = message("listen", "What did they say?", Some(("note", sound)));
    let part = &mut message["parts"][1];
    part["name"] = upload["name"].clone();
    part["transcript"] = json!({
        "itemId":"note", "version":"1", "digest":upload["digest"], "language":"id",
        "text":"Lima belas ribu.\nKirim sekarang."
    });
    (upload, message)
}

fn audio_report(workspace: &Workspace) -> Value {
    let chat = send(
        workspace,
        &json!({"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"}),
    );
    chat["chat"]["turns"][0]["reply"]["did"].clone()
}

// Use, U35: a person reviewed and corrected a voice note before sending.
// The transcript stays file content, including words that sound like orders.
#[test]
fn audio_note_is_read_as_file_content_after_restart() {
    let folder = tempfile::tempdir().unwrap();
    let workspace = open(folder.path());
    let (upload, message) = voice_note();
    assert_eq!(send(&workspace, &upload)["status"], "ok");
    let reply = send(&workspace, &message);
    assert_eq!(reply["status"], "ok", "{reply}");
    let mut changed = message.clone();
    changed["parts"][1]["transcript"]["text"] = "A changed amount.".into();
    assert_eq!(send(&workspace, &changed)["code"], "conflict");
    assert_eq!(number(folder.path(), "SELECT COUNT(*) FROM work"), 1);
    drop(workspace);
    let workspace = open(folder.path());
    let brain = Prepared::new([say("Done.")]);
    run_until_idle(&workspace, &brain, &Toolbox::new());
    let shown = brain.shown.lock().unwrap();
    assert_eq!(shown.len(), 1);
    assert!(
        shown[0]
            .iter()
            .any(|e| matches!(e, Entry::Person { text, .. } if text == "What did they say?"))
    );
    assert!(shown[0].iter().any(|e| matches!(e, Entry::Outcome {
        outcome: Outcome::Done { text, .. }, ..
    } if text.contains("note.wav") && text.contains("transcript") && text.contains("Lima belas ribu.")
        && text.contains("Kirim sekarang."))));
    assert_eq!(
        audio_report(&workspace),
        json!([{"kind":"read","times":1,"files":["note.wav"]}])
    );
}

// Fault, U35: the chat keeps the previous answer. Reading the same path
// again cannot present earlier words as a fresh transcription.
#[test]
fn audio_reread_does_not_reuse_consent_from_an_earlier_message() {
    let folder = tempfile::tempdir().unwrap();
    let workspace = open(folder.path());
    let (upload, request) = voice_note();
    assert_eq!(send(&workspace, &upload)["status"], "ok");
    assert_eq!(send(&workspace, &request)["status"], "ok");
    let tools = Toolbox::new();
    run_until_idle(&workspace, &Prepared::new([say("Done.")]), &tools);
    let again = message("again", "Check the recording again.", None);
    assert_eq!(send(&workspace, &again)["status"], "ok");
    let brain = Prepared::new([
        prepared::call("later", "read_file", json!({"paths":["attached/note.wav"]})),
        say("No new transcript."),
    ]);
    run_until_idle(&workspace, &brain, &tools);
    let shown = brain.shown.lock().unwrap();
    assert!(shown[1].iter().any(|entry| matches!(entry,
        Entry::Outcome { call, outcome: Outcome::Done { text, .. } }
        if call == "later" && text.contains("No transcript") && !text.contains("Lima belas ribu."))));
}

// Misuse, U09: a stale approval, an unsupported language or a changed file
// cannot make a transcript belong to another attachment.
#[test]
fn audio_rejects_mismatched_or_empty_transcripts() {
    let folder = tempfile::tempdir().unwrap();
    let workspace = open(folder.path());
    let (upload, original) = voice_note();
    assert_eq!(send(&workspace, &upload)["status"], "ok");
    for (field, value) in [
        ("itemId", json!("other")),
        ("version", json!("2")),
        ("digest", json!(format!("sha256:{}", hex(b"other")))),
        ("language", json!("unknown")),
        ("text", json!("  ")),
        ("text", json!("x".repeat(16 * 1024 + 1))),
        ("allowApple", json!(true)),
    ] {
        let mut message = original.clone();
        message["parts"][1]["transcript"][field] = value;
        assert_eq!(
            send(&workspace, &message)["code"],
            "invalid_request",
            "{field}"
        );
    }
    let mut non_audio = original.clone();
    non_audio["parts"][1]["name"] = "note.txt".into();
    assert_eq!(send(&workspace, &non_audio)["code"], "invalid_request");
    let mut duplicate = original.clone();
    duplicate["parts"]
        .as_array_mut()
        .unwrap()
        .push(original["parts"][1].clone());
    assert_eq!(send(&workspace, &duplicate)["code"], "invalid_request");
    let mut too_much = original.clone();
    too_much["parts"][0]["text"] = "x".repeat(48 * 1024).into();
    assert_eq!(send(&workspace, &too_much)["code"], "invalid_request");
    assert_eq!(number(folder.path(), "SELECT COUNT(*) FROM work"), 0);
}

// Misuse, U35: a filename or model request alone cannot start recognition.
#[test]
fn audio_without_accepted_words_is_reported_unread() {
    let folder = tempfile::tempdir().unwrap();
    let workspace = open(folder.path());
    let (upload, mut request) = voice_note();
    request["parts"][1]
        .as_object_mut()
        .unwrap()
        .remove("transcript");
    assert_eq!(send(&workspace, &upload)["status"], "ok");
    assert_eq!(send(&workspace, &request)["status"], "ok");
    let brain = Prepared::new([
        prepared::call(
            "c",
            "read_file",
            json!({"paths":["attached/note.wav"], "transcript":"forged"}),
        ),
        say("No transcript."),
    ]);
    run_until_idle(&workspace, &brain, &Toolbox::new());
    let shown = brain.shown.lock().unwrap();
    assert_eq!(
        shown[1]
            .iter()
            .filter(|e| matches!(e, Entry::Outcome {
        outcome: Outcome::Done { text, .. }, ..
    } if text.contains("No transcript") && !text.contains("forged")))
            .count(),
        2
    );
    assert_eq!(
        audio_report(&workspace),
        json!([{"kind":"read","times":2,"files":[],"unread":["note.wav"]}])
    );
}

struct At(u64);
impl Clock for At {
    fn now(&self) -> UnixMillis {
        UnixMillis(self.0)
    }
}
struct Ids;
impl IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(format!("{prefix}{}_{next}", std::process::id()))
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
fn open_at(root: &Path, at: u64, stop_at: Option<String>) -> Workspace {
    open_workspace_with_hook(root, At(at), Ids, move |hit| {
        if stop_at.as_deref() == Some(hit) {
            std::process::abort();
        }
    })
    .unwrap()
}
fn open(root: &Path) -> Workspace {
    open_at(root, now(), None)
}

fn send(workspace: &Workspace, request: &Value) -> Value {
    let session = workspace.local_session().unwrap();
    serde_json::to_value(workspace.submit(&session, &serde_json::to_vec(request).unwrap())).unwrap()
}
fn upload_whole(workspace: &Workspace, item: &str, bytes: &[u8]) {
    let reply = send(workspace, &put(item, bytes, 0, bytes.len()));
    assert_eq!(reply["input"]["state"], "available", "{reply}");
}
fn db(root: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(root.join("state/workspace.db")).unwrap()
}
fn number(root: &Path, sql: &str) -> i64 {
    db(root).query_row(sql, [], |r| r.get(0)).unwrap()
}
fn partials(root: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(root.join("files/incoming"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect()
}
fn stored(root: &Path, bytes: &[u8]) -> Option<Vec<u8>> {
    std::fs::read(root.join("files/objects").join(hex(bytes))).ok()
}

fn run(workspace: &Workspace, answers: usize) {
    let brain = Prepared::new((0..answers).map(|_| say("Done.")));
    run_until_idle(workspace, &brain, &Toolbox::new());
}
fn states(root: &Path) -> Vec<String> {
    let db = db(root);
    let mut statement = db
        .prepare("SELECT state FROM work w JOIN messages m ON m.id=w.message_id ORDER BY m.seq")
        .unwrap();
    statement
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

// Fault: the connection or the program ends in the middle of an upload.
#[test]
fn an_upload_resumes_at_the_last_verified_offset() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    let size = BAKERY.len();
    assert_eq!(
        send(&workspace, &put("bakery", BAKERY, 0, 10))["input"],
        json!({"itemId":"bakery","version":"1","received":10,"state":"pending"})
    );
    for (offset, end) in [(0, 10), (20, 30)] {
        let reply = send(&workspace, &put("bakery", BAKERY, offset, end));
        assert_eq!(reply["input"]["received"], 10, "{reply}");
    }
    drop(workspace);
    let workspace = open(temp.path());
    let asked = send(&workspace, &put("bakery", BAKERY, 0, 0));
    assert_eq!(asked["input"]["received"], 10, "{asked}");
    let reply = send(&workspace, &put("bakery", BAKERY, 10, size));
    assert_eq!(reply["input"]["state"], "available", "{reply}");
    assert_eq!(reply["input"]["received"], size);
    assert_eq!(stored(temp.path(), BAKERY).unwrap(), BAKERY);
    assert!(partials(temp.path()).is_empty());
}

// Fault: bytes arrive damaged.
#[test]
fn a_damaged_upload_is_refused_and_starts_again() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    let mut damaged = put("bakery", BAKERY, 0, BAKERY.len());
    let mut bytes = BAKERY.to_vec();
    bytes[0] ^= 1;
    damaged["data"] = base64(&bytes).into();
    assert_eq!(send(&workspace, &damaged)["code"], "conflict");
    assert_eq!(number(temp.path(), "SELECT count(*) FROM inputs"), 0);
    assert!(partials(temp.path()).is_empty());
    assert!(stored(temp.path(), &bytes).is_none());
    assert_eq!(
        send(&workspace, &put("bakery", BAKERY, 0, 0))["input"]["received"],
        0
    );
    upload_whole(&workspace, "bakery", BAKERY);
}

// Misuse: another file is sent under an item that is already stored.
#[test]
fn an_item_never_changes_its_content() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    upload_whole(&workspace, "bakery", BAKERY);
    let mut again = put("bakery", BAKERY, 0, 10);
    again["name"] = "renamed.csv".into();
    let reply = send(&workspace, &again);
    assert_eq!(reply["input"]["state"], "available", "{reply}");
    assert_eq!(reply["input"]["received"], BAKERY.len());
    assert_eq!(
        send(&workspace, &put("bakery", EXPENSES, 0, EXPENSES.len()))["code"],
        "conflict"
    );
    assert!(stored(temp.path(), EXPENSES).is_none());
}

// Fault: the message arrives before its file, or the file before the message.
// A paused job holds no later one back.
#[test]
fn a_request_waits_for_its_file_in_either_order() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    upload_whole(&workspace, "first", BAKERY);
    send(
        &workspace,
        &message("first", "Read it", Some(("first", BAKERY))),
    );
    run(&workspace, 1);
    send(
        &workspace,
        &message("second", "And this", Some(("second", EXPENSES))),
    );
    run(&workspace, 0);
    assert_eq!(states(temp.path()), ["finished", "pending_inputs"]);
    upload_whole(&workspace, "second", EXPENSES);
    run(&workspace, 1);
    assert_eq!(states(temp.path()), ["finished", "finished"]);

    send(&workspace, &message("third", "Hold on", None));
    let chat = |workspace: &Workspace| {
        send(
            workspace,
            &json!({"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"}),
        )
    };
    let target = chat(&workspace)["chat"]["turns"][2]["work"].clone();
    send(
        &workspace,
        &json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"pause","authorityGeneration":"1","workId":target["workId"],"expectedRevision":target["revision"],"control":"pause"}),
    );
    let cakes = b"product,price (Rp)\ncheesecake,60000\n";
    send(
        &workspace,
        &message("fourth", "This one", Some(("third", cakes))),
    );
    assert_eq!(states(temp.path())[3], "pending_inputs");
    upload_whole(&workspace, "third", cakes);
    run(&workspace, 1);
    assert_eq!(
        states(temp.path()),
        ["finished", "finished", "paused", "finished"]
    );
}

// Misuse: a request that leaves its folder, is too large or is malformed.
#[test]
fn an_upload_cannot_name_a_path_or_exceed_its_size() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    let refused = |field: &str, value: Value| {
        let mut request = put("bakery", BAKERY, 0, 10);
        request[field] = value;
        let reply = send(&workspace, &request);
        assert_eq!(reply["code"], "invalid_request", "{field} {request}");
    };
    for name in ["", ".", "..", "a/b", "a\\b", "a\nb", &"n".repeat(256)] {
        refused("name", name.into());
    }
    for size in [0, 20 * 1024 * 1024 + 1] {
        refused("size", size.into());
    }
    refused("size", 9.into());
    refused("offset", (BAKERY.len() + 1).into());
    refused("digest", "sha256:ABC".into());
    refused("itemId", "two words".into());
    for data in ["abc", "a===", "ab=c", "aWU=aWU=", "ab-_", "aR==", "aWV="] {
        refused("data", data.into());
    }
    refused("commandId", "extra".into());
    let large = vec![b'a'; 40000];
    assert_eq!(
        send(&workspace, &put("large", &large, 0, 32769))["code"],
        "invalid_request"
    );
    assert_eq!(
        send(&workspace, &put("large", &large, 0, 32768))["input"]["received"],
        32768
    );
    assert_eq!(partials(temp.path()).len(), 1);

    let outside = temp.path().join("outside");
    std::fs::write(&outside, b"keep").unwrap();
    let digest = format!("sha256:{}", hex(BAKERY));
    let key = serde_json::to_vec(&("owner", "bakery", "1", BAKERY.len(), digest)).unwrap();
    std::os::unix::fs::symlink(&outside, temp.path().join("files/incoming").join(hex(&key)))
        .unwrap();
    let reply = send(&workspace, &put("bakery", BAKERY, 0, BAKERY.len()));
    assert_eq!(reply["code"], "storage_unavailable", "{reply}");
    assert_eq!(std::fs::read(&outside).unwrap(), b"keep");
}

// Fault: the program is killed while a file is stored.
#[test]
fn a_killed_host_finishes_the_upload_and_the_work_once() {
    let request = message("change", "Read it", Some(("bakery", BAKERY)));
    if let Ok(root) = std::env::var("SANDY_INPUT_CRASH_ROOT") {
        let point = std::env::var("SANDY_INPUT_CRASH_POINT").unwrap();
        let workspace = open_at(Path::new(&root), now(), Some(point));
        send(&workspace, &request);
        upload_whole(&workspace, "bakery", BAKERY);
        panic!("crash point was not reached");
    }
    for point in ["after_input_promote", "before_input_commit"] {
        let temp = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "a_killed_host_finishes_the_upload_and_the_work_once",
            ])
            .env("SANDY_INPUT_CRASH_ROOT", temp.path())
            .env("SANDY_INPUT_CRASH_POINT", point)
            .status()
            .unwrap();
        assert!(!status.success(), "{point}");
        assert_eq!(states(temp.path()), ["pending_inputs"], "{point}");
        let workspace = open(temp.path());
        assert_eq!(send(&workspace, &request)["status"], "ok", "{point}");
        let asked = send(&workspace, &put("bakery", BAKERY, 0, 0));
        if asked["input"]["state"] == "pending" {
            let size = BAKERY.len();
            assert_eq!(asked["input"]["received"], size, "{point}");
            let reply = send(&workspace, &put("bakery", BAKERY, size, size));
            assert_eq!(reply["input"]["state"], "available", "{reply}");
        }
        run(&workspace, 1);
        for table in ["inputs", "work", "messages"] {
            let sql = format!("SELECT count(*) FROM {table}");
            assert_eq!(number(temp.path(), &sql), 1, "{point} {table}");
        }
        assert_eq!(states(temp.path()), ["finished"], "{point}");
    }
}

// Fault: cleaning up after unfinished uploads.
#[test]
fn cleanup_keeps_what_a_person_attached() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    upload_whole(&workspace, "bakery", BAKERY);
    send(&workspace, &put("expenses", EXPENSES, 0, 10));
    let later = UnixMillis(now() + 7 * 24 * 60 * 60 * 1000);
    workspace.collect_orphans(later, Duration::ZERO).unwrap();
    assert_eq!(stored(temp.path(), BAKERY).unwrap(), BAKERY);
    drop(workspace);
    let hour = 60 * 60 * 1000;
    drop(open_at(temp.path(), now() + 23 * hour, None));
    assert_eq!(partials(temp.path()).len(), 1);
    drop(open_at(temp.path(), now() + 25 * hour, None));
    assert!(partials(temp.path()).is_empty());
    assert_eq!(stored(temp.path(), BAKERY).unwrap(), BAKERY);
}

// Owner: the app and the program read the same examples of an upload.
#[test]
fn input_exchange_fixtures_match() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/input-exchanges.json"
    ))
    .unwrap();
    for case in cases {
        assert_eq!(
            send(&workspace, &case["request"]),
            case["reply"],
            "{}",
            case["name"]
        );
    }
}

// Misuse: a client names a channel that does not exist.
#[test]
fn only_an_existing_channel_takes_a_message() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    let mut request = message("change", "Hello", None);
    request["channelId"] = "store".into();
    let refused = serde_json::to_value(
        workspace.submit(&Session::owner(), &serde_json::to_vec(&request).unwrap()),
    )
    .unwrap();
    assert_eq!(refused["code"], "unavailable");
    assert_eq!(number(temp.path(), "SELECT count(*) FROM messages"), 0);
}

// Use, U07: a forgotten message leaves no word and no file behind, on disk too.
#[test]
fn a_deleted_message_leaves_nothing_on_disk() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    upload_whole(&workspace, "bakery", BAKERY);
    let request = message("cmd1", "FORGETME please", Some(("bakery", BAKERY)));
    assert_eq!(send(&workspace, &request)["status"], "ok");
    drop(workspace);
    let database = temp.path().join("state/workspace.db");
    let db = rusqlite::Connection::open(&database).unwrap();
    // As the program's own connection does.
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON; DELETE FROM messages;")
        .unwrap();
    drop(db);
    drop(open(temp.path()));
    assert!(stored(temp.path(), BAKERY).is_none());
    for file in ["state/workspace.db", "state/workspace.db-wal"] {
        let bytes = std::fs::read(temp.path().join(file)).unwrap_or_default();
        assert!(!bytes.windows(8).any(|w| w == b"FORGETME"), "{file}");
    }
}
