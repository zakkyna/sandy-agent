use sandy_core::ports::{Clock, Session, UnixMillis};
use sandy_core::protocol::{Query, RefusalCode, Reply};
use sandy_host::workspace::{Workspace, open_workspace};
use serde_json::{Value, json};
use tempfile::TempDir;

struct FixedClock;
impl Clock for FixedClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(1234)
    }
}
fn workspace() -> (TempDir, Workspace) {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(&temp.path().join("workspace"), FixedClock).unwrap();
    (temp, workspace)
}
fn general() -> Query {
    Query::GetOverview {
        view_ref: "general".into(),
    }
}
fn request(view: &str) -> Vec<u8> {
    serde_json::to_vec(
        &json!({"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":view}),
    )
    .unwrap()
}

#[test]
fn opens_general_offline() {
    let (temp, workspace) = workspace();
    let reply = serde_json::to_value(workspace.query(&Session::owner(), general())).unwrap();
    assert_eq!(reply["view"]["viewRef"], "general");
    assert_eq!(
        reply["view"],
        json!({"viewRef":"general","revision":"0","results":[],"questions":[],"work":[]})
    );
    assert_eq!(workspace.opened_at(), UnixMillis(1234));
    assert!(temp.path().join("workspace").is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(temp.path().join("workspace"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Workspace>();
    let file = temp.path().join("file");
    std::fs::write(&file, "").unwrap();
    assert!(open_workspace(&file, FixedClock).is_err());
}
#[test]
fn rejects_a_claimed_actor_or_role() {
    let (_temp, workspace) = workspace();
    for field in ["actor", "role"] {
        let mut value: Value = serde_json::from_slice(&request("general")).unwrap();
        value[field] = json!("admin");
        assert_eq!(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&value).unwrap()),
            Reply::refused(RefusalCode::InvalidRequest)
        );
    }
}
#[test]
fn refuses_an_incompatible_write_without_changing_state() {
    let (_temp, workspace) = workspace();
    let before = workspace.query(&Session::owner(), general());
    assert_eq!(
        workspace.submit(
            &Session::owner(),
            br#"{"protocol":{"major":2,"minor":0},"operation":"SubmitMessage"}"#
        ),
        Reply::refused(RefusalCode::UpgradeRequired)
    );
    assert_eq!(before, workspace.query(&Session::owner(), general()));
}
#[test]
fn refuses_calls_after_close() {
    let (_temp, workspace) = workspace();
    assert!(matches!(
        workspace.query(&Session::owner(), general()),
        Reply::Ok { .. }
    ));
    workspace.close();
    assert_eq!(
        workspace.query(&Session::owner(), general()),
        Reply::refused(RefusalCode::Unavailable)
    );
    assert_eq!(
        workspace.submit(&Session::owner(), &request("general")),
        Reply::refused(RefusalCode::Unavailable)
    );
    assert_eq!(
        workspace.submit(&Session::owner(), b"invalid"),
        Reply::refused(RefusalCode::Unavailable)
    );
}
#[test]
fn hides_unavailable_views_without_counts() {
    let (_temp, workspace) = workspace();
    let reply = workspace.submit(&Session::owner(), &request("private"));
    assert_eq!(
        serde_json::to_string(&reply).unwrap(),
        r#"{"status":"refused","protocol":{"major":1,"minor":0},"code":"unavailable"}"#
    );
}
fn compact(input: &str) -> String {
    let mut result = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for ch in input.chars() {
        if in_string {
            result.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
            result.push(ch);
        } else if !ch.is_whitespace() {
            result.push(ch);
        }
    }
    result
}
#[test]
fn matches_every_shared_exchange() {
    let (_temp, workspace) = workspace();
    let source = include_str!("../../../protocol/fixtures/exchanges-1.0.json");
    let cases: Vec<Value> = serde_json::from_str(source).unwrap();
    assert!(!cases.is_empty());
    let mut replies = source.split("\"reply\":").skip(1);
    for case in cases {
        let input = if let Some(raw) = case.get("rawRequest") {
            raw.as_str().unwrap().as_bytes().to_vec()
        } else {
            serde_json::to_vec(&case["request"]).unwrap()
        };
        let segment = replies.next().unwrap().trim_start();
        let mut stream = serde_json::Deserializer::from_str(segment).into_iter::<Value>();
        let fixture_reply = stream.next().unwrap().unwrap();
        assert_eq!(fixture_reply, case["reply"]);
        let expected = compact(&segment[..stream.byte_offset()]);
        assert_eq!(
            serde_json::to_string(&workspace.submit(&Session::owner(), &input)).unwrap(),
            expected,
            "{}",
            case["name"]
        );
    }
    assert!(replies.next().is_none());
}
#[test]
fn keeps_the_frozen_draft_example_consistent() {
    let (_temp, workspace) = workspace();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let draft = &fixture["draft"];
    let frozen = &fixture["frozenRequest"];
    assert_eq!(draft["parts"], frozen["parts"]);
    let parts = frozen["parts"].as_array().unwrap();
    let attachments: Vec<&Value> = parts.iter().filter(|p| p["kind"] == "attachment").collect();
    assert_eq!(attachments.len(), 2);
    assert_ne!(attachments[0]["itemId"], attachments[1]["itemId"]);
    assert_eq!(attachments[0]["name"], attachments[1]["name"]);
    assert_ne!(attachments[0]["digest"], attachments[1]["digest"]);
    let mut changed = fixture["changedReferenceRequest"].clone();
    let changed_parts = changed["parts"].as_array_mut().unwrap();
    let a2 = changed_parts
        .iter_mut()
        .find(|p| p["itemId"] == "a2")
        .unwrap();
    assert_ne!(a2["version"], attachments[1]["version"]);
    a2["version"] = attachments[1]["version"].clone();
    assert_eq!(&changed, frozen);
    assert_eq!(fixture["changedReferenceCode"], "conflict");
    assert_eq!(fixture["successorDraft"]["revision"], "4");
    assert_ne!(fixture["successorDraft"]["parts"], frozen["parts"]);
    let accepted = workspace.submit(&Session::owner(), &serde_json::to_vec(frozen).unwrap());
    assert!(matches!(accepted, Reply::Accepted { .. }));
    assert_eq!(
        workspace.submit(&Session::owner(), &serde_json::to_vec(frozen).unwrap()),
        accepted
    );
    assert_eq!(
        workspace.submit(
            &Session::owner(),
            &serde_json::to_vec(&fixture["changedReferenceRequest"]).unwrap()
        ),
        Reply::refused(RefusalCode::Conflict)
    );
    let receipt_request =
        json!({"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":"c1"});
    assert_eq!(
        workspace.submit(
            &Session::owner(),
            &serde_json::to_vec(&receipt_request).unwrap()
        ),
        accepted
    );
    let view = serde_json::to_value(workspace.query(&Session::owner(), general())).unwrap();
    assert_ne!(view["view"]["revision"], "0");
}
