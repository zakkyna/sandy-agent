//! Owner, 28 December: "impor memory dulu, taruh setelah pilih AI". What another
//! assistant knew of the person goes with every request until they forget it.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;
use desk::{Bench, Desk};
use prepared::{Prepared, call, say};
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

/// One request, for which the brain calls these before it answers. Gives the talks.
fn ask(desk: &Desk, text: &str, calls: &[(&str, Value)], answer: &str) -> Vec<Vec<Entry>> {
    desk.ask(text, &[]);
    let calls = calls.iter().enumerate();
    let mut steps: Vec<_> = calls
        .map(|(at, (tool, with))| call(&format!("c{at}"), tool, with.clone()))
        .collect();
    steps.push(say(answer));
    let brain = Prepared::new(steps);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let shown = brain.shown.lock().unwrap();
    shown.clone()
}

fn note(text: &str, replaces: &str) -> (&'static str, Value) {
    ("remember", json!({"text": text, "replaces": replaces}))
}

fn look(words: &str, request: i64) -> (&'static str, Value) {
    ("look_back", json!({"words": words, "request": request}))
}

/// What the calls of the last step came to, as the brain was told.
fn came(talks: &[Vec<Entry>]) -> String {
    format!("{:?}", talks.last().unwrap().last().unwrap())
}

fn texts(desk: &Desk) -> Vec<String> {
    let all = desk.chat()["memory"].as_array().unwrap().clone();
    let all = all
        .iter()
        .map(|one| one["text"].as_str().unwrap().to_owned());
    all.collect()
}

fn take_back(desk: &Desk, id: &Value) -> Value {
    desk.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ControlMemory","authorityGeneration":desk.chat()["authorityGeneration"],"source":"chat","id":id,"text":""}))
}

// Owner, 28 December: "bangun ingatan otomatis, supaya tidak perlu ganti sesi". What
// Sandy notes from one request is known at the next, changes, and can be taken back.
#[test]
fn sandy_notes_changes_and_forgets_by_itself() {
    let desk = Desk::new();
    let talks = ask(
        &desk,
        "Rapat mingguan kami tiap Kamis. Buat agendanya.",
        &[note("Rapat mingguan: Kamis", "")],
        "Ini agendanya.",
    );
    assert!(notes(&talks[0]).contains("call remember"));
    assert!(came(&talks).contains("Remembered."), "{}", came(&talks));
    let kept = desk.chat()["memory"][0].clone();
    assert_eq!(kept["source"], "chat");
    assert_eq!(kept["messageId"], desk.turn(0)["messageId"]);
    // It has a place of its own under the answer, and is no step of the work.
    assert!(
        !desk.turn(0).to_string().contains("\"kind\":\"read\""),
        "{}",
        desk.turn(0)
    );

    let id = kept["id"].as_str().unwrap();
    let next = [note("Rapat mingguan: Jumat", id)];
    let talks = ask(&desk, "Rapatnya pindah ke Jumat.", &next, "Baik.");
    let told = notes(&talks[0]);
    assert!(
        told.contains(&format!("id {id}\n  Rapat mingguan: Kamis")),
        "{told}"
    );
    assert_eq!(texts(&desk), ["Rapat mingguan: Jumat"]);

    // The same fact again is one fact, and no other id is taken for it.
    let again = [note("rapat mingguan: jumat", ""), note("Senin", id)];
    let talks = ask(&desk, "Jumat ya.", &again, "Baik.");
    assert!(came(&talks).contains("nothing with this id"));
    assert_eq!(texts(&desk), ["Rapat mingguan: Jumat"]);

    let id = desk.chat()["memory"][0]["id"].clone();
    let gone = [note("", id.as_str().unwrap())];
    ask(&desk, "Lupakan soal rapat.", &gone, "Sudah.");
    assert_eq!(texts(&desk), [""; 0]);

    ask(
        &desk,
        "Saya di Bandung.",
        &[note("Tinggal di Bandung", "")],
        "Baik.",
    );
    let id = desk.chat()["memory"][0]["id"].clone();
    assert_eq!(take_back(&desk, &id)["status"], "ok");
    assert_eq!(texts(&desk), [""; 0]);
}

// Misuse: endless notes would fill every request. Fault: nothing is lost for it.
#[test]
fn notes_are_short_and_have_an_end() {
    let desk = Desk::new();
    let long = "a".repeat(301);
    let talks = ask(&desk, "Halo", &[note(&long, ""), note("", "")], "Hai.");
    assert!(came(&talks).contains("1 to 300"));
    assert_eq!(texts(&desk), [""; 0]);
    let many: Vec<_> = (0..27)
        .map(|at| note(&format!("{at:03}{}", "a".repeat(297)), ""))
        .collect();
    let talks = ask(&desk, "Halo", &many, "Hai.");
    assert!(came(&talks).contains("no room"), "{}", came(&talks));
    assert_eq!(texts(&desk).len(), 26);
}

// Fault, U07 and U18: a forgotten request takes its note along, and an older
// backup brings back neither a note that was taken back nor one that changed.
#[test]
fn a_note_goes_with_its_request_and_stays_gone() {
    let mut desk = Desk::new();
    ask(
        &desk,
        "Saya di Bandung.",
        &[note("Tinggal di Bandung", "")],
        "Baik.",
    );
    ask(&desk, "Saya suka teh.", &[note("Suka teh", "")], "Baik.");
    let elsewhere = tempfile::tempdir().unwrap();
    let backup = elsewhere.path().join("backup");
    sandy_host::backup::copy(&desk.root(), &backup, false).unwrap();
    let tea = desk.chat()["memory"][1]["id"].clone();
    take_back(&desk, &tea);
    ask(
        &desk,
        "Kantor di Solo.",
        &[note("Kantor di Solo", "")],
        "Baik.",
    );
    let first = desk.turn(0)["messageId"].clone();
    let gone = desk.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ForgetRequest","authorityGeneration":"1","channelId":"general","messageId":first}));
    assert_eq!(gone["status"], "ok", "{gone}");
    assert_eq!(texts(&desk), ["Kantor di Solo"]);
    desk.close();
    let kept = elsewhere.path().join("kept");
    sandy_host::restore::restore(&desk.root(), &backup, Some(&kept)).unwrap();
    desk.reopen();
    assert_eq!(kept_after_restore(&desk), ["Kantor di Solo"]);
}

// Owner: one long chat is enough. What the brain is not shown any more is named to
// it, and it finds it by words or reads it in full by its number.
#[test]
fn an_old_request_is_found_in_a_long_chat() {
    let desk = Desk::new();
    let talks = ask(
        &desk,
        "Kami pilih vendor katering untuk acara November.",
        &[look("katering", 0)],
        "Pilihannya **Dapur Melati**, Rp45.000 per orang.",
    );
    // Nothing is left out yet, so there is nothing to look up.
    assert!(came(&talks).contains("There is no such tool"));
    for number in 0..24 {
        ask(&desk, &format!("Pesan biasa nomor {number}"), &[], "Baik.");
    }
    let calls = [look("harga katering yang kami pilih", 0), look("", 1)];
    let talks = ask(&desk, "Berapa harga kateringnya?", &calls, "Rp45.000.");
    let told = notes(&talks[0]);
    assert!(told.contains("): Kami pilih vendor katering"), "{told}");
    assert!(!format!("{:?}", talks[0]).contains("Dapur Melati"));
    let found = came(&talks[..2]);
    assert!(found.contains("Request 1, "), "{found}");
    assert!(found.contains("Dapur Melati"), "{found}");
    let whole = came(&talks);
    assert!(whole.contains("Rp45.000 per orang."), "{whole}");
    // Looking back is no reading of the person's files.
    assert!(!desk.turn(25).to_string().contains("\"kind\":\"read\""));

    let calls = [look("zebra", 0), look("", 999)];
    let talks = ask(&desk, "Dan zebranya?", &calls, "Tidak ada.");
    assert!(came(&talks[..2]).contains("Nothing was found"));
    assert!(came(&talks).contains("has this number"));
}
