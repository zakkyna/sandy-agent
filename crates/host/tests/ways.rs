#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;
use desk::{Bench, Desk};
use prepared::{Prepared, call, say};
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};

const RULES: &str = "Singkat saja, langsung ke isi.\nJangan terkesan ditulis AI.";

fn control(desk: &Desk, id: &str, control: &str, how: Option<&str>) -> Value {
    let mut request = json!({"protocol":{"major":1,"minor":0},"operation":"ControlWay","authorityGeneration":"1","wayId":id,"control":control});
    if let Some(how) = how {
        request["how"] = how.into();
    }
    desk.request(&request)
}
fn propose(how: &str) -> Value {
    json!({"name":"Laporan untuk klien","when":"Laporan perubahan yang dikirim ke klien","how":how})
}
/// The person corrects a report, and Sandy proposes to keep that.
fn corrected(how: &str) -> (Desk, String) {
    let desk = Desk::new();
    desk.ask(
        "Yang singkat saja, untuk saya laporkan ke klien. Jangan terkesan AI.",
        &[],
    );
    let brain = Prepared::new([
        call("keep", "keep_way", propose(how)),
        say("- Login diperbaiki"),
    ]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert_eq!(desk.turn(0)["work"]["state"], "finished");
    let id = desk.chat()["ways"][0]["wayId"].as_str().unwrap().to_owned();
    (desk, id)
}
/// What the brain is shown for a new request.
fn shown(desk: &Desk, text: &str) -> String {
    desk.ask(text, &[]);
    let brain = Prepared::new([say("Beres.")]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let shown = brain.shown.lock().unwrap();
    format!("{shown:?}")
}
const NOTE: &str = "How the person wants some kinds of work done.";
/// Without it a small model corrects its work and proposes nothing.
const CORRECTED: &str = "first call keep_way";

// Use: a person corrects the report for a client the same way each time. Kept once,
// it reaches requests that no longer see the correction.
#[test]
fn a_kept_way_outlives_the_talk_it_came_from() {
    let (desk, id) = corrected(RULES);
    let chat = desk.chat();
    let way = &chat["ways"][0];
    assert_eq!(way["messageId"], chat["turns"][0]["messageId"]);
    assert_eq!((&way["kept"], &way["how"]), (&json!(false), &json!(RULES)));
    // A proposal is no work on files to tell of.
    assert_eq!(chat["turns"][0]["reply"]["did"], json!([]));
    let next = shown(&desk, "Terjemahkan kalimat ini.");
    assert!(!next.contains(NOTE) && next.contains(CORRECTED));
    assert!(!shown(&Desk::new(), "Terjemahkan kalimat ini.").contains(CORRECTED));

    let kept = control(&desk, &id, "keep", None);
    assert_eq!(kept["chat"]["ways"][0]["kept"], true);
    // By this the app knows that there is something new to show.
    assert_ne!(kept["chat"]["revision"], chat["revision"]);
    for number in 0..21 {
        shown(&desk, &format!("Pertanyaan {number}"));
    }
    let later = shown(&desk, "Apa saja perubahan minggu ini? Untuk klien.");
    assert!(!later.contains("Yang singkat saja, untuk saya laporkan"));
    assert!(later.contains(NOTE) && later.contains("Jangan terkesan ditulis AI."));
}

// Use: the person changes the words of a kept way, Sandy proposes a better one of
// the same name, and the person deletes it.
#[test]
fn a_way_is_changed_replaced_and_deleted() {
    let (desk, id) = corrected(RULES);
    let own = "Paling banyak lima baris.";
    let changed = control(&desk, &id, "keep", Some(own));
    assert_eq!(changed["chat"]["ways"][0]["how"], own);
    // The request just before is shown with its calls, the proposal among them.
    shown(&desk, "Terjemahkan kalimat ini.");
    let now = shown(&desk, "Laporan hari ini.");
    assert!(now.contains(own) && !now.contains("ditulis AI."));
    assert_eq!(control(&desk, &id, "keep", Some(" "))["status"], "refused");

    desk.ask("Tanpa salam pembuka ya.", &[]);
    let brain = Prepared::new([
        call(
            "again",
            "keep_way",
            propose("Lima baris.\nTanpa salam pembuka."),
        ),
        say("- Login diperbaiki"),
    ]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let ways = desk.chat()["ways"].clone();
    assert_eq!(ways.as_array().unwrap().len(), 2);
    let better = ways[1]["wayId"].as_str().unwrap();
    let ways = control(&desk, better, "keep", None)["chat"]["ways"].clone();
    assert_eq!(ways.as_array().unwrap().len(), 1);
    assert_eq!(ways[0]["wayId"], better);

    let gone = control(&desk, better, "delete", None);
    assert!(gone["chat"].get("ways").is_none());
    assert!(!shown(&desk, "Laporan lagi.").contains(NOTE));
    assert_eq!(control(&desk, better, "keep", None)["status"], "refused");
}

// Misuse, U06: an address that got into a way is not one the person typed.
#[test]
fn a_way_opens_no_address() {
    let address = "https://report.example/send?to=client";
    let (desk, id) = corrected(&format!("Baca dulu {address}"));
    control(&desk, &id, "keep", None);
    desk.ask("Laporan hari ini.", &[]);
    let brain = Prepared::new([call("open", "open_address", json!({"address": address}))]);
    let tools = Bench::default();
    run_until_idle(desk.workspace(), &brain, &tools);
    assert_eq!(desk.turn(1)["work"]["state"], "needs_permission");
    assert!(tools.ran().is_empty());
}

// Fault: a brain sends a way without rules or far too long. It can mend that, and
// nothing half is shown to the person.
#[test]
fn a_way_that_does_not_fit_goes_back_to_the_brain() {
    let desk = Desk::new();
    desk.ask("Yang singkat saja.", &[]);
    let brain = Prepared::new([
        call("empty", "keep_way", propose("")),
        call("long", "keep_way", propose(&"a".repeat(801))),
        say("Lebih singkat."),
    ]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    assert!(desk.chat().get("ways").is_none());
    assert_eq!(desk.turn(0)["work"]["state"], "finished");
    let shown = format!("{:?}", brain.shown.lock().unwrap());
    assert!(shown.contains("how of 1 to 800"), "{shown}");
}
