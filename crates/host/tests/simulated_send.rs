//! The fake service sees only an attempt ID and an envelope digest.
use sandy_core::protocol::{Reply, decode_request};
use serde_json::{Value, json};

// Owner: the same previews, decisions and receipts are read in both apps.
#[test]
fn the_shared_send_examples_are_valid_exchanges() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/send-exchanges.json"
    ))
    .unwrap();
    for case in cases {
        let name = &case["name"];
        let mut request = case["request"].clone();
        assert!(
            decode_request(&serde_json::to_vec(&request).unwrap()).is_ok(),
            "{name}"
        );
        let reply: Reply = serde_json::from_value(case["reply"].clone()).unwrap();
        assert_eq!(
            serde_json::to_value(reply).unwrap(),
            case["reply"],
            "{name}"
        );
        if request["operation"] == "ReviseSend" {
            for (key, value) in [
                ("answer", json!("yes")),
                ("text", json!(" ")),
                ("cost", json!(1)),
                ("recipients", json!(["other@example.invalid"])),
            ] {
                let mut changed = request.clone();
                changed[key] = value;
                assert!(decode_request(&serde_json::to_vec(&changed).unwrap()).is_err());
            }
            request["operation"] = "AnswerQuestion".into();
            assert!(decode_request(&serde_json::to_vec(&request).unwrap()).is_err());
        }
    }
}

#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use desk::{Bench, Desk};
use prepared::{Prepared, call, say};
use sandy_host::agent::run_until_idle;
use std::sync::atomic::Ordering;

fn arguments() -> Value {
    json!({"recipients":["ayu@example.invalid","ari@example.invalid"], "text":"Wednesday at ten.", "attachments":[]})
}

fn offer(desk: &Desk, args: Value) -> Value {
    let n = desk.turns().len() - 1;
    run_until_idle(
        desk.workspace(),
        &Prepared::new([call("one", "simulate_send", args), say("No action.")]),
        &Bench::default(),
    );
    let turn = desk.turn(n);
    assert_eq!(turn["work"]["state"], "needs_permission", "{turn}");
    let q = turn["work"]["questions"][0].clone();
    assert_eq!(q["kind"], "send");
    q
}

fn finish(desk: &Desk) {
    run_until_idle(
        desk.workspace(),
        &Prepared::new([say("Simulation only.")]),
        &Bench::default(),
    );
}

fn revise(q: &Value) -> Value {
    json!({"protocol":{"major":1,"minor":0},"operation":"ReviseSend","commandId":"edit",
        "authorityGeneration":"1","questionId":q["questionId"],"expectedRevision":"1","text":"Thursday at ten."})
}

// Use U45: two screens, one edited preview, one submission of the approved text.
#[test]
fn yes_covers_only_the_new_preview() {
    let desk = Desk::new();
    desk.ask("Rehearse sending this note.", &[("meeting.txt", b"hello")]);
    let mut args = arguments();
    args["attachments"] = json!(["attached/meeting.txt"]);
    let q = offer(&desk, args);
    assert_eq!(q["account"], "sandy@example.invalid");
    assert_eq!(q["recipients"], arguments()["recipients"]);
    assert_eq!(q["attachments"][0]["name"], "meeting.txt");
    assert_eq!(q["attachments"][0]["size"], 5);
    assert_eq!(
        q["attachments"][0]["digest"],
        "sha256:2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
    );
    assert_eq!(q["cost"], 0);
    assert_eq!(q["mayHaveSent"], false);
    let late = desk.answer_to(0, 0, "yes");
    let changed = desk.request(&revise(&q));
    assert_eq!(changed["status"], "ok", "{changed}");
    assert_eq!(desk.request(&revise(&q)), changed);
    assert_eq!(desk.request(&late)["code"], "conflict");
    let updated = desk.turn(0)["work"]["questions"][0].clone();
    assert_ne!(updated["questionId"], q["questionId"]);
    assert_eq!(updated["text"], "Thursday at ten.");
    assert_eq!(updated["attachments"], q["attachments"]);
    let first = desk.answer_to(0, 0, "yes");
    let second = desk.answer_to(0, 0, "yes");
    let together = std::sync::Barrier::new(2);
    let (a, b) = std::thread::scope(|threads| {
        let a = threads.spawn(|| {
            together.wait();
            desk.request(&first)
        });
        together.wait();
        let b = desk.request(&second);
        (a.join().unwrap(), b)
    });
    let (winner, reply, refused) = if a["status"] == "ok" {
        (&first, a, b)
    } else {
        (&second, b, a)
    };
    assert_eq!(reply["status"], "ok", "{reply}");
    assert_eq!(refused["code"], "conflict", "{refused}");
    assert_eq!(desk.request(winner), reply);
    finish(&desk);
    let chat = desk.chat();
    let sent = chat["simulatedSends"].as_array().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["status"], "accepted", "{sent:?}");
    assert_eq!(sent[0]["questionId"], updated["questionId"]);
    assert_eq!(sent[0]["preview"]["text"], "Thursday at ten.");
    assert_eq!(sent[0]["preview"]["attachments"], updated["attachments"]);
    assert_eq!(desk.request(winner), reply);
}

// Misuse: knowing the ID cannot authorize a different actor, device or
// channel. A search permission cannot advance a waiting simulation either.
#[test]
fn only_a_current_session_with_the_right_grant_can_change_a_preview() {
    let desk = Desk::new();
    desk.ask("A rehearsal.", &[]);
    let preview = offer(&desk, arguments());
    assert_eq!(desk.search(true)["status"], "ok");
    let yes = desk.answer_to(0, 0, "yes");
    for change in ["actor", "device", "authority", "channel"] {
        let mut session = desk.workspace().local_session().unwrap();
        match change {
            "actor" => session.actor = "someone-else".into(),
            "device" => session.device_generation = "removed".into(),
            "authority" => session.authority_generation = "expired".into(),
            "channel" => session.grants.clear(),
            _ => unreachable!(),
        }
        for request in [&yes, &revise(&preview)] {
            let reply = desk
                .workspace()
                .submit(&session, &serde_json::to_vec(request).unwrap());
            assert_eq!(serde_json::to_value(reply).unwrap()["status"], "refused");
        }
    }
    assert_eq!(desk.turn(0)["work"]["questions"][0], preview);
    assert_eq!(desk.request(&yes)["status"], "ok");
    finish(&desk);
    assert_eq!(desk.chat()["simulatedSends"][0]["status"], "accepted");
}

// Use U34, U38: no, stop and a pause never become permission.
#[test]
fn refusal_and_cancellation_cancel_only_that_simulation() {
    for choice in ["no", "stop", "pause", "stop_before_yes"] {
        let mut desk = Desk::new();
        desk.ask("Simulate a message.", &[]);
        offer(&desk, arguments());
        let late = desk.answer_to(0, 0, "yes");
        if choice == "no" {
            assert_eq!(desk.answer(0, "no")["status"], "ok");
            finish(&desk);
        } else {
            if choice != "stop_before_yes" {
                assert_eq!(desk.answer(0, "yes")["status"], "ok");
            }
            let control = if choice == "pause" { "pause" } else { "stop" };
            assert_eq!(desk.control(0, control)["status"], "ok");
            if choice == "pause" {
                assert_eq!(desk.control(0, "resume")["status"], "ok");
                finish(&desk);
            }
        }
        assert_eq!(desk.request(&late)["code"], "conflict");
        desk.reopen();
        let status = if choice == "no" {
            "declined"
        } else {
            "canceled"
        };
        assert_eq!(
            desk.chat()["simulatedSends"][0]["status"],
            status,
            "{choice}"
        );
        let count: i64 = desk
            .db()
            .query_row(
                "SELECT COUNT(*) FROM calls WHERE kind='send' AND begun IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }
}

// Fault U04: a stale answer or a queue that waited too long cannot dispatch.
#[test]
fn check_expiry_before_yes_and_again_before_the_claim() {
    for before in [true, false] {
        let desk = Desk::new();
        desk.ask("Simulate a message.", &[]);
        let q = offer(&desk, arguments());
        let expires = q["expiresAt"].as_u64().unwrap();
        if !before {
            assert_eq!(desk.answer(0, "yes")["status"], "ok");
        }
        desk.clock.0.store(expires, Ordering::SeqCst);
        if before {
            assert_eq!(desk.answer(0, "yes")["code"], "expired");
            assert_eq!(desk.answer(0, "no")["status"], "ok");
        }
        finish(&desk);
        assert_eq!(
            desk.chat()["simulatedSends"][0]["status"],
            if before { "declined" } else { "canceled" }
        );
    }
}

// Misuse: an ordinary address, sneaked-in cost, invisible text and arbitrary
// paths have no place in a free, fictional rehearsal.
#[test]
fn only_the_fixed_simulation_is_available() {
    for (key, value) in [
        ("recipients", json!(["ayu@example.org"])),
        (
            "recipients",
            json!(["ayu@example.invalid", "ayu@example.invalid"]),
        ),
        ("text", json!("abc\u{202e}xyz")),
        ("cost", json!(100)),
        ("account", json!("another@example.invalid")),
        ("attachments", json!(["../meeting.txt"])),
    ] {
        let desk = Desk::new();
        desk.ask("Try it.", &[]);
        let mut args = arguments();
        args[key] = value;
        let bench = Bench::default();
        let brain = Prepared::new([call("a", "simulate_send", args), say("No action.")]);
        run_until_idle(desk.workspace(), &brain, &bench);
        assert_eq!(desk.turn(0)["work"]["state"], "finished");
        assert!(desk.chat()["simulatedSends"].is_null());
        assert!(bench.ran().is_empty());
    }
}

use sandy_core::ports::IdSource;
use sandy_host::workspace::{Workspace, open_workspace_with_hook};
use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicU64;

#[derive(Default)]
struct Ids(AtomicU64);
impl IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        Ok(format!(
            "{prefix}simulation_{}_{}",
            std::process::id(),
            self.0.fetch_add(1, Ordering::SeqCst)
        ))
    }
}

fn chat(workspace: &Workspace) -> Value {
    serde_json::to_value(workspace.query(
        &workspace.local_session().unwrap(),
        sandy_core::protocol::Query::GetChat {
            channel_id: "general".into(),
        },
    ))
    .unwrap()["chat"]
        .clone()
}

fn watch(root: &Path, phase: &str) -> usize {
    let mut process = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_cut_at_each_boundary_does_not_duplicate_the_simulation",
            "--nocapture",
        ])
        .env("SANDY_M4_CHILD_ROOT", root)
        .env("SANDY_M4_CHILD_PHASE", phase)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut count = 0;
    let mut cut = false;
    // Keep the blocked child alive until the OS actually delivers the kill.
    let input = process.stdin.take().unwrap();
    for line in std::io::BufReader::new(process.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        if line.contains("FAKE_RECEIVED") {
            count += 1;
        }
        if line.contains("KILL_ME_HERE") {
            process.kill().unwrap();
            cut = true;
            break;
        }
    }
    let status = process.wait().unwrap();
    drop(input);
    if matches!(phase, "resume" | "another") {
        assert!(status.success(), "{phase}");
    } else {
        assert!(cut && !status.success(), "{phase}");
    }
    count
}

// Fault U04: kill the actual host process as it crosses each boundary. Count
// only in the parent, including the fresh process after the interruption.
#[test]
fn a_cut_at_each_boundary_does_not_duplicate_the_simulation() {
    if let Ok(root) = std::env::var("SANDY_M4_CHILD_ROOT") {
        let phase = std::env::var("SANDY_M4_CHILD_PHASE").unwrap();
        let expire = phase == "simulation_canceled_saved";
        let cut = if expire {
            "simulation_receipt_saved".into()
        } else {
            phase.clone()
        };
        let clock = desk::TestClock(std::sync::Arc::new(AtomicU64::new(1_000_000)));
        let ws =
            open_workspace_with_hook(Path::new(&root), clock.clone(), Ids::default(), move |at| {
                if expire && at == "simulation_before_handoff" {
                    clock.0.store(2_000_000, Ordering::SeqCst);
                }
                if at == "simulator_received" {
                    println!("FAKE_RECEIVED");
                    std::io::stdout().flush().unwrap();
                }
                if at == cut {
                    println!("KILL_ME_HERE");
                    std::io::stdout().flush().unwrap();
                    std::io::stdin().read_exact(&mut [0]).unwrap();
                }
            })
            .unwrap();
        if phase == "resume" {
            use sandy_core::agent::{Entry, Outcome};
            let brain = Prepared::new([say("No action.")]);
            run_until_idle(&ws, &brain, &Bench::default());
            let status = chat(&ws)["simulatedSends"][0]["status"].clone();
            let shown = brain.shown.lock().unwrap();
            if status == "accepted" {
                assert!(
                    shown.iter().flatten().any(|entry| matches!(entry,
                    Entry::Outcome { outcome: Outcome::Done { text, .. }, .. }
                    if text.contains("simulator accepted"))),
                    "{shown:?}"
                );
            } else if status == "canceled" {
                assert!(
                    shown.iter().flatten().any(|entry| matches!(entry,
                    Entry::Outcome { outcome: Outcome::Refused(text), .. }
                    if text.contains("simulation was canceled"))),
                    "{shown:?}"
                );
            }
            return;
        }
        let n = usize::from(phase == "another");
        if n == 1 {
            let reply = desk::exchange(&ws, &desk::message(2, "Another rehearsal.", &[]));
            assert_eq!(reply["status"], "ok");
        }
        let mut draft = arguments();
        if n == 1 {
            draft["recipients"] = json!(["ari@example.invalid", "ina@example.invalid"]);
            draft["text"] = "Another date.".into();
        }
        run_until_idle(
            &ws,
            &Prepared::new([call("test", "simulate_send", draft)]),
            &Bench::default(),
        );
        let work = chat(&ws)["turns"][n]["work"].clone();
        let q = &work["questions"][0];
        assert_eq!(q["kind"], "send");
        let uncertain = chat(&ws)["simulatedSends"][0]["status"] == "uncertain";
        assert_eq!(q["mayHaveSent"], uncertain);
        let reply = desk::exchange(
            &ws,
            &json!({"protocol":{"major":1,"minor":0},"operation":"AnswerQuestion",
            "commandId":format!("answer{n}"),"authorityGeneration":"1","questionId":q["questionId"],
            "expectedRevision":work["revision"],"answer":"yes"}),
        );
        assert_eq!(reply["status"], "ok", "{reply}");
        run_until_idle(&ws, &Prepared::new([say("Simulation.")]), &Bench::default());
        assert_eq!(phase, "another");
        assert_eq!(
            chat(&ws)["simulatedSends"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["status"],
            "accepted"
        );
        return;
    }

    for (point, submissions, status) in [
        ("simulation_asked", 0, "waiting"),
        ("after_answer", 0, "canceled"),
        ("simulation_begun", 0, "uncertain"),
        ("simulation_before_handoff", 0, "uncertain"),
        ("simulator_received", 1, "uncertain"),
        ("simulation_before_receipt", 1, "uncertain"),
        ("simulation_canceled_saved", 0, "canceled"),
        ("simulation_receipt_saved", 1, "accepted"),
        ("after_outcome", 1, "accepted"),
    ] {
        let mut desk = Desk::new();
        desk.ask("Simulate sending the minutes.", &[]);
        desk.close();
        assert_eq!(watch(&desk.root(), point), submissions, "{point}");
        assert_eq!(watch(&desk.root(), "resume"), 0, "{point}");
        desk.reopen();
        if status == "waiting" {
            assert_eq!(desk.turn(0)["work"]["state"], "needs_permission");
        } else {
            assert_eq!(
                desk.chat()["simulatedSends"][0]["status"],
                status,
                "{point}"
            );
        }
        desk.close();
        assert_eq!(watch(&desk.root(), "another"), 1, "{point}");
    }
}

fn new_simulation(ws: &Workspace) -> Value {
    let session = ws.local_session().unwrap();
    let mut ask = desk::message(55, "One more rehearsal.", &[]);
    ask["authorityGeneration"] = json!(session.authority_generation);
    let reply =
        serde_json::to_value(ws.submit(&session, &serde_json::to_vec(&ask).unwrap())).unwrap();
    assert_eq!(reply["status"], "ok", "{reply}");
    run_until_idle(
        ws,
        &Prepared::new([call("try_again", "simulate_send", arguments())]),
        &Bench::default(),
    );
    chat(ws)["turns"].as_array().unwrap().last().unwrap()["work"]["questions"][0].clone()
}

// Fault U04: deletion removes the words and status, not the need to warn
// about an unconfirmed handoff. An older backup must retain only the warning.
#[test]
fn forgetting_an_uncertain_request_keeps_the_next_preview_honest() {
    for restore in [false, true] {
        let elsewhere = tempfile::tempdir().unwrap();
        let old = elsewhere.path().join("old");
        let live = elsewhere.path().join("live");
        let mut desk = Desk::new();
        sandy_host::backup::copy(&desk.root(), &old, false).unwrap();
        desk.ask("Rehearse.", &[]);
        desk.close();
        assert_eq!(watch(&desk.root(), "simulator_received"), 1);
        assert_eq!(watch(&desk.root(), "resume"), 0);
        desk.reopen();
        assert_eq!(desk.chat()["simulatedSends"][0]["status"], "uncertain");
        let remove = json!({"protocol":{"major":1,"minor":0},"operation":"ForgetRequest",
            "channelId":"general","authorityGeneration":"1","messageId":desk.turn(0)["messageId"]});
        assert_eq!(desk.request(&remove)["status"], "ok");
        desk.close();
        if restore {
            sandy_host::restore::restore(&desk.root(), &old, Some(&live)).unwrap();
        }
        desk.reopen();
        let view = chat(desk.workspace());
        assert!(view["simulatedSends"].is_null(), "{view}");
        assert!(!view.to_string().contains("Wednesday"));
        assert_eq!(
            new_simulation(desk.workspace())["mayHaveSent"],
            true,
            "restore={restore}"
        );
    }
}

// Use U07: removing the earlier words redacts the card. It does not turn
// verified acceptance into lost proof of a dispatch.
#[test]
fn forgetting_the_source_of_a_known_receipt_does_not_warn_for_unrelated_messages() {
    let mut desk = Desk::new();
    desk.ask("Wednesday at ten.", &[]);
    finish(&desk);
    desk.ask("Rehearse.", &[]);
    offer(&desk, arguments());
    assert_eq!(desk.answer(1, "yes")["status"], "ok");
    finish(&desk);
    let remove = json!({"protocol":{"major":1,"minor":0},"operation":"ForgetRequest",
        "channelId":"general","authorityGeneration":"1","messageId":desk.turn(0)["messageId"]});
    assert_eq!(desk.request(&remove)["status"], "ok");
    desk.reopen();
    assert_eq!(new_simulation(desk.workspace())["mayHaveSent"], false);
}

// Fault U04: a second question already visible when the first receipt was
// lost must be replaced. Only an answer to the new warning can count.
#[test]
fn a_waiting_preview_is_refreshed_after_another_handoff_loses_its_receipt() {
    let mut desk = Desk::new();
    desk.ask("Rehearse.", &[]);
    offer(&desk, arguments());
    desk.ask("Another rehearsal.", &[]);
    let second = offer(&desk, arguments());
    assert_eq!(second["mayHaveSent"], false);
    let stale = desk.answer_to(1, 0, "yes");
    desk.close();
    assert_eq!(watch(&desk.root(), "simulator_received"), 1);
    assert_eq!(watch(&desk.root(), "resume"), 0);
    desk.reopen();
    let fresh = desk.turn(1)["work"]["questions"][0].clone();
    assert_ne!(second["questionId"], fresh["questionId"]);
    assert_eq!(fresh["mayHaveSent"], true);
    assert_eq!(desk.request(&stale)["code"], "conflict");
    assert_eq!(desk.answer(1, "yes")["status"], "ok");
    finish(&desk);
    assert_eq!(desk.chat()["simulatedSends"][1]["status"], "accepted");
}

// Use U18: upgrading a workspace restored before simulations existed needs
// its first empty history, even though its authority generation has moved.
#[test]
fn a_pre_simulation_workspace_can_upgrade_after_restore() {
    let mut desk = Desk::new();
    downgrade_to_schema_13(&mut desk);
    desk.reopen();
    assert!(chat(desk.workspace())["sendHeld"].is_null());
    assert_eq!(new_simulation(desk.workspace())["kind"], "send");
}

/// Leave the live database as it was before simulations existed.
fn downgrade_to_schema_13(desk: &mut Desk) {
    desk.close();
    // A later one asks more kinds of questions.
    let asked = include_str!("../src/store/migrations/005-internet.sql");
    let from = asked.find("CREATE TABLE questions").unwrap();
    let to = from + asked[from..].find(';').unwrap();
    let asked = format!("DROP TABLE questions; {};", &asked[from..to]);
    desk.db().execute_batch(&asked).unwrap();
    desk.db()
        .execute_batch(
            "DROP TABLE IF EXISTS reviews;
         DROP TABLE IF EXISTS review_setting;
         DELETE FROM schema_migrations WHERE version>=14;
         DROP TABLE IF EXISTS tool_setups;
         DROP TABLE IF EXISTS guest_sends;
         DROP TABLE IF EXISTS memory;
         DROP TABLE IF EXISTS remembered;
         DROP TABLE IF EXISTS skills;
         DROP TABLE IF EXISTS plugins;
         ALTER TABLE work DROP COLUMN waits_for;
         ALTER TABLE messages DROP COLUMN research;
         DROP TABLE simulated_sends;
         DROP TABLE send_checkpoint;
         DROP TABLE IF EXISTS simulation_warnings;
         UPDATE workspace SET authority_generation='847285';",
        )
        .unwrap();
    std::fs::remove_file(desk.root().join("simulation-history")).unwrap();
}

// Use U18: restore a backup before the new host first opens either chat.
#[test]
fn restoring_over_a_live_pre_simulation_workspace_is_not_held() {
    let elsewhere = tempfile::tempdir().unwrap();
    let old = elsewhere.path().join("before");
    let mut desk = Desk::new();
    downgrade_to_schema_13(&mut desk);
    sandy_host::backup::copy(&desk.root(), &old, false).unwrap();
    let restored = sandy_host::restore::restore(&desk.root(), &old, None).unwrap();
    assert_eq!(restored.info.messages, 0);
    desk.reopen();
    let ws = desk.workspace();
    assert!(chat(ws)["sendHeld"].is_null());
    let question = new_simulation(ws);
    assert_eq!(question["kind"], "send");
    // The restored workspace has a new authority generation, so answer with
    // a fresh session instead of the desk helpers, which assume generation 1.
    let session = ws.local_session().unwrap();
    let work = chat(ws)["turns"].as_array().unwrap().last().unwrap()["work"].clone();
    let answer = json!({"protocol":{"major":1,"minor":0},"operation":"AnswerQuestion",
        "commandId":"answer-restored","authorityGeneration":session.authority_generation,
        "questionId":question["questionId"],"expectedRevision":work["revision"],"answer":"yes"});
    let reply =
        serde_json::to_value(ws.submit(&session, &serde_json::to_vec(&answer).unwrap())).unwrap();
    assert_eq!(reply["status"], "ok", "{reply}");
    finish(&desk);
    let view = chat(desk.workspace());
    assert_eq!(view["simulatedSends"][0]["status"], "accepted", "{view}");
    assert!(view["sendHeld"].is_null(), "{view}");
}

// Fault U18: restore must hold sends when a chat that has them lost its
// history, or when any chat has a history that cannot be read.
#[test]
fn restoring_over_a_missing_or_invalid_history_stays_held() {
    use std::os::unix::fs::PermissionsExt;
    for (before_sends, damage) in [(false, None), (false, Some("{")), (true, Some("{"))] {
        let elsewhere = tempfile::tempdir().unwrap();
        let old = elsewhere.path().join("before");
        let mut desk = Desk::new();
        if before_sends {
            downgrade_to_schema_13(&mut desk);
        } else {
            desk.close();
        }
        sandy_host::backup::copy(&desk.root(), &old, false).unwrap();
        let record = desk.root().join("simulation-history");
        if let Some(text) = damage {
            // Private, so that only the contents are wrong.
            std::fs::write(&record, text).unwrap();
            std::fs::set_permissions(&record, std::fs::Permissions::from_mode(0o600)).unwrap();
        } else {
            std::fs::remove_file(&record).unwrap();
        }
        sandy_host::restore::restore(&desk.root(), &old, None).unwrap();
        // Opening an unheld chat would replace a missing record and allow
        // sends, so only a hold made by the restore itself can pass.
        let _ = std::fs::remove_file(&record);
        for _ in 0..2 {
            desk.reopen();
            assert_eq!(
                chat(desk.workspace())["sendHeld"],
                true,
                "before sends: {before_sends}, damage: {damage:?}"
            );
        }
    }
}

// Fault U18: a replacement chat, another computer and a missing end of the
// history must not approve a repetition or make a missing receipt a success.
#[test]
fn a_backup_before_a_submission_has_no_authority_to_repeat_it() {
    let elsewhere = tempfile::tempdir().unwrap();
    let old = elsewhere.path().join("before");
    let live = elsewhere.path().join("live");
    let mut desk = Desk::new();
    let record = desk.root().join("simulation-history");
    let earlier = std::fs::read(&record).unwrap();
    sandy_host::backup::copy(&desk.root(), &old, false).unwrap();
    desk.ask("Please rehearse.", &[]);
    offer(&desk, arguments());
    let mut first = desk.answer_to(0, 0, "yes");
    first["commandId"] = "answer0".into();
    desk.close();
    assert_eq!(watch(&desk.root(), "after_outcome"), 1);
    assert_eq!(watch(&desk.root(), "resume"), 0);
    desk.reopen();
    assert_eq!(desk.chat()["simulatedSends"][0]["status"], "accepted");
    desk.close();
    let independent = std::fs::read_to_string(&record).unwrap();
    for words in ["@example.invalid", "Wednesday", "Please rehearse."] {
        assert!(!independent.contains(words));
    }
    let restored = sandy_host::restore::restore(&desk.root(), &old, Some(&live)).unwrap();
    assert_eq!(restored.info.messages, 0);
    assert_eq!(watch(&desk.root(), "resume"), 0);
    desk.reopen();
    let view = chat(desk.workspace());
    assert_eq!(view["simulatedSends"][0]["status"], "uncertain", "{view}");
    assert!(view["simulatedSends"][0]["preview"].is_null());
    assert!(view["simulatedSends"][0]["messageId"].is_null());
    assert!(view["sendHeld"].is_null());
    assert_eq!(desk.request(&first)["status"], "refused");
    finish(&desk);
    desk.close();
    std::fs::write(record, earlier).unwrap();
    desk.reopen();
    assert_eq!(chat(desk.workspace())["sendHeld"], true);

    let other = elsewhere.path().join("other");
    sandy_host::restore::restore(&other, &live, None).unwrap();
    let workspace = Desk::at(&other);
    let view = chat(&workspace);
    assert_eq!(view["sendHeld"], true);
    assert_eq!(view["simulatedSends"][0]["status"], "uncertain");
}

// Fault U18: the backup remembers an unanswered preview. The local record
// shows a handoff for the revised message, but cannot reconstruct its words.
#[test]
fn restoring_before_an_edit_shows_only_the_attempt_that_may_have_happened() {
    let elsewhere = tempfile::tempdir().unwrap();
    let old = elsewhere.path().join("before");
    let live = elsewhere.path().join("live");
    let mut desk = Desk::new();
    desk.ask("Please rehearse.", &[]);
    let q = offer(&desk, arguments());
    let message = desk.turn(0)["messageId"].clone();
    sandy_host::backup::copy(&desk.root(), &old, false).unwrap();
    assert_eq!(desk.request(&revise(&q))["status"], "ok");
    let question = desk.turn(0)["work"]["questions"][0]["questionId"].clone();
    assert_ne!(question, q["questionId"]);
    assert_eq!(desk.answer(0, "yes")["status"], "ok");
    finish(&desk);
    desk.close();
    sandy_host::restore::restore(&desk.root(), &old, Some(&live)).unwrap();
    desk.reopen();
    let view = chat(desk.workspace());
    let sends = view["simulatedSends"].as_array().unwrap();
    assert_eq!(sends.len(), 1, "{sends:?}");
    assert_eq!(sends[0]["status"], "uncertain");
    assert_eq!(sends[0]["questionId"], question);
    assert_eq!(sends[0]["messageId"], message);
    assert!(sends[0]["preview"].is_null());
    assert_eq!(view["turns"][0]["work"]["state"], "paused");
    assert!(
        view["turns"][0]["work"]["questions"]
            .as_array()
            .is_none_or(Vec::is_empty)
    );
}

// Fault U18: the independent record from a different workspace cannot
// certify an otherwise valid receipt or allow another submission.
#[test]
fn a_foreign_history_holds_simulations_and_keeps_the_chat() {
    let mut desk = Desk::new();
    desk.ask("Rehearse.", &[]);
    offer(&desk, arguments());
    assert_eq!(desk.answer(0, "yes")["status"], "ok");
    finish(&desk);
    desk.close();
    let other = Desk::new();
    std::fs::copy(
        other.root().join("simulation-history"),
        desk.root().join("simulation-history"),
    )
    .unwrap();
    desk.reopen();
    let view = desk.chat();
    assert_eq!(view["sendHeld"], true);
    assert_eq!(view["simulatedSends"][0]["status"], "uncertain");
    assert_eq!(view["turns"][0]["parts"][0]["text"], "Rehearse.");
    desk.ask("Try again.", &[]);
    let bench = Bench::default();
    run_until_idle(
        desk.workspace(),
        &Prepared::new([
            call("attempt", "simulate_send", arguments()),
            say("Draft only."),
        ]),
        &bench,
    );
    assert!(bench.ran().is_empty());
    assert_eq!(desk.turn(1)["work"]["state"], "finished");
    assert_eq!(desk.chat()["simulatedSends"].as_array().unwrap().len(), 1);
}

// Fault U18: a backup predating a missing record cannot lower the last
// dispatch number we know about from this computer.
#[test]
fn restoring_an_older_backup_cannot_hide_a_gap() {
    let elsewhere = tempfile::tempdir().unwrap();
    let old = elsewhere.path().join("before");
    let live = elsewhere.path().join("live");
    let mut desk = Desk::new();
    let record = desk.root().join("simulation-history");
    let earlier = std::fs::read(&record).unwrap();
    sandy_host::backup::copy(&desk.root(), &old, false).unwrap();
    desk.ask("Please rehearse.", &[]);
    offer(&desk, arguments());
    assert_eq!(desk.answer(0, "yes")["status"], "ok");
    finish(&desk);
    desk.close();
    std::fs::write(record, earlier).unwrap();
    sandy_host::restore::restore(&desk.root(), &old, Some(&live)).unwrap();
    desk.reopen();
    assert_eq!(chat(desk.workspace())["sendHeld"], true);
}

// Fault U04: changing either side of the preview or losing the underlying
// file invalidates even an approval already consumed by the queue.
#[test]
fn changed_content_and_revoked_access_invalidate_a_queued_yes() {
    for what in ["words", "call", "recipient", "cost", "authority", "file"] {
        let desk = Desk::new();
        desk.ask("Simulate a note.", &[("meeting.txt", b"hello")]);
        let mut args = arguments();
        args["attachments"] = json!(["attached/meeting.txt"]);
        let q = offer(&desk, args);
        assert_eq!(desk.answer(0, "yes")["status"], "ok");
        let sql = match what {
            "words" => "UPDATE simulated_sends SET shown=json_set(shown,'$.text','Other words')",
            "call" => {
                "UPDATE calls SET arguments=json_set(arguments,'$.text','Other words') WHERE kind='send'"
            }
            "recipient" => {
                "UPDATE simulated_sends SET shown=json_set(shown,'$.recipients[0]','someone@example.invalid')"
            }
            "cost" => "UPDATE simulated_sends SET shown=json_set(shown,'$.cost',1)",
            "authority" => "UPDATE workspace SET authority_generation='2'",
            "file" => {
                let digest = q["attachments"][0]["digest"]
                    .as_str()
                    .unwrap()
                    .strip_prefix("sha256:")
                    .unwrap();
                std::fs::remove_file(desk.root().join("files/objects").join(digest)).unwrap();
                ""
            }
            _ => unreachable!(),
        };
        desk.db().execute_batch(sql).unwrap();
        finish(&desk);
        let view = chat(desk.workspace());
        assert_eq!(
            view["simulatedSends"][0]["status"], "canceled",
            "{what}: {view}"
        );
        let count: i64 = desk
            .db()
            .query_row(
                "SELECT count(*) FROM calls WHERE kind='send' AND begun IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0, "{what}");
    }
}

// Fault U04: last-minute loss of permission, a shared file or the durable
// record is caught after the claim and before the actual handoff.
#[test]
fn the_last_check_can_still_prevent_a_handoff() {
    for what in ["authority", "attachment", "history"] {
        let mut desk = Desk::new();
        desk.ask("Rehearse.", &[("meeting.txt", b"hello")]);
        let mut args = arguments();
        args["attachments"] = json!(["attached/meeting.txt"]);
        let q = offer(&desk, args);
        let yes = desk.answer_to(0, 0, "yes");
        let root = desk.root();
        let object = root.join("files/objects").join(
            q["attachments"][0]["digest"]
                .as_str()
                .unwrap()
                .strip_prefix("sha256:")
                .unwrap(),
        );
        desk.close();
        let ws = open_workspace_with_hook(
            &desk.root(),
            desk.clock.clone(),
            Ids::default(),
            move |at| {
                assert_ne!(at, "simulator_received", "{what}");
                if at == "simulation_before_handoff" {
                    match what {
                        "authority" => rusqlite::Connection::open(root.join("state/workspace.db"))
                            .unwrap()
                            .execute_batch("UPDATE workspace SET authority_generation='2'")
                            .unwrap(),
                        "attachment" => std::fs::remove_file(&object).unwrap(),
                        "history" => std::fs::remove_file(root.join("simulation-history")).unwrap(),
                        _ => unreachable!(),
                    }
                }
            },
        )
        .unwrap();
        assert_eq!(desk::exchange(&ws, &yes)["status"], "ok");
        run_until_idle(&ws, &Prepared::new([say("Canceled.")]), &Bench::default());
        let view = chat(&ws);
        assert_eq!(view["simulatedSends"][0]["status"], "canceled", "{what}");
        assert_eq!(view["sendHeld"] == true, what == "history");
    }
}

// Fault U04: stop still matters just before the simulator receives a request.
// Once the handoff happened its receipt still belongs to the original attempt.
#[test]
fn stop_at_the_handoff_cancels_only_before_receipt() {
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;
    let limit = Duration::from_secs(30);
    for (phase, count, status) in [
        ("simulation_begun", 0, "canceled"),
        ("simulation_before_handoff", 0, "canceled"),
        ("simulation_before_receipt", 1, "accepted"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("workspace");
        let (arrive, phase_reached) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        let wait = Mutex::new(wait);
        let received = Arc::new(AtomicU64::new(0));
        let observed = received.clone();
        let ws = open_workspace_with_hook(
            &root,
            desk::TestClock(Default::default()),
            Ids::default(),
            move |at| {
                if at == "simulator_received" {
                    observed.fetch_add(1, Ordering::SeqCst);
                }
                if at == phase {
                    arrive.send(()).unwrap();
                    wait.lock().unwrap().recv_timeout(limit).unwrap();
                }
            },
        )
        .unwrap();
        desk::exchange(&ws, &desk::message(1, "A rehearsal.", &[]));
        run_until_idle(
            &ws,
            &Prepared::new([call("test", "simulate_send", arguments())]),
            &Bench::default(),
        );
        let work = chat(&ws)["turns"][0]["work"].clone();
        let q = &work["questions"][0];
        let yes = json!({"protocol":{"major":1,"minor":0},"operation":"AnswerQuestion",
            "commandId":"answer","authorityGeneration":"1","questionId":q["questionId"],"expectedRevision":work["revision"],"answer":"yes"});
        assert_eq!(desk::exchange(&ws, &yes)["status"], "ok");
        std::thread::scope(|scope| {
            scope.spawn(|| run_until_idle(&ws, &Prepared::new([]), &Bench::default()));
            phase_reached.recv_timeout(limit).unwrap();
            let stop = desk::exchange(
                &ws,
                &json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork",
                "commandId":"stop","authorityGeneration":"1","workId":work["workId"],"expectedRevision":work["revision"],"control":"stop"}),
            );
            release.send(()).unwrap();
            assert_eq!(stop["status"], "ok", "{stop}");
        });
        assert_eq!(received.load(Ordering::SeqCst), count);
        assert_eq!(chat(&ws)["turns"][0]["work"]["state"], "stopped");
        assert_eq!(chat(&ws)["simulatedSends"][0]["status"], status);
    }
}

// Use U07: deleting an earlier source must redact the later simulation too.
// Without the preview no app may show a verified acceptance.
#[test]
fn forgetting_a_source_redacts_later_previews_and_forgetting_the_message_removes_the_status() {
    let mut desk = Desk::new();
    desk.ask("Wednesday at ten.", &[]);
    finish(&desk);
    desk.ask("Simulate sending it.", &[]);
    offer(&desk, arguments());
    assert_eq!(desk.answer(1, "yes")["status"], "ok");
    finish(&desk);
    assert_eq!(desk.chat()["simulatedSends"][0]["status"], "accepted");
    for i in 0..2 {
        let remove = json!({"protocol":{"major":1,"minor":0},"operation":"ForgetRequest",
            "channelId":"general","authorityGeneration":"1","messageId":desk.turn(0)["messageId"]});
        assert_eq!(desk.request(&remove)["status"], "ok");
        desk.reopen();
        let view = desk.chat();
        assert!(!view.to_string().contains("Wednesday"));
        if i == 0 {
            assert!(view["simulatedSends"][0]["preview"].is_null());
            assert_eq!(view["simulatedSends"][0]["status"], "uncertain");
        } else {
            assert!(view["simulatedSends"].is_null(), "{view}");
        }
    }
}
