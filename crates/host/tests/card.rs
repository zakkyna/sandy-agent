//! What a person sees of a finished file.
use sandy_core::ports::{Clock, IdSource, Session, UnixMillis};
use sandy_core::protocol::Query;
use sandy_host::files::inspect_pdf::inspect_pdf;
use sandy_host::scripted::Scripted;
use sandy_host::work_loop::step;
use sandy_host::workspace::{
    Check, CheckOutcome, Interpretation, PublishResult, Verdict, Workspace, open_workspace_with_ids,
};
use serde_json::{Value, json};
use std::path::Path;

#[path = "common/upload.rs"]
mod upload;
use upload::{hex, message, put};

const BAKERY: &[u8] = include_bytes!("../../../tests/fixtures/menu/bakery.csv");
const EXPENSES: &[u8] = b"item,price (Rp)\nelectricity,350000\ninternet,275000\nwater,90000\n";

struct At;
impl Clock for At {
    fn now(&self) -> UnixMillis {
        UnixMillis(1_798_000_000_000)
    }
}
#[derive(Default)]
struct Ids(std::sync::atomic::AtomicU64);
impl IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        let next = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(format!("{prefix}{next}"))
    }
}
struct Desk {
    temp: tempfile::TempDir,
    workspace: Workspace,
}
impl Desk {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let workspace = open_workspace_with_ids(temp.path(), At, Ids::default()).unwrap();
        Self { temp, workspace }
    }
    /// A desk whose one request has been carried out.
    fn with(item: &str, file: &[u8], text: &str) -> Self {
        let desk = Self::new();
        desk.upload(item, file);
        desk.send(&message("first", text, Some((item, file))));
        desk.run();
        desk
    }
    fn bakery() -> Self {
        Self::with("bakery", BAKERY, "Change banana bread to 48,000")
    }
    fn send(&self, request: &Value) -> Value {
        let session = self.workspace.local_session().unwrap();
        let bytes = serde_json::to_vec(request).unwrap();
        serde_json::to_value(self.workspace.submit(&session, &bytes)).unwrap()
    }
    fn upload(&self, item: &str, file: &[u8]) {
        let reply = self.send(&put(item, file, 0, file.len()));
        assert_eq!(reply["input"]["state"], "available", "{reply}");
    }
    fn run(&self) {
        let mut steps = 0;
        while step(&self.workspace, &Scripted, &Scripted).unwrap() {
            steps += 1;
            assert!(steps < 20, "the loop keeps reporting progress");
        }
    }
    fn view(&self) -> Value {
        let query = Query::GetOverview {
            view_ref: "general".into(),
        };
        let session = self.workspace.local_session().unwrap();
        serde_json::to_value(self.workspace.query(&session, query)).unwrap()["view"].clone()
    }
    fn card(&self) -> Value {
        let view = self.view();
        assert_eq!(view["results"].as_array().unwrap().len(), 1, "{view}");
        view["results"][0].clone()
    }
    fn revise(&self, text: &str) {
        let item = self.view()["work"][0].clone();
        let reply = self.send(&json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"revise","authorityGeneration":"1","directionRef":item["workId"],"expectedRevision":item["revision"],"scopeRef":item["scopeRef"],"change":{"kind":"text_choice","text":text}}));
        assert_eq!(reply["status"], "ok", "{reply}");
    }
    fn open(&self, card: &Value, version: &str) -> Value {
        self.send(&json!({"protocol":{"major":1,"minor":0},"operation":"OpenResult","resultId":card["resultId"],"version":version}))
    }
    fn read(&self, card: &Value, page: Option<u64>, offset: u64, length: u64) -> Value {
        let mut request = json!({"protocol":{"major":1,"minor":0},"operation":"ReadArtifact","resultId":card["resultId"],"version":card["version"],"offset":offset,"length":length});
        if let Some(page) = page {
            request["page"] = page.into();
        }
        self.send(&request)
    }
    fn whole(&self, card: &Value, page: Option<u64>) -> Vec<u8> {
        let mut bytes = Vec::new();
        loop {
            let reply = self.read(card, page, bytes.len() as u64, 4096);
            let chunk = decode(reply["data"].as_str().unwrap_or_else(|| panic!("{reply}")));
            let done = chunk.len() < 4096;
            bytes.extend(chunk);
            if done {
                return bytes;
            }
        }
    }
    fn object(&self, digest: &str) -> std::path::PathBuf {
        self.temp.path().join("files/objects").join(digest)
    }
}
fn decode(data: &str) -> Vec<u8> {
    let (mut out, mut n, mut bits) = (Vec::new(), 0u32, 0);
    for c in data.bytes().filter(|c| *c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        n = (n << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    out
}
fn changes(card: &Value) -> Vec<(&str, &str, &str)> {
    card["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["name"].as_str().unwrap(),
                c["before"].as_str().unwrap(),
                c["after"].as_str().unwrap(),
            )
        })
        .collect()
}
/// Replaces a stored copy with other content, as another program could.
fn overwrite(path: &Path, bytes: &[u8]) {
    std::fs::remove_file(path).unwrap();
    std::fs::write(path, bytes).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o400)).unwrap();
}

#[test]
fn a_card_shows_what_changed_and_where() {
    let desk = Desk::bakery();
    let card = desk.card();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["status"], "checked");
    assert_eq!(card["current"], true);
    assert_eq!(card["title"], "Bakery");
    assert_eq!(card["items"], 3);
    assert_eq!(card["scripted"], true);
    assert_eq!(card["source"]["name"], "bakery.csv");
    assert_eq!(card["source"]["othersMatch"], true);
    assert_eq!(card["olderVersions"], json!([]));
    assert_eq!(changes(&card), [("banana bread", "Rp45.000", "Rp48.000")]);
    assert_eq!(desk.open(&card, "1")["result"], card);

    let at: Vec<f64> = card["changes"][0]["at"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    let document = inspect_pdf(&desk.whole(&card, None)).unwrap();
    let (width, height) = document.page_size;
    assert_eq!(card["page"], json!({"width":width,"height":height}));
    let row = document.rows[0].bounds.map(f64::from);
    assert_eq!(document.rows[0].amount, "Rp48.000");
    let (width, height) = (f64::from(width), f64::from(height));
    assert!(at[0] > 0.5 && at[2] <= 1.0 && at[0] < at[2] && at[1] < at[3]);
    assert!(at[1] * height < row[3] && at[3] * height > row[1], "{at:?}");
    assert!(at[2] * width <= row[2] + 0.1, "{at:?}");
}

#[test]
fn a_second_correction_compares_with_the_version_before() {
    let desk = Desk::bakery();
    let first = desk.card();
    desk.revise("Change brownies to 35,000");
    desk.run();
    let card = desk.card();
    assert_eq!(card["version"], "2", "{card}");
    assert_eq!(changes(&card), [("brownies", "Rp30.000", "Rp35.000")]);
    assert_eq!(card["source"]["othersMatch"], false);
    assert_eq!(card["olderVersions"], json!(["1"]));
    let older = desk.open(&first, "1")["result"].clone();
    assert_eq!(older["state"], "checked", "{older}");
    assert_eq!(older["current"], false);
    assert_eq!(changes(&older), changes(&first));
}

#[test]
fn a_plain_list_has_no_changes_and_matches_its_file() {
    let desk = Desk::with("expenses", EXPENSES, "Make the menu PDF");
    let card = desk.card();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["items"], 3);
    assert_eq!(card["changes"], json!([]));
    assert_eq!(card["source"]["othersMatch"], true);
}

#[test]
fn a_file_changed_outside_is_never_opened() {
    let desk = Desk::bakery();
    let card = desk.card();
    overwrite(
        &desk.object(card["artifact"]["digest"].as_str().unwrap()),
        b"another program wrote this",
    );
    let changed = desk.card();
    assert_eq!(changed["state"], "changed_outside", "{changed}");
    assert_eq!(changed["status"], "unavailable");
    assert_eq!(changed["current"], false);
    assert_eq!(changed["title"], "Bakery");
    assert_eq!(changes(&changed), changes(&card));
    assert_eq!(desk.open(&card, "1")["code"], "unavailable");
    for page in [None, Some(1)] {
        assert_eq!(desk.read(&card, page, 0, 100)["code"], "unavailable");
    }
}

#[test]
fn a_changed_source_copy_takes_back_the_claim() {
    let desk = Desk::bakery();
    std::fs::remove_file(desk.object(&hex(BAKERY))).unwrap();
    let card = desk.card();
    assert_eq!(card["state"], "incomplete", "{card}");
    assert_eq!(card["status"], "incomplete");
    assert_eq!(card["current"], false);
    assert_eq!(desk.open(&card, "1")["result"], card);
}

#[test]
fn a_page_picture_is_bounded_and_checked() {
    let desk = Desk::bakery();
    let card = desk.card();
    let png = desk.whole(&card, Some(1));
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(png.len() > 4096 && png.len() < 8 * 1024 * 1024);
    let document = inspect_pdf(&desk.whole(&card, None)).unwrap();
    assert_eq!(png, document.png);
    assert_eq!(desk.read(&card, Some(2), 0, 100)["code"], "unavailable");
    assert_eq!(
        desk.read(&card, Some(1), png.len() as u64 + 1, 100)["code"],
        "unavailable"
    );
    let mut request = json!({"protocol":{"major":1,"minor":0},"operation":"ReadArtifact","resultId":card["resultId"],"version":"1","offset":0,"length":100});
    for page in [json!(0), json!("1"), json!(null), json!(1.5)] {
        request["page"] = page;
        assert_eq!(desk.send(&request)["code"], "invalid_request", "{request}");
    }
    request["page"] = 1.into();
    let stranger = Session {
        grants: Vec::new(),
        ..Session::owner()
    };
    let bytes = serde_json::to_vec(&request).unwrap();
    let refused = serde_json::to_value(desk.workspace.submit(&stranger, &bytes)).unwrap();
    assert_eq!(refused["code"], "unavailable");
}

#[test]
fn a_waiting_correction_keeps_the_last_file_checked() {
    let desk = Desk::bakery();
    desk.revise("Change banana cake to 50,000");
    desk.run();
    assert_eq!(desk.view()["work"][0]["state"], "waiting");
    let card = desk.card();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["version"], "1");
    assert_eq!(card["current"], true);
}

#[test]
fn a_text_result_without_facts_still_opens() {
    let desk = Desk::new();
    desk.send(&message("note", "Keep this note", None));
    let message_id = desk.view()["messages"][0]["messageId"]
        .as_str()
        .unwrap()
        .to_owned();
    desk.workspace
        .attach_work(&message_id, Interpretation::Outcomes(vec![None]))
        .unwrap();
    let work = desk.view()["work"][0].clone();
    desk.workspace
        .publish_result(
            &Session::owner(),
            PublishResult {
                result_id: "note".into(),
                version: "1".into(),
                outcome_id: work["workId"].as_str().unwrap().into(),
                message_id,
                expected_current: None,
                direction_revision: work["revision"].as_str().unwrap().into(),
                source_id: "source".into(),
                source_version: "1".into(),
                source_digest: "digest".into(),
                language: "en".into(),
                media_type: "text/plain".into(),
                purpose: "note".into(),
                checks: vec![Check {
                    name: "content".into(),
                    outcome: CheckOutcome::Pass,
                    evidence: "matched".into(),
                }],
                verdict: Verdict::Checked,
                bytes: b"abc".to_vec(),
            },
        )
        .unwrap();
    let card = desk.card();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["olderVersions"], json!([]));
    for absent in ["title", "items", "page", "changes", "scripted"] {
        assert!(card.get(absent).is_none(), "{absent}");
    }
    assert_eq!(desk.open(&card, "1")["result"], card);
    assert_eq!(desk.read(&card, Some(1), 0, 3)["code"], "unavailable");
}

/// The same keys and types everywhere, and the same values except where they
/// are ids or digests of one run.
fn assert_like(expected: &Value, found: &Value, path: &str) {
    match (expected, found) {
        (Value::Object(expected), Value::Object(found)) => {
            let keys = |o: &serde_json::Map<String, Value>| o.keys().cloned().collect::<Vec<_>>();
            assert_eq!(keys(expected), keys(found), "{path}");
            for (key, value) in expected {
                assert_like(value, &found[key], &format!("{path}.{key}"));
            }
        }
        (Value::Array(expected), Value::Array(found)) => {
            assert_eq!(expected.len(), found.len(), "{path}");
            for (i, (a, b)) in expected.iter().zip(found).enumerate() {
                assert_like(a, b, &format!("{path}[{i}]"));
            }
        }
        _ => {
            let run_bound = [
                "resultId",
                "outcomeId",
                "messageId",
                "revision",
                "directionRevision",
                "scopeRef",
                "sourceId",
                "digest",
                "version",
                "data",
                "size",
                "found",
                "expected",
            ]
            .iter()
            .any(|key| path.ends_with(&format!(".{key}")));
            if run_bound {
                assert_eq!(
                    std::mem::discriminant(expected),
                    std::mem::discriminant(found),
                    "{path}"
                );
            } else {
                assert_eq!(expected, found, "{path}");
            }
        }
    }
}

#[test]
fn card_exchanges_match_the_host() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/card-exchanges.json"
    ))
    .unwrap();
    let desk = Desk::bakery();
    desk.revise("Change brownies to 35,000");
    desk.run();
    let card = desk.card();
    let live = |case: &Value| {
        let mut request = case["request"].clone();
        if request.get("resultId").is_some() {
            request["resultId"] = card["resultId"].clone();
        }
        desk.send(&request)
    };
    assert_like(&cases[0]["reply"], &live(&cases[0]), "open");
    for case in &cases[2..4] {
        let mut expected = case["reply"].clone();
        let found = live(case);
        if expected.get("data").is_some() {
            expected["data"] = found["data"].clone();
            assert_eq!(decode(found["data"].as_str().unwrap()).len(), 12);
        }
        assert_eq!(found, expected, "{}", case["name"]);
    }
    overwrite(
        &desk.object(card["artifact"]["digest"].as_str().unwrap()),
        b"changed",
    );
    assert_like(&cases[1]["reply"], &live(&cases[1]), "overview");
    let tidy = Desk::with("expenses", EXPENSES, "Tidy up my expense notes");
    let found = tidy.open(&tidy.card(), "1");
    assert_like(&cases[4]["reply"], &found, "total");
    assert_eq!(
        cases[4]["reply"]["result"]["total"],
        found["result"]["total"]
    );
}
