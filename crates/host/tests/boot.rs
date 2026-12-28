use sandy_core::ports::{Clock, Session, UnixMillis};
use sandy_core::protocol::{Query, RefusalCode, Reply};
use sandy_host::workspace::{Workspace, open_workspace};
use serde_json::{Value, json};

struct FixedClock;
impl Clock for FixedClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(1234)
    }
}
fn workspace() -> (tempfile::TempDir, Workspace) {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace(&temp.path().join("workspace"), FixedClock).unwrap();
    (temp, workspace)
}
fn general() -> Query {
    Query::GetChat {
        channel_id: "general".into(),
    }
}
fn chat() -> Value {
    json!({"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"})
}

// Use: the program is opened for the first time, without an account or network.
#[test]
fn opens_general_offline() {
    let (temp, workspace) = workspace();
    let mut reply = serde_json::to_value(workspace.query(&Session::owner(), general())).unwrap();
    // One message can be tried without an account. The offer is new at every opening.
    let brain = reply["chat"]["brain"].as_object_mut().unwrap();
    let offer = brain.remove("guestOffer").unwrap();
    let (route, opening) = offer.as_str().unwrap().split_once(':').unwrap();
    assert_eq!(route, "kilo-free-text-v1");
    assert!(opening.len() == 32 && opening.bytes().all(|b| b.is_ascii_hexdigit()));
    // Nobody looked for AI programs yet. Elsewhere than on macOS none can be used.
    let looked = brain.remove("assistants");
    assert_eq!(looked, cfg!(target_os = "macos").then(|| json!([])));
    assert_eq!(
        reply["chat"],
        json!({"channelId":"general","authorityGeneration":"1","revision":"0","turns":[],"brain":{"state":"missing","ways":{
            "openrouter":{"readers":["Decart","Google","Recursive"],"kept":"unstated","learned":"no",
                "jobsADay":7,"keptDays":55,"seesPictures":true}}},
            "search":{"state":"ask","readers":["Parallel","Exa"],"research":true},
            "memory":[],"skills":0})
    );
    assert_eq!(workspace.opened_at(), UnixMillis(1234));
    use std::os::unix::fs::PermissionsExt;
    for folder in ["", "brain", "jobs"] {
        let path = temp.path().join("workspace").join(folder);
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{folder}");
    }
    let file = temp.path().join("file");
    std::fs::write(&file, "").unwrap();
    assert!(open_workspace(&file, FixedClock).is_err());
}

// Misuse: a client claims who it is, or asks for a channel it may not see.
#[test]
fn rejects_a_claimed_actor_and_hides_other_channels() {
    let (_temp, workspace) = workspace();
    for field in ["actor", "role"] {
        let mut request = chat();
        request[field] = json!("admin");
        assert_eq!(
            workspace.submit(&Session::owner(), &serde_json::to_vec(&request).unwrap()),
            Reply::refused(RefusalCode::InvalidRequest)
        );
    }
    let mut request = chat();
    request["channelId"] = json!("elsewhere");
    assert_eq!(
        workspace.submit(&Session::owner(), &serde_json::to_vec(&request).unwrap()),
        Reply::refused(RefusalCode::Unavailable)
    );
}

// Fault: a request arrives while the program closes.
#[test]
fn refuses_calls_after_close() {
    let (_temp, workspace) = workspace();
    workspace.close();
    assert_eq!(
        workspace.query(&Session::owner(), general()),
        Reply::refused(RefusalCode::Unavailable)
    );
}
