//! The production billing policy with no outside connection. The local listener
//! only counts stray requests, including refreshes and model discovery.
#[path = "common/maker.rs"]
mod maker;

use sandy_core::agent::{Brain, Entry, Trouble};
use sandy_core::ports::Cancellation;
use sandy_core::protocol_chat::{AvailabilityProblem, BrainControl, BrainMaker, BrainState};
use sandy_host::brains::{Connection, Simulation};
use serde_json::json;
use std::path::Path;

struct Never;
impl Cancellation for Never {
    fn cancelled(&self) -> bool {
        false
    }
}

fn open(folder: &Path, listener: &maker::Maker) -> Connection {
    Connection::simulated(folder, Simulation::Services, &listener.url, Box::new(|| {})).unwrap()
}

// Misuse, U23: a still valid subscription, a previous model choice and
// claims on disk cannot grant permission to spend credits.
#[test]
fn quota_chatgpt_never_sends_material_or_discovers_models_without_a_zero_cost_contract() {
    let listener = maker::Maker::serve(|_| maker::Reply::Json(503, json!({})));
    let folder = tempfile::tempdir().unwrap();
    for expires in [u64::MAX, 0] {
        std::fs::write(
            folder.path().join("account.json"),
            json!({"host_id":"test","client_id":"test","subject":"test","access_token":"synthetic",
                "refresh_token":"synthetic","expires_at":expires,"signed_out":false,"ask_consent":false,
                "model":"known","included":true,"billing_verified":true,"simulated_plan":true}).to_string(),
        ).unwrap();
        let original = Connection::open(folder.path(), Box::new(|| {})).unwrap();
        let blocked = BrainState::Unavailable {
            with: BrainMaker::Chatgpt,
            problem: AvailabilityProblem::BillingUnknown,
        };
        assert_eq!(original.state(), blocked);
        assert!(!original.ready());
        drop(original);
        for _ in 0..2 {
            let brain = open(folder.path(), &listener);
            let message = [Entry::Person {
                text: "Private sentence".into(),
                files: vec!["attached/test.csv".into()],
            }];
            let reply = brain.next("Rules", &message, &[], &Never);
            assert_eq!(
                listener.requests().len(),
                0,
                "no refresh, model list or reply"
            );
            assert_eq!(reply, Err(Trouble::BillingUnknown));
            assert!(!brain.ready());
            assert_eq!(brain.state(), blocked);
            assert!(!brain.view().ways.contains_key(&BrainMaker::Chatgpt));
        }
    }
}

// Misuse, U23: an older client can still send the old sign-in command.
#[test]
fn quota_chatgpt_refuses_a_new_sign_in_before_opening_the_browser() {
    let listener = maker::Maker::serve(|_| maker::Reply::Json(503, json!({})));
    let folder = tempfile::tempdir().unwrap();
    let brain = open(folder.path(), &listener);
    for with in [Some(BrainMaker::Chatgpt), None] {
        assert!(matches!(
            brain.control(BrainControl::SignIn, with),
            BrainState::Missing { problem: None }
        ));
    }
    assert!(!folder.path().join("account.json").exists());
    assert!(listener.requests().is_empty());
}
