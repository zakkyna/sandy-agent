use sandy_core::protocol::{Reply, decode_request};
use serde_json::{Value, json};

// Owner U37, U40. The app and host must agree on setup and removal.
#[test]
fn tool_exchanges_round_trip_and_removal_cannot_acquire_extra_scope() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/tool-exchanges.json"
    ))
    .unwrap();
    for case in cases {
        let request = &case["request"];
        assert!(decode_request(&serde_json::to_vec(request).unwrap()).is_ok());
        let reply: Reply = serde_json::from_value(case["reply"].clone()).unwrap();
        assert_eq!(
            serde_json::to_value(reply).unwrap(),
            case["reply"],
            "{}",
            case["name"]
        );
        if request["operation"] == "RemoveTool" {
            for (key, value) in [
                ("cost", json!(0)),
                ("digest", json!("latest")),
                ("questionId", json!("")),
                ("toolId", json!("../other")),
                ("install", json!(true)),
            ] {
                let mut altered = request.clone();
                altered[key] = value;
                assert!(decode_request(&serde_json::to_vec(&altered).unwrap()).is_err());
            }
        }
    }
}
