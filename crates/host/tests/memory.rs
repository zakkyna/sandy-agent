//! Owner, 28 December: "impor memory dulu, taruh setelah pilih AI". What another
//! assistant knew of the person goes with every request until they forget it.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;
use desk::{Bench, Desk};
use prepared::{Prepared, say};
use sandy_core::agent::{Entry, Trouble};
use sandy_core::protocol::{Query, Reply};
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};

const TEXT: &str = "- Jawab singkat, tanpa basa-basi\n- Proyek Sandy: aplikasi memakai Flutter";

fn remember(desk: &Desk, source: &str, text: &str) -> Value {
    desk.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ControlMemory","authorityGeneration":desk.chat()["authorityGeneration"],"source":source,"text":text}))
}

/// Each talk the brain was shown for a new request.
fn shown(
    desk: &Desk,
    steps: impl IntoIterator<Item = Result<sandy_core::agent::Step, Trouble>>,
) -> Vec<Vec<Entry>> {
    desk.ask("Pakai apa aplikasinya?", &[]);
    let brain = Prepared::new(steps);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let shown = brain.shown.lock().unwrap();
    shown.clone()
}

fn notes(talk: &[Entry]) -> String {
    let notes = talk.iter().filter_map(|entry| match entry {
        Entry::Sandy(words) => Some(words.as_str()),
        _ => None,
    });
    notes.collect::<Vec<_>>().join("\n---\n")
}

// Owner: Sandy knows it from then on, a second import takes the place of the
// first, and what is forgotten is no longer told.
#[test]
fn what_the_person_brought_goes_with_every_request() {
    let desk = Desk::new();
    assert_eq!(desk.chat()["memory"], json!([]));
    let before = desk.chat()["revision"].clone();
    assert_eq!(remember(&desk, "chatgpt", TEXT)["status"], "ok");
    assert_ne!(desk.chat()["revision"], before);
    assert_eq!(desk.chat()["memory"][0]["source"], "chatgpt");
    assert_eq!(desk.chat()["memory"][0]["text"], TEXT);
    let told = notes(&shown(&desk, [say("Flutter.")])[0]);
    // Further in, so that no line of it can pass for the note.
    assert!(told.contains("# From ChatGPT, "), "{told}");
    assert!(told.contains("\n  - Proyek Sandy: aplikasi memakai Flutter"));

    remember(&desk, "claude", "Tinggal di Bandung");
    remember(&desk, "chatgpt", "- Jawab panjang");
    let told = notes(&shown(&desk, [say("Baik.")])[0]);
    assert!(told.contains("Jawab panjang") && told.contains("Bandung"));
    assert!(!told.contains("Flutter"), "{told}");

    remember(&desk, "chatgpt", " \n");
    remember(&desk, "claude", "");
    assert_eq!(desk.chat()["memory"], json!([]));
    let told = notes(&shown(&desk, [say("Baik.")])[0]);
    assert!(
        !told.contains("What the person wants you to know"),
        "{told}"
    );
}

/// A restore ends every session that was open.
fn kept_after_restore(desk: &Desk) -> Vec<String> {
    let session = desk.workspace().local_session().unwrap();
    let channel_id = "general".into();
    let reply = desk
        .workspace()
        .query(&session, Query::GetChat { channel_id });
    let Reply::Chat { chat, .. } = reply else {
        panic!("restored chat missing");
    };
    let memory = chat.memory.unwrap().into_iter();
    memory.map(|one| one.text).collect()
}

// Fault, U07 and U18: an older backup must not undo a change made since, nor bring
// back what was forgotten. On another computer it brings all of it.
#[test]
fn a_restored_backup_brings_nothing_forgotten_back() {
    let mut desk = Desk::new();
    desk.ask("Halo", &[]);
    remember(&desk, "chatgpt", TEXT);
    remember(&desk, "claude", "Tinggal di Bandung");
    let elsewhere = tempfile::tempdir().unwrap();
    let backup = elsewhere.path().join("backup");
    sandy_host::backup::copy(&desk.root(), &backup, false).unwrap();
    remember(&desk, "chatgpt", "");
    remember(&desk, "claude", "Tinggal di Solo");
    desk.close();
    let kept = elsewhere.path().join("kept");
    sandy_host::restore::restore(&desk.root(), &backup, Some(&kept)).unwrap();
    desk.reopen();
    let kept = kept_after_restore(&desk);
    assert_eq!(kept, ["Tinggal di Solo"]);

    let mut other = Desk::new();
    other.close();
    sandy_host::restore::restore(&other.root(), &backup, None).unwrap();
    other.reopen();
    assert_eq!(kept_after_restore(&other), [TEXT, "Tinggal di Bandung"]);
}

// Fault: a brain with little room refuses the talk as too long. Without what
// Sandy remembers, the request itself still gets its answer.
#[test]
fn a_brain_without_room_answers_without_it() {
    let desk = Desk::new();
    remember(&desk, "chatgpt", TEXT);
    let talks = shown(&desk, [Err(Trouble::TooLong), say("Flutter.")]);
    assert_eq!(talks.len(), 2);
    assert!(notes(&talks[0]).contains("Proyek Sandy"));
    assert!(!notes(&talks[1]).contains("Proyek Sandy"));
    assert_eq!(desk.turn(0)["work"]["state"], "finished");
}

// Misuse: a pasted page can be endless or hide words the person cannot see.
#[test]
fn nothing_unseen_or_endless_is_kept() {
    let desk = Desk::new();
    let refused = remember(&desk, "other", &"a".repeat(8_001));
    assert_eq!(refused["code"], "invalid_request");
    assert_eq!(remember(&desk, "sandy", "x")["code"], "invalid_request");
    assert_eq!(desk.chat()["memory"], json!([]));
    remember(&desk, "other", "Suka\u{200b} teh\u{e0041}\r\n- Kopi");
    assert_eq!(desk.chat()["memory"][0]["text"], "Suka teh\n- Kopi");
}
