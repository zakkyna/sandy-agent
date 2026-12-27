//! Messages that go to the free AI without an account, with a stubbed provider.
use crate::desk::{Bench, Desk};
use crate::prepared::{Prepared, say};
use crate::store::guest::{Said, Talk};
use sandy_core::agent::Trouble;
use sandy_core::ports::Cancellation;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

type Seen = Arc<Mutex<Vec<String>>>;
const TEXT: &str = "Say hello in French";

fn digest(text: &str) -> String {
    let hex: String = Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("sha256:{hex}")
}

fn offer(desk: &Desk) -> String {
    desk.chat()["brain"]["guestOffer"]
        .as_str()
        .unwrap()
        .to_string()
}

fn guest_message(number: u64, text: &str, offer: &str) -> Value {
    let mut request = crate::desk::message(number, text, &[]);
    request["guest"] = json!({"offer": offer, "digest": digest(text)});
    request
}

/// Sends the guest message the person approved and returns the reply to it.
fn approve(desk: &Desk, number: u64, text: &str) -> Value {
    let reply = desk.request(&guest_message(number, text, &offer(desk)));
    assert_eq!(reply["status"], "ok", "{reply}");
    reply
}

/// Lets a worker run until no job can go on; the stub keeps what it gets.
fn pump(desk: &Desk, brain: &Prepared, seen: &Seen, answer: fn() -> Result<String, Trouble>) {
    let log = Arc::clone(seen);
    let guest = move |talk: &Talk, _stop: &dyn Cancellation| -> Result<Said, Trouble> {
        let earlier = talk.earlier.iter().map(|(a, b)| format!("{a} > {b} > "));
        let told = earlier.collect::<String>() + &talk.text;
        log.lock().unwrap().push(told);
        answer().map(Said::Answer)
    };
    let tools = Bench::default();
    let hands = super::Hands::default();
    while super::once(desk.workspace(), brain, &tools, &hands, &guest) == Ok(true) {}
}

fn free() -> Result<String, Trouble> {
    Ok("Bonjour".to_string())
}

fn broken() -> Result<String, Trouble> {
    Err(Trouble::Failed)
}

fn state(desk: &Desk) -> String {
    desk.turn(0)["work"]["state"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn seen() -> Seen {
    Seen::default()
}

// Owner. The person approved one exact text, so it is sent once and the reply shows in the chat.
#[test]
fn the_approved_text_is_sent_once_and_answered() {
    let desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    approve(&desk, 100, TEXT);
    pump(&desk, &brain, &log, free);
    pump(&desk, &brain, &log, free);
    assert_eq!(*log.lock().unwrap(), vec![TEXT.to_string()]);
    assert_eq!(state(&desk), "finished");
    assert_eq!(desk.turn(0)["reply"]["text"], "Bonjour");
}

// Owner. The same command replays its receipt, even after the workspace was opened again.
#[test]
fn a_receipt_replays_after_reopen_without_a_second_send() {
    let mut desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    let request = guest_message(100, TEXT, &offer(&desk));
    assert_eq!(desk.request(&request)["status"], "ok");
    pump(&desk, &brain, &log, free);
    desk.reopen();
    assert_eq!(desk.request(&request)["status"], "ok");
    pump(&desk, &brain, &log, free);
    assert_eq!(desk.turns().len(), 1);
    assert_eq!(log.lock().unwrap().len(), 1);
    assert_eq!(state(&desk), "finished");
}

// Fault. The consent covers one opening of the workspace, so a restart before the worker sends nothing.
#[test]
fn the_offer_expires_across_a_restart_before_the_worker() {
    let mut desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    approve(&desk, 100, TEXT);
    desk.reopen();
    pump(&desk, &brain, &log, free);
    assert!(log.lock().unwrap().is_empty());
    assert_ne!(state(&desk), "finished");
}

// Misuse. Text or parts changed after the consent must never reach the provider.
#[test]
fn changed_text_or_extra_parts_are_not_sent() {
    let cases = [
        r#"[{"kind":"text","text":"Say hello in German","marks":[]}]"#,
        r#"[{"kind":"text","text":"Say hello in French","marks":[]},{"kind":"text","text":"more","marks":[]}]"#,
    ];
    for parts in cases {
        let desk = Desk::new();
        let (log, brain) = (seen(), Prepared::new([]));
        approve(&desk, 100, TEXT);
        desk.db()
            .execute("UPDATE messages SET parts=?1", [parts])
            .unwrap();
        pump(&desk, &brain, &log, free);
        assert!(log.lock().unwrap().is_empty(), "{parts}");
        assert_ne!(state(&desk), "finished");
    }
}

// Misuse. A stored digest that no longer fits the visible text is not honoured.
#[test]
fn a_changed_digest_is_not_sent() {
    let desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    approve(&desk, 100, TEXT);
    desk.db()
        .execute("UPDATE guest_sends SET digest=?1", [digest("other")])
        .unwrap();
    pump(&desk, &brain, &log, free);
    assert!(log.lock().unwrap().is_empty());
}

// Misuse. A wrong digest or an offer of another opening is refused when the message is sent.
#[test]
fn a_wrong_digest_or_old_offer_is_refused() {
    let desk = Desk::new();
    let mut wrong = guest_message(100, TEXT, &offer(&desk));
    wrong["guest"]["digest"] = digest("other").into();
    assert_ne!(desk.request(&wrong)["status"], "ok");
    let old = "kilo-free-text-v1:00000000000000000000000000000000";
    assert_ne!(desk.request(&guest_message(101, TEXT, old))["status"], "ok");
    assert!(desk.turns().is_empty());
}

// Fault. A job cancelled before the worker came is not sent.
#[test]
fn a_cancelled_message_is_not_sent() {
    let desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    approve(&desk, 100, TEXT);
    assert_eq!(desk.control(0, "stop")["status"], "ok");
    pump(&desk, &brain, &log, free);
    assert!(log.lock().unwrap().is_empty());
    assert_ne!(state(&desk), "finished");
}

// Fault. A failing provider ends the work and is never asked again, not even after a restart.
#[test]
fn a_failure_is_not_retried() {
    let mut desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    approve(&desk, 100, TEXT);
    pump(&desk, &brain, &log, broken);
    pump(&desk, &brain, &log, free);
    desk.reopen();
    pump(&desk, &brain, &log, free);
    assert_eq!(log.lock().unwrap().len(), 1);
    assert_ne!(state(&desk), "finished");
}

// Misuse. An ordinary message after a guest one must not carry the guest text to its brain.
#[test]
fn ordinary_history_does_not_carry_the_guest_text() {
    let desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([say("Fine.")]));
    approve(&desk, 100, TEXT);
    pump(&desk, &brain, &log, free);
    desk.ask("Plain request", &[]);
    pump(&desk, &brain, &log, free);
    assert_eq!(log.lock().unwrap().len(), 1);
    let shown = brain.shown.lock().unwrap();
    assert_eq!(shown.len(), 1);
    assert!(!format!("{shown:?}").contains(TEXT));
}

// Fault. An earlier request that waits for the connection to come back must not hold up a guest message.
#[test]
fn an_earlier_request_that_waits_does_not_hold_up_a_guest_message() {
    let desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([Err(Trouble::Offline)]));
    desk.ask("Plain request", &[]);
    pump(&desk, &brain, &log, free);
    assert!(desk.turn(0)["work"]["goOnAt"].is_u64(), "{}", desk.turn(0));
    approve(&desk, 100, TEXT);
    pump(&desk, &brain, &log, free);
    assert_eq!(*log.lock().unwrap(), vec![TEXT.to_string()]);
    assert_eq!(desk.turn(1)["work"]["state"], "finished");
    assert_eq!(state(&desk), "needs_review");
}

// Fault. Sandy died after the consent was spent, so nobody knows whether the text left. It is not sent again.
#[test]
fn a_crash_after_the_consent_was_spent_sends_nothing_more() {
    let mut desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    approve(&desk, 100, TEXT);
    desk.db()
        .execute_batch("UPDATE guest_sends SET spent=1; UPDATE work SET state='running'")
        .unwrap();
    pump(&desk, &brain, &log, free);
    desk.reopen();
    pump(&desk, &brain, &log, free);
    assert!(log.lock().unwrap().is_empty());
    assert_eq!(state(&desk), "needs_review");
}

// Fault. The person pressed Stop while the text was out. The answer that still comes is not kept.
#[test]
fn an_answer_after_stop_is_not_kept() {
    let desk = Arc::new(Desk::new());
    let brain = Prepared::new([]);
    approve(&desk, 100, TEXT);
    let presses = Arc::clone(&desk);
    let guest = move |_: &Talk, _: &dyn Cancellation| -> Result<Said, Trouble> {
        assert_eq!(presses.control(0, "stop")["status"], "ok");
        free().map(Said::Answer)
    };
    let tools = Bench::default();
    let hands = super::Hands::default();
    while super::once(desk.workspace(), &brain, &tools, &hands, &guest) == Ok(true) {}
    assert_eq!(state(&desk), "stopped");
    assert!(!desk.turn(0).to_string().contains("Bonjour"));
}

// Fault. A guest message that failed stays where it is when an AI is connected later.
#[test]
fn a_connected_ai_does_not_take_over_a_failed_guest_message() {
    let desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([say("Not asked for.")]));
    approve(&desk, 100, TEXT);
    pump(&desk, &brain, &log, || Err(Trouble::Busy { until: None }));
    let store = &desk.workspace().store;
    store
        .wake(sandy_core::ports::UnixMillis(u64::MAX >> 1), true, true)
        .unwrap();
    assert_eq!(state(&desk), "needs_review");
    pump(&desk, &brain, &log, free);
    assert_eq!(log.lock().unwrap().len(), 1);
    assert_eq!(state(&desk), "needs_review");
    assert!(brain.shown.lock().unwrap().is_empty());
}

// Misuse. An address in a guest message was never typed for the AI connected later, so that one still has to ask.
#[test]
fn guest_text_does_not_loosen_a_later_question() {
    let desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    approve(&desk, 100, "Explain https://example.com/a?id=48291");
    pump(&desk, &brain, &log, free);
    desk.ask("Plain request", &[]);
    let store = &desk.workspace().store;
    let job = store
        .take(
            &HashSet::new(),
            &HashMap::new(),
            sandy_core::ports::UnixMillis(1),
        )
        .unwrap()
        .unwrap();
    assert_eq!(store.known(&job).unwrap().typed, ["Plain request"]);
}

// Fault. A copy of the chat never sends what waited in it, not even after a press of Resume.
#[test]
fn a_restored_copy_does_not_send_a_waiting_guest_message() {
    let mut desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    approve(&desk, 100, TEXT);
    crate::store::quiet(&mut desk.db(), "1").unwrap();
    desk.reopen();
    pump(&desk, &brain, &log, free);
    assert_eq!(state(&desk), "paused");
    assert_ne!(desk.control(0, "resume")["status"], "ok");
    pump(&desk, &brain, &log, free);
    assert!(log.lock().unwrap().is_empty());
}

// Use. After the first answer people go deeper or revise it, so the free AI is told what it had and gave.
#[test]
fn a_follow_up_carries_only_the_answered_free_messages() {
    let mut desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([say("Ordinary answer.")]));
    approve(&desk, 100, TEXT);
    pump(&desk, &brain, &log, free);
    approve(&desk, 101, "Lost on the way");
    pump(&desk, &brain, &log, broken);
    desk.ask("Plain request", &[]);
    pump(&desk, &brain, &log, free);
    desk.reopen();
    approve(&desk, 102, "Make it longer");
    pump(&desk, &brain, &log, free);
    let last = log.lock().unwrap().last().unwrap().clone();
    assert_eq!(last, format!("{TEXT} > Bonjour > Make it longer"));
}

// Fault. A long talk keeps its newest pairs whole instead of growing without end.
#[test]
fn a_long_talk_drops_its_oldest_pairs() {
    let desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    for number in 0..6u64 {
        approve(
            &desk,
            100 + number,
            &format!("{number}{}", "x".repeat(11_000)),
        );
        pump(&desk, &brain, &log, free);
    }
    let last = log.lock().unwrap().last().unwrap().clone();
    let told: Vec<char> = last
        .split(" > ")
        .step_by(2)
        .filter_map(|t| t.chars().next())
        .collect();
    assert_eq!(told, ['1', '2', '3', '4', '5']);
}

/// Two workers side by side, until neither finds a job. The first message is
/// answered only once the second has come to the free AI too.
fn side_by_side(desk: &Desk, second: impl Fn(&Talk) -> Said + Sync) -> Vec<String> {
    let (log, brain) = (seen(), Prepared::new([]));
    let (arrived, both) = (Mutex::new(0), std::sync::Condvar::new());
    let tools = Bench::default();
    let hands = super::Hands::default();
    let guest = |talk: &Talk, _: &dyn Cancellation| -> Result<Said, Trouble> {
        let earlier = talk.earlier.iter().map(|(a, b)| format!("{a} > {b} > "));
        let told = earlier.collect::<String>() + &talk.text;
        log.lock().unwrap().push(told);
        let mut count = arrived.lock().unwrap();
        *count += 1;
        both.notify_all();
        if talk.text != TEXT {
            return Ok(second(talk));
        }
        let patience = std::time::Duration::from_secs(20);
        let wait = both.wait_timeout_while(count, patience, |count| *count < 2);
        assert!(!wait.unwrap().1.timed_out(), "the second never came");
        free().map(Said::Answer)
    };
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                while desk.turns().iter().any(|turn| {
                    ["pending", "running"].contains(&turn["work"]["state"].as_str().unwrap())
                }) {
                    super::once(desk.workspace(), &brain, &tools, &hands, &guest).unwrap();
                }
            });
        }
    });
    log.lock().unwrap().clone()
}

// Owner. "I chat in one conversation only, and there are tasks that are worked on in parallel", 28 December 2026.
#[test]
fn two_free_messages_are_worked_on_at_the_same_time() {
    let desk = Desk::new();
    approve(&desk, 100, TEXT);
    approve(&desk, 101, "A poem about rain");
    let told = side_by_side(&desk, |talk| {
        assert_eq!(talk.going, [(1, TEXT.to_string())]);
        Said::Answer("Drip.".into())
    });
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(desk.turn(0)["reply"]["text"], "Bonjour");
    assert_eq!(desk.turn(1)["reply"]["text"], "Drip.");
}

// Use. A person corrects what is still being written: the correction needs that answer.
#[test]
fn a_free_message_can_wait_for_the_answer_it_corrects() {
    let desk = Desk::new();
    approve(&desk, 100, TEXT);
    approve(&desk, 101, "Make it longer");
    let told = side_by_side(&desk, |talk| match talk.going.first() {
        Some((seq, _)) => Said::Wait(*seq),
        None => Said::Answer("Bonjour, mes amis".into()),
    });
    let last = format!("{TEXT} > Bonjour > Make it longer");
    assert_eq!(told.len(), 3, "{told:?}");
    assert_eq!(told[2], last);
    assert_eq!(desk.turn(1)["reply"]["text"], "Bonjour, mes amis");
}

// Fault. Sandy was closed while a message waited for an earlier one. The consent was for that opening, so nothing leaves.
#[test]
fn a_waiting_free_message_does_not_leave_after_a_restart() {
    let mut desk = Desk::new();
    let (log, brain) = (seen(), Prepared::new([]));
    approve(&desk, 100, TEXT);
    approve(&desk, 101, "Make it longer");
    let store = &desk.workspace().store;
    let now = sandy_core::ports::UnixMillis(1);
    let first = store.take(&HashSet::new(), &HashMap::new(), now);
    let held = HashSet::from([first.unwrap().unwrap().id.clone()]);
    let second = store.take(&held, &HashMap::new(), now).unwrap().unwrap();
    store.claim_guest(&second).unwrap();
    store.wait_guest(&second, 1).unwrap().unwrap();
    assert_eq!(desk.turn(1)["work"]["state"], "pending");
    desk.reopen();
    pump(&desk, &brain, &log, free);
    assert!(log.lock().unwrap().is_empty());
    assert_eq!(desk.turn(1)["work"]["state"], "needs_review");
}
