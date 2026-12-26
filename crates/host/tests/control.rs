//! Pause, resume and stop, and workers that come late.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use desk::{Bench, Desk};
use prepared::{Prepared, say};
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};

fn state(desk: &Desk) -> Value {
    desk.turn(0)["work"]["state"].clone()
}

// Owner: the app and the program read the same examples of a control.
#[test]
fn control_exchange_fixtures_match() {
    let desk = Desk::new();
    desk.ask("Hello", &[]);
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/control-exchanges.json"
    ))
    .unwrap();
    let work = desk.turn(0)["work"]["workId"].clone();
    for (index, case) in cases.into_iter().enumerate() {
        match index {
            0 => desk.db().execute("UPDATE work SET state='running'", []),
            3 => desk.db().execute("UPDATE work SET state='finished'", []),
            _ => Ok(0),
        }
        .unwrap();
        let mut request = case["request"].clone();
        request["workId"] = work.clone();
        if request["expectedRevision"] == "revision" {
            request["expectedRevision"] = desk.turn(0)["work"]["revision"].clone();
        }
        let actual = desk.request(&request);
        let mut expected = case["reply"].clone();
        if expected["status"] == "ok" {
            expected["receipt"]["work"][0]["workId"] = work.clone();
            expected["receipt"]["applied"] = json!([work]);
            expected["receipt"]["change"] = actual["receipt"]["change"].clone();
        }
        assert_eq!(actual, expected, "{}", case["name"]);
    }
}

// Misuse: a yes to a question that nobody asked, and a switch for something that
// is not there. Neither is taken for done, and the work stays as it was.
#[test]
fn a_yes_that_nobody_asked_for_allows_nothing() {
    let desk = Desk::new();
    desk.ask("Hello", &[]);
    let before = desk.turns();
    let version = json!({"major":1,"minor":0});
    let yes = desk.request(&json!({"protocol":version,"operation":"AnswerQuestion","commandId":"yes","authorityGeneration":"1","questionId":"qst_1","expectedRevision":before[0]["work"]["revision"],"answer":"yes"}));
    assert_eq!(
        (&yes["status"], &yes["code"]),
        (&json!("refused"), &json!("unavailable"))
    );
    let on = desk.request(&json!({"protocol":version,"operation":"ControlSearch","authorityGeneration":"1","allow":true}));
    assert_eq!(
        (&on["status"], &on["code"]),
        (&json!("refused"), &json!("unsupported_operation"))
    );
    assert_eq!(desk.turns(), before);
}

// Use: the app sends Pause, loses the reply and sends it again, then asks what
// came of it.
#[test]
fn a_repeated_control_returns_the_first_receipt() {
    let mut desk = Desk::new();
    desk.ask("Hello", &[]);
    let work = desk.turn(0)["work"].clone();
    let pause = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"p","authorityGeneration":"1","workId":work["workId"],"expectedRevision":work["revision"],"control":"pause"});
    let first = desk.request(&pause);
    desk.reopen();
    assert_eq!(desk.request(&pause), first);
    let lookup = json!({"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":"p"});
    assert_eq!(desk.request(&lookup), first);
    assert_eq!(state(&desk), "paused");
}

// Fault: a control was tapped before the screen showed the newer state.
#[test]
fn a_stale_control_changes_nothing() {
    let desk = Desk::new();
    desk.ask("Hello", &[]);
    let work = desk.turn(0)["work"].clone();
    assert_eq!(desk.control(0, "pause")["status"], "ok");
    let resume = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"late","authorityGeneration":"1","workId":work["workId"],"expectedRevision":work["revision"],"control":"resume"});
    assert_eq!(desk.request(&resume)["code"], "conflict");
    assert_eq!(state(&desk), "paused");
}

// Use: a paused job stays paused over a restart and goes on when told.
#[test]
fn a_pause_survives_a_restart() {
    let mut desk = Desk::new();
    desk.ask("Hello", &[]);
    assert_eq!(desk.control(0, "pause")["status"], "ok");
    desk.reopen();
    run_until_idle(desk.workspace(), &Prepared::new([]), &Bench::default());
    assert_eq!(state(&desk), "paused");
    assert_eq!(desk.control(0, "resume")["status"], "ok");
    run_until_idle(
        desk.workspace(),
        &Prepared::new([say("Hi.")]),
        &Bench::default(),
    );
    assert_eq!(state(&desk), "finished");
}

// Fault: the person taps Stop in the moment the answer is stored.
#[test]
fn stop_and_completion_never_both_win() {
    for seed in 0..40 {
        let desk = Desk::new();
        desk.ask("Make it", &[]);
        let gate = std::sync::Barrier::new(2);
        let work = desk.turn(0)["work"].clone();
        let stop = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"race","authorityGeneration":"1","workId":work["workId"],"expectedRevision":work["revision"],"control":"stop"});
        let tools = Bench::default();
        let brain = Prepared::new([
            prepared::call("c", "write_file", json!({"name":"a.txt","text":"a"})),
            say("Done."),
        ]);
        let reply = std::thread::scope(|scope| {
            scope.spawn(|| {
                gate.wait();
                run_until_idle(desk.workspace(), &brain, &tools);
            });
            let control = scope.spawn(|| {
                gate.wait();
                std::thread::sleep(std::time::Duration::from_millis(seed));
                desk.request(&stop)
            });
            control.join().unwrap()
        });
        let turn = desk.turn(0);
        let files: i64 = desk
            .db()
            .query_row("SELECT count(*) FROM files", [], |r| r.get(0))
            .unwrap();
        match reply["receipt"]["work"][0]["state"].as_str().unwrap() {
            "finished" => assert_eq!((&turn["work"]["state"], files), (&json!("finished"), 1)),
            "stopped" => assert_eq!((&turn["work"]["state"], files), (&json!("stopped"), 0)),
            other => panic!("seed {seed}: {other}"),
        }
    }
}

// Fault: a newer program took the workspace over while this one still ran.
#[test]
fn a_replaced_program_does_no_work() {
    let desk = Desk::new();
    desk.ask("Hello", &[]);
    desk.db()
        .execute("UPDATE workspace SET ownership_generation=2", [])
        .unwrap();
    run_until_idle(desk.workspace(), &Prepared::new([]), &Bench::default());
    assert_eq!(state(&desk), "pending");
}

// Fault: the disk refuses the flush while the made file is stored.
#[test]
fn a_failed_flush_hands_nothing_over_and_is_tried_again() {
    let desk = Desk::new();
    desk.ask("Make it", &[]);
    let brain = Prepared::new([
        prepared::call("c", "write_file", json!({"name":"a.txt","text":"a"})),
        say("Done."),
    ]);
    desk.workspace().set_test_flush_failure(true);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert_eq!(desk.turn(0)["reply"], Value::Null);
    desk.workspace().set_test_flush_failure(false);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert_eq!(desk.turn(0)["reply"]["files"][0]["name"], "a.txt");
}
