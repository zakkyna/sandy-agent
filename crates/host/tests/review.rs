//! Owner, U13: a second service can read a draft without getting any tools.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;
use desk::{Bench, Desk, message};
use prepared::{Prepared, say};
use sandy_core::protocol::{RefusalCode, decode_request};
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};

// Owner, U13: both apps see the same control, per-message choice and outcome.
#[test]
fn review_exchanges_match() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/review-exchanges.json"
    ))
    .unwrap();
    for case in cases {
        let bytes = serde_json::to_vec(&case["request"]).unwrap();
        assert!(decode_request(&bytes).is_ok(), "{case}");
        let reply: sandy_core::protocol::Reply =
            serde_json::from_value(case["reply"].clone()).unwrap();
        assert_eq!(
            serde_json::to_value(reply).unwrap(),
            case["reply"],
            "{case}"
        );
    }
}

// Owner, U13: asking for this message alone does not turn on collaboration.
#[test]
fn a_single_answer_does_not_need_a_second_account() {
    let desk = Desk::new();
    let mut ask = message(1, "Make this shorter.", &[]);
    ask["review"] = json!({"mode":"single"});
    let reply = desk.request(&ask);
    assert_eq!(reply["status"], "ok", "{reply}");
    let lead = Prepared::new([say("Shorter.")]);
    run_until_idle(desk.workspace(), &lead, &Bench::default());
    let turn = desk.turn(0);
    assert_eq!(turn["reply"]["text"], "Shorter.");
    assert!(turn["reply"].get("review").is_none());
}

// Misuse: options copied out of a model answer are never accepted as a grant.
#[test]
fn a_second_opinion_binds_the_choice_and_services_the_person_saw() {
    let mut ask = message(1, "Check my draft.", &[]);
    for review in [
        Value::Null,
        json!({"mode":"single","seen":"too_much"}),
        json!({"mode":"once"}),
        json!({"mode":"once","seen":""}),
        json!({"mode":"once","seen":"v1","with":"other"}),
        json!({"mode":"automatic"}),
    ] {
        ask["review"] = review;
        assert_eq!(
            decode_request(&serde_json::to_vec(&ask).unwrap()),
            Err(RefusalCode::InvalidRequest),
            "{ask}"
        );
    }
    let mut control = json!({"protocol":{"major":1,"minor":0},"operation":"ControlReview","control":"sign_in","authorityGeneration":"1","seen":"v1","with":"chatgpt"});
    assert!(decode_request(&serde_json::to_vec(&control).unwrap()).is_ok());
    for (key, value) in [
        ("with", json!("test")),
        ("control", json!("off")),
        ("seen", Value::Null),
        ("amount", json!(1)),
        ("actor", json!("owner")),
    ] {
        let before = control[key].clone();
        control[key] = value;
        assert_eq!(
            decode_request(&serde_json::to_vec(&control).unwrap()),
            Err(RefusalCode::InvalidRequest),
            "{control}"
        );
        if before == Value::Null {
            control.as_object_mut().unwrap().remove(key);
        } else {
            control[key] = before;
        }
    }
}
