//! Attached files and the step from a stored sentence to work.
use sandy_core::ports::{Clock, IdSource, Session, UnixMillis};
use sandy_core::protocol::Query;
use sandy_host::scripted::Scripted;
use sandy_host::work_loop::step;
use sandy_host::workspace::{Workspace, open_workspace_with_hook};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[path = "common/upload.rs"]
mod upload;
use upload::{attachment, base64, hex, message, put};

const BAKERY: &[u8] = include_bytes!("../../../tests/fixtures/menu/bakery.csv");
const EXPENSES: &[u8] = b"item,price (Rp)\nelectricity,350000\ninternet,275000\n";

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
fn view(workspace: &Workspace, session: &Session) -> Value {
    let query = Query::GetOverview {
        view_ref: "general".into(),
    };
    serde_json::to_value(workspace.query(session, query)).unwrap()["view"].clone()
}
fn run(workspace: &Workspace) {
    let mut steps = 0;
    while step(workspace, &Scripted, &Scripted).unwrap() {
        steps += 1;
        assert!(steps < 20, "the loop keeps reporting progress");
    }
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
    let name: String = db(temp.path())
        .query_row("SELECT name FROM inputs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "bakery.csv");
    assert!(stored(temp.path(), EXPENSES).is_none());
}

#[test]
fn a_request_waits_for_its_file_in_either_order() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    let owner = Session::owner();

    upload_whole(&workspace, "first", BAKERY);
    let text = "Change banana bread to 48,000";
    send(&workspace, &message("first", text, Some(("first", BAKERY))));
    assert_eq!(
        view(&workspace, &owner)["messages"][0]["inputState"],
        "available"
    );
    run(&workspace);
    assert_eq!(number(temp.path(), "SELECT count(*) FROM results"), 1);

    let text = "Ubah electricity jadi 360.000";
    send(
        &workspace,
        &message("second", text, Some(("second", EXPENSES))),
    );
    assert!(!step(&workspace, &Scripted, &Scripted).unwrap());
    assert_eq!(
        view(&workspace, &owner)["messages"][1]["inputState"],
        "pending"
    );
    upload_whole(&workspace, "second", EXPENSES);
    assert_eq!(
        view(&workspace, &owner)["messages"][1]["inputState"],
        "available"
    );
    run(&workspace);
    assert_eq!(number(temp.path(), "SELECT count(*) FROM results"), 2);

    let target = view(&workspace, &owner)["work"][0].clone();
    let mut queued = message("third", "later", None);
    queued["timing"] = json!({"kind":"queue_next","targetWorkId":target["workId"],"targetRevision":target["revision"]});
    let entry = send(&workspace, &queued)["receipt"]["queue"][0].clone();
    let edit = |command: &str, revision: &Value, change: Value| json!({"protocol":{"major":1,"minor":0},"operation":"EditQueued","commandId":command,"authorityGeneration":"1","queueEntryId":entry["queueEntryId"],"expectedRevision":revision,"change":change});
    let cakes = b"product,price (Rp)\ncheesecake,60000\n";
    let replaced = send(
        &workspace,
        &edit(
            "replace",
            &entry["revision"],
            json!({"kind":"replace_parts","parts":[{"kind":"text","text":"Change cheesecake to 65,000","marks":[]},attachment("third", cakes)]}),
        ),
    );
    assert_eq!(replaced["status"], "ok", "{replaced}");
    upload_whole(&workspace, "third", cakes);
    // Still queued, so it is not read although its file is here.
    assert!(!step(&workspace, &Scripted, &Scripted).unwrap());

    let pears = b"product,price (Rp)\npear tart,40000\n";
    let replaced = send(
        &workspace,
        &edit(
            "replace-again",
            &replaced["receipt"]["queue"][0]["revision"],
            json!({"kind":"replace_parts","parts":[{"kind":"text","text":"Change pear tart to 45,000","marks":[]},attachment("fourth", pears)]}),
        ),
    );
    let sent = send(
        &workspace,
        &edit(
            "now",
            &replaced["receipt"]["queue"][0]["revision"],
            json!({"kind":"send_now"}),
        ),
    );
    assert_eq!(sent["status"], "ok", "{sent}");
    assert!(!step(&workspace, &Scripted, &Scripted).unwrap());
    upload_whole(&workspace, "fourth", pears);
    run(&workspace);
    assert_eq!(number(temp.path(), "SELECT count(*) FROM results"), 3);
    assert_eq!(number(temp.path(), "SELECT count(*) FROM work"), 3);
}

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

#[test]
fn a_killed_host_finishes_the_upload_and_the_work_once() {
    let request = message(
        "change",
        "Change banana bread to 48,000",
        Some(("bakery", BAKERY)),
    );
    if let Ok(root) = std::env::var("SANDY_INPUT_CRASH_ROOT") {
        let point = std::env::var("SANDY_INPUT_CRASH_POINT").unwrap();
        let workspace = open_at(Path::new(&root), now(), Some(point));
        send(&workspace, &request);
        upload_whole(&workspace, "bakery", BAKERY);
        run(&workspace);
        panic!("crash point was not reached");
    }
    for point in [
        "after_input_promote",
        "before_input_commit",
        "before_reading_commit",
    ] {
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
        assert_eq!(
            number(temp.path(), "SELECT count(*) FROM work"),
            0,
            "{point}"
        );
        let workspace = open(temp.path());
        assert_eq!(send(&workspace, &request)["status"], "ok", "{point}");
        let asked = send(&workspace, &put("bakery", BAKERY, 0, 0));
        if asked["input"]["state"] == "pending" {
            let size = BAKERY.len();
            assert_eq!(asked["input"]["received"], size, "{point}");
            upload_whole_from(&workspace, size);
        }
        run(&workspace);
        for table in ["inputs", "work", "work_jobs", "results", "messages"] {
            let sql = format!("SELECT count(*) FROM {table}");
            assert_eq!(number(temp.path(), &sql), 1, "{point} {table}");
        }
    }
}
/// Asks the host to finish a copy it already holds completely.
fn upload_whole_from(workspace: &Workspace, size: usize) {
    let reply = send(workspace, &put("bakery", BAKERY, size, size));
    assert_eq!(reply["input"]["state"], "available", "{reply}");
}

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

#[test]
fn a_file_in_another_existing_channel_is_worked_on() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open(temp.path());
    db(temp.path())
        .execute(
            "INSERT INTO channels SELECT 'store',id,'Store' FROM workspace",
            [],
        )
        .unwrap();
    assert_eq!(
        workspace.local_session().unwrap().grants,
        ["general", "store"]
    );
    upload_whole(&workspace, "bakery", BAKERY);
    let mut request = message(
        "change",
        "Change banana bread to 48,000",
        Some(("bakery", BAKERY)),
    );
    request["channelId"] = "store".into();
    let refused = serde_json::to_value(
        workspace.submit(&Session::owner(), &serde_json::to_vec(&request).unwrap()),
    )
    .unwrap();
    assert_eq!(refused["code"], "unavailable");
    assert_eq!(send(&workspace, &request)["status"], "ok");
    run(&workspace);
    assert_eq!(number(temp.path(), "SELECT count(*) FROM results"), 1);
    let work = |session: &Session| view(&workspace, session)["work"].as_array().unwrap().len();
    assert_eq!(work(&workspace.local_session().unwrap()), 1);
    assert_eq!(work(&Session::owner()), 0);
}
