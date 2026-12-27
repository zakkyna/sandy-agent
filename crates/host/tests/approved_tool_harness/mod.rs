//! Synthetic test data only. No commands, downloads, real review or real packages.
use crate::{desk, prepared};

use crate::agent::run_until_idle;
use crate::capability::{Data, Probe, Review, Source, hash};
use desk::{Bench, Desk};
use prepared::{Prepared, call, say};
use sandy_core::agent::{Brain, Entry, Step, ToolSpec, Trouble};
use sandy_core::policy::capability::Package;
use sandy_core::ports::{Cancellation, IdSource, Session};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const PACKAGE: &[u8] = b"synthetic data only";
const NOW: u64 = 1_900_000_000_000;

fn fixture() -> Value {
    let cases: Value = serde_json::from_str(include_str!(
        "../../../../protocol/fixtures/tool-exchanges.json"
    ))
    .unwrap();
    cases[0]["reply"]["chat"]["turns"][0]["work"]["questions"][0].clone()
}

struct Synthetic {
    reviews: Vec<Review>,
    obtained: usize,
    probes: usize,
    received: Vec<Vec<Vec<u8>>>,
    fault: &'static str,
}

#[derive(Clone)]
struct TestSource(Arc<Mutex<Synthetic>>);

impl TestSource {
    fn new() -> Self {
        let package: Package = serde_json::from_value(fixture()).unwrap();
        let mut review = Review {
            prepared_by: "synthetic-a".into(),
            checked_by: "synthetic-b".into(),
            checked_manifest: String::new(),
            report_id: "test-only".into(),
            isolation_profile: "synthetic".into(),
            sample_digest: hash(b"sample"),
            valid_until: NOW + 1_000_000,
            withdrawn: false,
            package,
        };
        review.checked_manifest = review.manifest().unwrap();
        Self(Arc::new(Mutex::new(Synthetic {
            reviews: vec![review],
            obtained: 0,
            probes: 0,
            received: vec![],
            fault: "",
        })))
    }
    fn connect(&self, desk: &mut Desk) {
        desk.workspace.as_mut().unwrap().store.tool_source = Some(Box::new(self.clone()));
    }
    fn check(&self, obtained: usize, probes: usize, received: &[&[&[u8]]]) {
        let state = self.0.lock().unwrap();
        assert_eq!((state.obtained, state.probes), (obtained, probes));
        assert_eq!(state.received, received);
    }
}

impl Source for TestSource {
    fn reviews(&self) -> Vec<Review> {
        self.0.lock().unwrap().reviews.clone()
    }
    fn obtain(&self, package: &Package) -> Option<Vec<u8>> {
        let mut state = self.0.lock().unwrap();
        assert_eq!(*package, state.reviews[0].package);
        state.obtained += 1;
        match state.fault {
            "missing" => None,
            "changed" => Some(b"synthetic data onlX".into()),
            _ => Some(PACKAGE.into()),
        }
    }
    fn probe(&self, bytes: &[u8], sample: &[u8]) -> Option<Probe> {
        assert_eq!(bytes, PACKAGE);
        assert_eq!(sample, b"sample");
        let mut state = self.0.lock().unwrap();
        state.probes += 1;
        let fault = state.fault;
        (fault != "no proof").then(|| Probe {
            profile: if fault == "wrong profile" {
                "other"
            } else {
                "synthetic"
            }
            .into(),
            package: hash(bytes),
            only_selected: fault != "broad",
            no_network: fault != "network",
            no_children: fault != "children",
            sample_digest: if fault == "sample" {
                hash(b"different")
            } else {
                hash(sample)
            },
        })
    }
    fn apply(&self, bytes: &[u8], inputs: &[Data]) -> Option<Data> {
        assert_eq!(bytes, PACKAGE);
        let mut state = self.0.lock().unwrap();
        state
            .received
            .push(inputs.iter().map(|d| d.bytes.clone()).collect());
        Some(Data {
            media_type: if state.fault == "wrong type" {
                "other/type".into()
            } else {
                "text/plain".into()
            },
            bytes: match state.fault {
                "damaged" => b"damaged".into(),
                "empty" => vec![],
                _ => inputs.first()?.bytes.clone(),
            },
        })
    }
}

fn workspace() -> (Desk, TestSource) {
    let mut desk = Desk::new();
    desk.clock.0.store(NOW, Ordering::SeqCst);
    let source = TestSource::new();
    source.connect(&mut desk);
    (desk, source)
}

fn args() -> Value {
    json!({"capability":"sample-format","files":["attached/notes.txt"],"output":"draft.txt"})
}

fn run(desk: &Desk, brain: &Prepared) {
    let bench = Bench::default();
    run_until_idle(desk.workspace(), brain, &bench);
    assert!(
        bench.ran().is_empty(),
        "must never enter the program runner"
    );
}

fn ask(desk: &Desk, request: Value) {
    desk.ask("Make a new copy of my notes.", &[("notes.txt", b"hello")]);
    run(
        desk,
        &Prepared::new([
            call("one", "run_program", request),
            say("No draft."),
            say("Done."),
        ]),
    );
}

fn finish(desk: &Desk) {
    run(
        desk,
        &Prepared::new([say("Here is my answer."), say("Done.")]),
    );
}

// Owner U37, U40. One approval covers one release. The draft survives removal.
#[test]
fn exact_private_copy_once_then_reuse_only_current_inputs_and_remove() {
    let (mut desk, source) = workspace();
    ask(&desk, args());
    let mut preview = desk.turn(0)["work"]["questions"][0].clone();
    assert!(preview["questionId"].is_string(), "{}", desk.chat());
    let id = preview["questionId"].take();
    let mut expected = fixture();
    expected["questionId"] = Value::Null;
    assert_eq!(preview, expected);
    source.check(0, 0, &[]);
    let yes = desk.answer_to(0, 0, "yes");
    let receipt = desk.request(&yes);
    assert_eq!(receipt["status"], "ok", "{receipt}");
    assert_eq!(desk.request(&yes), receipt);
    source.check(0, 0, &[]);
    finish(&desk);
    assert_eq!(
        desk.chat()["toolSetups"][0]["status"],
        "ready",
        "{}",
        desk.chat()
    );
    source.check(1, 1, &[&[b"hello"]]);
    let draft = &desk.turn(0)["reply"]["files"][0];
    assert_eq!(desk.turn(0)["reply"]["did"][0]["kind"], "run");
    assert_eq!(desk.file_bytes(draft), b"hello");
    desk.reopen();
    source.connect(&mut desk);
    desk.ask(
        "Make another copy.",
        &[("later.txt", b"later"), ("omit.txt", b"unused")],
    );
    let mut request = args();
    request["files"] = json!(["attached/later.txt"]);
    run(
        &desk,
        &Prepared::new([
            call("again", "run_program", request),
            say("Here is the copy."),
            say("Done."),
        ]),
    );
    source.check(1, 2, &[&[b"hello"], &[b"later"]]);
    assert_eq!(
        desk.file_bytes(&desk.turn(1)["reply"]["files"][0]),
        b"later"
    );
    let mut remove = json!({"protocol":{"major":1,"minor":0},"operation":"RemoveTool",
        "commandId":"remove","authorityGeneration":"1","questionId":id,
        "toolId":"sample-format","digest":hash(b"stale")});
    assert_eq!(desk.request(&remove)["code"], "conflict");
    remove["digest"] = hash(PACKAGE).into();
    let receipt = desk.request(&remove);
    assert_eq!(receipt["status"], "ok", "{receipt}");
    assert_eq!(desk.request(&remove), receipt);
    assert_eq!(desk.chat()["toolSetups"][0]["status"], "removed");
    assert_eq!(desk.file_bytes(draft), b"hello");
    ask(&desk, args());
    assert_eq!(desk.turn(2)["work"]["questions"][0]["kind"], "install");
    source.check(1, 2, &[&[b"hello"], &[b"later"]]);
}

fn count(desk: &Desk, what: &str) -> i64 {
    desk.db()
        .query_row(&format!("SELECT count({what}) FROM tool_setups"), [], |r| {
            r.get(0)
        })
        .unwrap()
}

// Misuse U40. The model cannot supply an approval, a path to a program,
// extra arguments, prior files, or a target outside the draft folder.
#[test]
fn no_script_no_injected_proof_and_no_ambient_access() {
    let desk = Desk::new();
    ask(&desk, args());
    assert_eq!(count(&desk, "*"), 0, "normal workspace has no source");
    for (key, value) in [
        ("capability", json!("unknown")),
        ("code", json!("synthetic")),
        ("language", json!("test")),
        ("approval", json!(true)),
        ("isolation", json!({"noNetwork":true})),
        ("files", json!([])),
        ("files", json!(["attached/notes.txt", "attached/notes.txt"])),
        ("files", json!(["../notes.txt"])),
        ("files", json!(["attached/other.txt"])),
        ("files", json!(["results/notes.txt"])),
        ("output", json!("../new.txt")),
        ("output", json!(".hidden.txt")),
        ("output", json!("file")),
    ] {
        let (desk, source) = workspace();
        let mut request = args();
        request[key] = value;
        ask(&desk, request);
        source.check(0, 0, &[]);
        assert_eq!(count(&desk, "*"), 0, "{}", desk.chat());
        assert_eq!(desk.turn(0)["work"]["state"], "finished");
    }
    let (desk, source) = workspace();
    desk.ask("Earlier notes.", &[("notes.txt", b"earlier")]);
    finish(&desk);
    desk.ask("No files here.", &[]);
    run(
        &desk,
        &Prepared::new([call("late", "run_program", args()), say("No access.")]),
    );
    source.check(0, 0, &[]);
    assert_eq!(count(&desk, "*"), 0);
}

// Misuse U40. A private setup and an ordinary runner cannot be combined
// in a single step in either order. The bench only records attempted calls.
#[test]
fn a_mixed_step_runs_nothing() {
    for reverse in [false, true] {
        let (desk, source) = workspace();
        desk.ask("Make a copy.", &[("notes.txt", b"hello")]);
        let mut step = call("one", "run_program", args()).unwrap();
        step.calls
            .extend(call("two", "run_program", json!({})).unwrap().calls);
        if reverse {
            step.calls.reverse()
        }
        run(&desk, &Prepared::new([Ok(step), say("No draft.")]));
        assert_eq!(count(&desk, "*"), 0);
        source.check(0, 0, &[]);
    }
}

// Owner U40. Missing, ambiguous, changed and withdrawn evidence stays off.
#[test]
fn no_offer_without_an_independent_current_review_of_this_manifest() {
    for issue in [
        "missing",
        "duplicate",
        "withdrawn",
        "expired",
        "same",
        "empty",
        "version",
        "publisher",
        "source",
        "license",
        "price",
        "access",
        "network",
        "size",
        "wildcard",
        "type",
        "profile",
        "sample",
        "validity",
    ] {
        let (desk, source) = workspace();
        {
            let mut state = source.0.lock().unwrap();
            let mut r = state.reviews.pop().unwrap();
            match issue {
                "missing" => {}
                "duplicate" => state.reviews.push(r.clone()),
                "withdrawn" => r.withdrawn = true,
                "expired" => r.valid_until = NOW,
                "same" => r.checked_by = r.prepared_by.clone(),
                "empty" => r.report_id.clear(),
                "version" => r.package.version = "latest".into(),
                "publisher" => r.package.publisher = "different".into(),
                "source" => r.package.source = "other:sample-format@1.2.3".into(),
                "license" => r.package.license.clear(),
                "price" => r.package.cost = 1,
                "access" => r.package.access = "all".into(),
                "network" => r.package.network = true,
                "size" => r.package.size = 4 * 1024 * 1024 + 1,
                "wildcard" => r.package.accepts = vec!["*/*".into()],
                "type" => r.package.accepts = vec!["image/png".into()],
                "profile" => r.isolation_profile = "replacement".into(),
                "sample" => r.sample_digest = hash(b"replacement"),
                "validity" => r.valid_until += 1,
                _ => unreachable!(),
            }
            if !matches!(
                issue,
                "publisher" | "source" | "profile" | "sample" | "validity"
            ) {
                r.checked_manifest = r.manifest().unwrap();
            }
            if issue != "missing" {
                state.reviews.push(r)
            }
        }
        ask(&desk, args());
        source.check(0, 0, &[]);
        assert_eq!(count(&desk, "*"), 0, "{issue}");
    }
}

// Owner U37. Declining, stopping, losing a queued yes and an expired
// screen never call obtain. A retried receipt cannot authorize new work.
#[test]
fn no_or_canceled_or_stale_means_nothing_obtained() {
    for issue in [
        "no",
        "stop",
        "pause",
        "restart",
        "expired",
        "late",
        "changed",
        "withdrawn",
        "replay",
        "clock",
    ] {
        let (mut desk, source) = workspace();
        ask(&desk, args());
        let yes = desk.answer_to(0, 0, "yes");
        match issue {
            "no" => {
                assert_eq!(desk.answer(0, "no")["status"], "ok");
                assert_eq!(desk.request(&yes)["code"], "conflict");
            }
            "expired" => {
                desk.clock.0.store(NOW + 900_000, Ordering::SeqCst);
                assert_eq!(desk.request(&yes)["code"], "expired");
            }
            "changed" => {
                // Even a different, internally consistent report cannot
                // consume the previous screen's yes.
                {
                    let mut state = source.0.lock().unwrap();
                    let r = &mut state.reviews[0];
                    r.report_id = "replacement".into();
                    r.checked_manifest = r.manifest().unwrap();
                }
                assert_eq!(desk.request(&yes)["code"], "conflict");
            }
            "withdrawn" => {
                source.0.lock().unwrap().reviews[0].withdrawn = true;
                assert_eq!(desk.request(&yes)["code"], "unavailable");
            }
            _ => {
                let receipt = desk.request(&yes);
                assert_eq!(receipt["status"], "ok");
                match issue {
                    "pause" | "stop" => assert_eq!(desk.control(0, issue)["status"], "ok"),
                    "late" => desk.clock.0.store(NOW + 900_000, Ordering::SeqCst),
                    "restart" => {
                        desk.reopen();
                        source.connect(&mut desk);
                    }
                    "replay" => {
                        desk.db().execute("UPDATE calls SET arguments=json_set(arguments,'$.output','other.txt') WHERE kind='install'",[]).unwrap();
                        assert_eq!(desk.request(&yes), receipt);
                    }
                    "clock" => source.0.lock().unwrap().reviews[0].withdrawn = true,
                    _ => unreachable!(),
                }
            }
        }
        finish(&desk);
        source.check(0, 0, &[]);
        assert_eq!(count(&desk, "payload"), 0, "{issue}");
        if issue == "no" {
            assert_eq!(desk.chat()["toolSetups"][0]["status"], "declined");
        }
    }
}

// Fault U04. The harmless probe must succeed before a byte is shared.
// Damaged or unsupported output never activates the capability.
#[test]
fn verify_bytes_isolation_and_draft_before_publishing() {
    for issue in [
        "missing",
        "changed",
        "no proof",
        "wrong profile",
        "network",
        "children",
        "broad",
        "sample",
        "damaged",
        "wrong type",
        "empty",
    ] {
        let (desk, source) = workspace();
        source.0.lock().unwrap().fault = issue;
        ask(&desk, args());
        assert_eq!(desk.answer(0, "yes")["status"], "ok");
        finish(&desk);
        assert_eq!(
            desk.chat()["toolSetups"][0]["status"],
            "unavailable",
            "{issue}"
        );
        assert_eq!(count(&desk, "payload"), 0);
        assert!(
            desk.turn(0)["reply"]["files"]
                .as_array()
                .is_none_or(Vec::is_empty),
            "{issue}"
        );
        match issue {
            "missing" | "changed" => source.check(1, 0, &[]),
            "damaged" | "wrong type" | "empty" => source.check(1, 1, &[&[b"hello"]]),
            _ => source.check(1, 1, &[]),
        }
    }
}

struct Ids(AtomicU64);
impl IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        Ok(format!(
            "{prefix}test{}",
            self.0.fetch_add(1, Ordering::SeqCst)
        ))
    }
}

fn at(point: &'static str, on: impl Fn() + Send + Sync + 'static) -> (Desk, TestSource) {
    let (mut desk, source) = workspace();
    desk.close();
    desk.workspace = Some(
        crate::workspace::open_workspace_with_hook(
            &desk.root(),
            desk.clock.clone(),
            Ids(AtomicU64::new(1)),
            move |name| {
                if name == point {
                    on()
                }
            },
        )
        .unwrap(),
    );
    source.connect(&mut desk);
    (desk, source)
}

// Fault U04. Simulate an interrupted thread after each committed boundary.
// A recovered worker cannot use the approval again or publish a partial result.
#[test]
fn interruption_cannot_repeat_a_setup_or_publish_a_partial_copy() {
    for point in ["tool_claimed", "tool_obtained", "tool_checked"] {
        let (mut desk, source) = at(point, || panic!("interrupted"));
        ask(&desk, args());
        assert_eq!(desk.answer(0, "yes")["status"], "ok");
        let interrupted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| finish(&desk)));
        let err = interrupted.unwrap_err();
        assert_eq!(err.downcast_ref::<&str>(), Some(&"interrupted"));
        desk.reopen();
        source.connect(&mut desk);
        finish(&desk);
        assert_eq!(
            desk.chat()["toolSetups"][0]["status"],
            "uncertain",
            "{point}"
        );
        assert_eq!(count(&desk, "payload"), 0);
        assert!(
            desk.turn(0)["reply"]["files"]
                .as_array()
                .is_none_or(Vec::is_empty),
            "{point}"
        );
        let remove = json!({"protocol":{"major":1,"minor":0},"operation":"RemoveTool",
            "commandId":"clear","authorityGeneration":"1",
            "questionId":desk.chat()["toolSetups"][0]["questionId"],
            "toolId":"sample-format","digest":hash(PACKAGE)});
        assert_eq!(desk.request(&remove)["status"], "ok");
        ask(&desk, args());
        assert_eq!(desk.turn(1)["work"]["questions"][0]["kind"], "install");
        match point {
            "tool_claimed" => source.check(0, 0, &[]),
            "tool_obtained" => source.check(1, 0, &[]),
            "tool_checked" => source.check(1, 1, &[&[b"hello"]]),
            _ => unreachable!(),
        }
    }
}

// Fault U04. A worker that lost the job has no right to revoke a previous
// independent setup or access the new selection.
#[test]
fn stopping_a_later_job_does_not_remove_the_approved_copy() {
    let stop = Arc::new(Mutex::new(None::<rusqlite::Connection>));
    let at_stop = stop.clone();
    let (desk, source) = at("tool_obtained", move || {
        if let Some(db) = at_stop.lock().unwrap().take() {
            assert_eq!(
                db.execute(
                    "UPDATE work SET state='stopped',revision=revision+1 WHERE state='running'",
                    []
                )
                .unwrap(),
                1
            );
        }
    });
    ask(&desk, args());
    assert_eq!(desk.answer(0, "yes")["status"], "ok");
    finish(&desk);
    *stop.lock().unwrap() = Some(desk.db());
    ask(&desk, args());
    assert_eq!(desk.turn(1)["work"]["state"], "stopped");
    assert_eq!(desk.chat()["toolSetups"][0]["status"], "ready");
    source.check(1, 1, &[&[b"hello"]]);
}

// Fault U04. A withdrawn review must stop even the current job between
// approval, obtaining bytes, processing the sample and enabling the package.
#[test]
fn withdrawn_while_running_or_afterwards_stays_off() {
    for point in ["tool_claimed", "tool_obtained", "tool_checked", "after"] {
        let source = TestSource::new();
        let revoke = source.clone();
        let (mut desk, _) = at(point, move || {
            revoke.0.lock().unwrap().reviews[0].withdrawn = true
        });
        source.connect(&mut desk);
        ask(&desk, args());
        assert_eq!(desk.answer(0, "yes")["status"], "ok");
        finish(&desk);
        if point == "after" {
            assert_eq!(desk.chat()["toolSetups"][0]["status"], "ready");
            source.0.lock().unwrap().reviews[0].withdrawn = true;
        }
        assert_eq!(
            desk.chat()["toolSetups"][0]["status"],
            "unavailable",
            "{point}"
        );
        assert_eq!(count(&desk, "payload"), 0);
        if point != "after" {
            assert!(
                desk.turn(0)["reply"]["files"]
                    .as_array()
                    .is_none_or(Vec::is_empty)
            );
        }
        match point {
            "tool_claimed" => source.check(0, 0, &[]),
            "tool_obtained" => source.check(1, 0, &[]),
            _ => source.check(1, 1, &[&[b"hello"]]),
        }
    }
}

fn exchange(desk: &Desk, session: &Session, request: &Value) -> Value {
    serde_json::to_value(
        desk.workspace()
            .submit(session, &serde_json::to_vec(request).unwrap()),
    )
    .unwrap()
}

// A valid edit from the simulated send screen cannot answer a setup prompt.
#[test]
fn revising_a_send_leaves_a_setup_pending() {
    let (desk, source) = workspace();
    ask(&desk, args());
    let yes = desk.answer_to(0, 0, "yes");
    let mut edit = yes.clone();
    edit.as_object_mut().unwrap().remove("answer");
    edit["operation"] = json!("ReviseSend");
    edit["text"] = json!("Thursday at ten.");
    assert!(matches!(
        sandy_core::protocol::decode_request(&serde_json::to_vec(&edit).unwrap()),
        Ok(sandy_core::protocol::Request::ReviseSend(_))
    ));
    let reply = exchange(&desk, &Session::owner(), &edit);
    assert_eq!(reply["code"], "invalid_request");
    source.check(0, 0, &[]);
    // A rejected edit did not change the revision or consume the command ID.
    assert_eq!(exchange(&desk, &Session::owner(), &yes)["status"], "ok");
    source.check(0, 0, &[]);
}

// Misuse U40. A setup cannot be approved from a different account or channel.
// A receipt requires the same live permission as an initial answer.
#[test]
fn another_session_or_expired_grant_cannot_approve_or_replay() {
    let (desk, source) = workspace();
    ask(&desk, args());
    let yes = desk.answer_to(0, 0, "yes");
    let allowed = Session::owner();
    let blocked = [
        Session {
            actor: "another".into(),
            ..Session::owner()
        },
        Session {
            grants: vec![],
            ..Session::owner()
        },
        Session {
            authority_generation: "old".into(),
            ..Session::owner()
        },
    ];
    for session in &blocked {
        assert_eq!(exchange(&desk, session, &yes)["status"], "refused");
    }
    assert_eq!(exchange(&desk, &allowed, &yes)["status"], "ok");
    for session in &blocked {
        assert_eq!(exchange(&desk, session, &yes)["status"], "refused");
    }
    source.check(0, 0, &[]);
}

// Fault U04. A restored snapshot may preserve the draft but not private
// bytes, a live setup or the old authority.
#[test]
fn restore_keeps_the_result_but_strips_private_bytes_and_permission() {
    let (desk, source) = workspace();
    ask(&desk, args());
    let yes = desk.answer_to(0, 0, "yes");
    assert_eq!(desk.request(&yes)["status"], "ok");
    finish(&desk);
    assert_eq!(count(&desk, "payload"), 1);
    let target = desk.temp.path().join("backup");
    crate::backup::copy(&desk.root(), &target, false).unwrap();
    assert_eq!(count(&desk, "payload"), 1);
    let mut restored = Desk::new();
    restored.close();
    crate::restore::restore(&restored.root(), &target, None).unwrap();
    restored.clock.0.store(NOW, Ordering::SeqCst);
    restored.reopen();
    source.connect(&mut restored);
    assert_eq!(count(&restored, "payload"), 0);
    assert_eq!(restored.request(&yes)["code"], "expired");
    let current = restored.workspace().local_session().unwrap();
    let view = exchange(
        &restored,
        &current,
        &json!({"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"}),
    );
    assert_eq!(
        view["chat"]["toolSetups"][0]["status"], "unavailable",
        "{view}"
    );
    let draft = &view["chat"]["turns"][0]["reply"]["files"][0];
    let reply = exchange(
        &restored,
        &current,
        &json!({"protocol":{"major":1,"minor":0},"operation":"ReadFile","fileId":draft["fileId"],"offset":0,"length":16}),
    );
    assert_eq!(reply["data"], "aGVsbG8=");
    source.check(1, 1, &[&[b"hello"]]);
}

// Fault U04. Expired prompts are removed even when nobody answers, so work
// can continue without the tool and an old screen cannot resume it.
#[test]
fn an_expired_prompt_no_longer_holds_the_job() {
    let (desk, source) = workspace();
    ask(&desk, args());
    let yes = desk.answer_to(0, 0, "yes");
    desk.clock.0.store(NOW + 900_000, Ordering::SeqCst);
    assert_ne!(desk.turn(0)["work"]["state"], "needs_permission");
    assert_eq!(desk.request(&yes)["status"], "refused");
    finish(&desk);
    assert_eq!(desk.turn(0)["work"]["state"], "finished");
    source.check(0, 0, &[]);
}

// Fault U04. Tampering with cached bytes must not enable a different package
// or silently authorize a replacement.
#[test]
fn a_changed_private_copy_requires_a_new_decision() {
    let (desk, source) = workspace();
    ask(&desk, args());
    assert_eq!(desk.answer(0, "yes")["status"], "ok");
    finish(&desk);
    desk.db()
        .execute("UPDATE tool_setups SET payload=?1", [b"wrong" as &[u8]])
        .unwrap();
    assert_eq!(desk.chat()["toolSetups"][0]["status"], "unavailable");
    assert_eq!(count(&desk, "payload"), 0);
    ask(&desk, args());
    assert_eq!(desk.turn(1)["work"]["questions"][0]["kind"], "install");
    source.check(1, 1, &[&[b"hello"]]);
}

// Fault U04. A same-size local replacement must invalidate a queued yes
// before obtaining the package or disclosing anything to the connector.
#[test]
fn changed_input_after_yes_prevents_even_obtaining_bytes() {
    let (desk, source) = workspace();
    ask(&desk, args());
    assert_eq!(desk.answer(0, "yes")["status"], "ok");
    let id = desk.turn(0)["work"]["workId"].as_str().unwrap().to_owned();
    let path = desk.root().join("jobs").join(id).join("attached/notes.txt");
    let replacement = desk.temp.path().join("other.txt");
    std::fs::write(&replacement, b"other").unwrap();
    std::fs::rename(replacement, path).unwrap();
    finish(&desk);
    source.check(0, 0, &[]);
    assert_eq!(count(&desk, "payload"), 0);
}

// Use U18. Capability discovery is driven by the verified source and
// input/output types, independent of the question's language or subject.
#[test]
fn offers_only_current_reviews_with_types_and_without_new_runners() {
    struct Inspect(bool);
    impl Brain for Inspect {
        fn ready(&self) -> bool {
            true
        }
        fn next(
            &self,
            _: &str,
            _: &[Entry],
            tools: &[ToolSpec],
            _: &dyn Cancellation,
        ) -> Result<Step, Trouble> {
            let run = tools
                .iter()
                .find(|tool| tool.name == "run_program")
                .unwrap();
            assert_eq!(run.description.contains("sample-format"), self.0);
            if self.0 {
                assert!(run.description.contains("From text/plain to text/plain"));
                let form = &run.parameters["oneOf"][1];
                assert_eq!(
                    form["properties"]["capability"]["enum"],
                    json!(["sample-format"])
                );
                assert_eq!(form["required"], json!(["capability", "files", "output"]));
                assert_eq!(form["additionalProperties"], false);
                assert!(form["properties"].get("code").is_none());
            } else {
                assert!(run.parameters.get("oneOf").is_none());
            }
            assert!(!tools.iter().any(|tool| tool.name == "sample-format"));
            say("No action.")
        }
    }
    let (desk, source) = workspace();
    for (text, eligible) in [("Catatan", true), ("Notes", false)] {
        source.0.lock().unwrap().reviews[0].withdrawn = !eligible;
        desk.ask(text, &[]);
        run_until_idle(desk.workspace(), &Inspect(eligible), &Bench::default());
    }
    source.check(0, 0, &[]);
}
