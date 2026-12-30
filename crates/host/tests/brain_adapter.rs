//! T20b contributor rehearsal. From the repository root, run
//! cargo test --offline --locked -p sandy-host --test brain_adapter
//! Desk opens a temporary workspace. Bench records simulated searches locally.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use desk::{Bench, Desk, done};
use prepared::{Prepared, call, say};
use sandy_core::agent::{Brain, Entry, Outcome, Step, ToolSpec, Trouble, Web};
use sandy_core::ports::{Cancellation, UnixMillis};
use sandy_host::agent::run_until_idle;
use serde_json::json;
use std::sync::atomic::Ordering;

/// Requests one search for the current message. A replacement brain can
/// finish from the journal even if a different brain chose the call ID.
struct Lookup;

impl Brain for Lookup {
    fn ready(&self) -> bool {
        true
    }

    fn next(
        &self,
        _rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        _stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        let mut history = talk.iter().rev();
        while let Some(entry) = history.next() {
            match entry {
                Entry::Outcome { call: id, outcome } => {
                    let Some(Entry::Call(request)) = history.next() else {
                        return Err(Trouble::Broken);
                    };
                    assert_eq!(&request.id, id);
                    if request.tool == "search_web" {
                        return match outcome {
                            Outcome::Done { text, .. } => say(text),
                            Outcome::Refused(_) => say("I did not search."),
                        };
                    }
                }
                Entry::Person { text, .. } => {
                    if tools.iter().any(|tool| tool.name == "search_web") {
                        return call("lookup", "search_web", json!({"words": text}));
                    }
                    return say("Search is unavailable.");
                }
                _ => {}
            }
        }
        Err(Trouble::Broken)
    }
}

fn searches() -> Bench {
    Bench::running(|_, call, _| {
        assert_eq!(call.tool, "search_web");
        let words = call.arguments["words"].as_str().unwrap();
        let mut result = done(&format!("Result for {words}"), &[]);
        if let Outcome::Done { web, .. } = &mut result {
            *web = Some(Box::new(Web {
                words: Some(words.into()),
                asked: vec!["Parallel".into()],
                ..Web::default()
            }));
        }
        Some(result)
    })
}

// Use U38, Fault U04. The same model call ID in two messages does not
// carry over a refusal or let a late yes answer the new question.
#[test]
fn each_message_uses_its_own_answer_after_reopening() {
    let mut desk = Desk::new();
    let tools = searches();
    desk.ask("River ferry times", &[]);
    run_until_idle(desk.workspace(), &Lookup, &tools);
    let late = desk.answer_to(0, 0, "yes");
    assert_eq!(desk.answer(0, "no")["status"], "ok");
    desk.reopen();
    run_until_idle(desk.workspace(), &Lookup, &tools);
    assert_eq!(desk.turn(0)["reply"]["text"], "I did not search.");
    assert_eq!(desk.turn(0)["reply"]["web"]["searchDeclined"], true);

    desk.ask("Museum hours", &[]);
    run_until_idle(desk.workspace(), &Lookup, &tools);
    assert_eq!(desk.request(&late)["code"], "conflict");
    let work = desk.turn(1)["work"].clone();
    assert_eq!(work["state"], "needs_permission");
    assert_eq!(work["questions"][0]["words"], "Museum hours");
    assert!(tools.ran().is_empty());
    assert_eq!(desk.answer(1, "yes")["status"], "ok");
    desk.reopen();
    run_until_idle(desk.workspace(), &Lookup, &tools);
    assert_eq!(tools.ran(), ["search_web lookup"]);
    assert_eq!(desk.turn(1)["reply"]["text"], "Result for Museum hours");
    assert_eq!(
        desk.turn(1)["reply"]["web"]["searches"],
        json!([{"words":"Museum hours","with":["Parallel"]}])
    );
}

// Owner U23, Fault U04. The first brain runs out of quota after the
// approved search. A new one must wait, then reuse the recorded result.
#[test]
fn changing_brains_after_a_limit_does_not_repeat_the_search() {
    let mut desk = Desk::new();
    let tools = searches();
    let until = desk.clock.0.load(Ordering::SeqCst) + 5_000;
    let first = Prepared::new([
        call("previous", "search_web", json!({"words":"last train"})),
        Err(Trouble::Limit {
            until: Some(UnixMillis(until)),
        }),
    ]);
    desk.ask("When is the last train?", &[]);
    run_until_idle(desk.workspace(), &first, &tools);
    assert_eq!(desk.answer(0, "yes")["status"], "ok");
    run_until_idle(desk.workspace(), &first, &tools);
    assert_eq!(tools.ran(), ["search_web previous"]);
    desk.reopen();
    run_until_idle(desk.workspace(), &Lookup, &tools);
    assert_eq!(
        desk.turn(0)["work"]["trouble"],
        json!({"code":"limit","until":until})
    );
    desk.clock.0.store(until, Ordering::SeqCst);
    run_until_idle(desk.workspace(), &Lookup, &tools);
    assert_eq!(desk.turn(0)["reply"]["text"], "Result for last train");
    assert_eq!(tools.ran(), ["search_web previous"]);
}

// Use U34. Stop arrives after approval but before the worker runs.
#[test]
fn stopping_approved_work_survives_reopening() {
    let mut desk = Desk::new();
    let tools = searches();
    desk.ask("Garden hours", &[]);
    run_until_idle(desk.workspace(), &Lookup, &tools);
    assert_eq!(desk.answer(0, "yes")["status"], "ok");
    assert_eq!(desk.control(0, "stop")["status"], "ok");
    desk.reopen();
    run_until_idle(desk.workspace(), &Lookup, &tools);
    assert_eq!(desk.turn(0)["work"]["state"], "stopped");
    assert!(desk.turn(0).get("reply").is_none());
    assert!(tools.ran().is_empty());
}

// Use U38. The person turns search off before an approved call can run.
#[test]
fn withdrawing_search_blocks_pending_and_future_lookups() {
    let mut desk = Desk::new();
    let tools = searches();
    desk.ask("Ferry tickets", &[]);
    run_until_idle(desk.workspace(), &Lookup, &tools);
    assert_eq!(desk.answer(0, "yes")["status"], "ok");
    assert_eq!(desk.search(false)["chat"]["search"]["state"], "off");
    desk.reopen();
    run_until_idle(desk.workspace(), &Lookup, &tools);
    assert_eq!(desk.turn(0)["reply"]["text"], "I did not search.");
    desk.ask("Bus tickets", &[]);
    run_until_idle(desk.workspace(), &Lookup, &tools);
    assert_eq!(desk.turn(1)["reply"]["text"], "Search is unavailable.");
    assert!(tools.ran().is_empty());
}
