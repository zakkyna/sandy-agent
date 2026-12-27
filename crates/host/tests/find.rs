//! Finding earlier requests and their files, without a brain.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use desk::{Bench, Desk, upload};
use prepared::{Prepared, call, say};
use sandy_core::ports::Session;
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};

fn request(words: &str) -> Value {
    json!({"protocol":{"major":1,"minor":0},"operation":"Find","channelId":"general","words":words})
}
fn find(desk: &Desk, words: &str) -> Value {
    desk.request(&request(words))["found"].clone()
}
/// What the person wrote in the requests that were found.
fn snippets(found: &Value) -> Vec<&str> {
    let hits = found["hits"].as_array().unwrap();
    hits.iter()
        .map(|hit| hit["snippet"].as_str().unwrap())
        .collect()
}
fn open(item: &str) -> Value {
    json!({"protocol":{"major":1,"minor":0},"operation":"ReadFile","fileId":item,"version":"1","offset":0,"length":100})
}

// Use U01: long after, the person looks for the list of guests that they gave, and
// for the invitation that Sandy made of it. No AI is connected any more.
#[test]
fn an_old_request_is_found_by_any_of_its_words_and_its_files_open() {
    let desk = Desk::new();
    let guests = b"Quentin, table 4";
    desk.ask("Please invite them all", &[("guests.txt", guests)]);
    let brain = Prepared::new([
        call("a", "read_file", json!({"path":"attached/guests.txt"})),
        call("b", "write_file", json!({"name":"card.txt","text":"Come!"})),
        say("The invitations are ready."),
    ]);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    for lesson in 1..60 {
        desk.ask(&format!("Plan lesson {lesson}"), &[]);
    }
    for (word, by, name, snippet) in [
        ("INVITE", "you", Value::Null, "Please invite them all"),
        ("guest", "file", json!("guests.txt"), "guests.txt"),
        ("quentin", "file", Value::Null, "Quentin, table 4"),
        ("ready", "sandy", Value::Null, "The invitations are ready."),
        ("card", "file", json!("card.txt"), "card.txt"),
    ] {
        let found = find(&desk, word);
        assert_eq!(found["hits"].as_array().unwrap().len(), 1, "{found}");
        assert_eq!(
            (&found["more"], &found["all"]),
            (&json!(false), &json!(true))
        );
        let hit = &found["hits"][0];
        assert_eq!(
            (&hit["by"], &hit["name"], &hit["snippet"]),
            (&json!(by), &name, &json!(snippet)),
            "{word}"
        );
        assert_eq!(desk.file_bytes(&hit["files"][0]), b"Come!");
        let given = &hit["given"][0];
        assert_eq!(given["digest"], upload::attachment("", guests)["digest"]);
        assert_eq!(
            desk.request(&open(given["itemId"].as_str().unwrap()))["data"],
            upload::base64(guests)
        );
    }
}

// Use U01: without a word the page shows every request with a file, a part at a time.
#[test]
fn without_words_all_files_come_newest_first() {
    let desk = Desk::new();
    for week in 0..35 {
        desk.ask(&format!("Week {week}"), &[("schedule.txt", b"Monday")]);
        desk.ask("Thank you", &[]);
    }
    let first = find(&desk, "  ");
    let mut older = request("");
    older["before"] = first["hits"][29]["messageId"].clone();
    let second = desk.request(&older)["found"].clone();
    assert_eq!(
        (&first["more"], &second["more"]),
        (&json!(true), &json!(false))
    );
    let mut shown = snippets(&first);
    shown.extend(snippets(&second));
    let weeks: Vec<String> = (0..35).rev().map(|week| format!("Week {week}")).collect();
    assert_eq!(shown, weeks);
}

// Use U01: the person remembers one of the words wrongly.
#[test]
fn without_a_request_that_has_every_word_the_closest_come() {
    let desk = Desk::new();
    desk.ask("A list for the trip", &[]);
    desk.ask("Budget for the trip by train", &[]);
    desk.ask("A recipe for the trip", &[]);
    let found = find(&desk, "trip budget plane");
    assert_eq!(snippets(&found), ["Budget for the trip by train"]);
    assert_eq!(found["all"], false);
    let none = find(&desk, "plane");
    assert_eq!(none, json!({"hits":[],"more":false,"all":false}));
}

// Fault, seen in the running app on 27 December 2026: a table stood in the list as
// "| No | Name | |---|", and a request ended before its last word.
#[test]
fn what_is_shown_of_a_request_reads_as_in_the_chat() {
    let desk = Desk::new();
    let asked = "Please write the invitation for our class reunion on Saturday 9 January at ten, as a Word file";
    desk.ask(asked, &[]);
    let answer = "## Guests\nBy **city**, see [the map](https://example.org/map):\n\n| Name | City |\n|---|:--|\n| Rini | `Solo` |\n";
    run_until_idle(
        desk.workspace(),
        &Prepared::new([say(answer)]),
        &Bench::default(),
    );
    assert_eq!(snippets(&find(&desk, "invitation")), [asked]);
    assert_eq!(
        snippets(&find(&desk, "rini")),
        ["…By city, see the map: Name, City; Rini, Solo"]
    );
}

// Use: other letters than ASCII in small and capitals. Fault: signs that mean
// something to the database are what the person typed.
#[test]
fn words_are_taken_as_they_are_typed() {
    let desk = Desk::new();
    let long = "Привет ".repeat(40);
    desk.ask(&format!("{long}ÉCOLE 50% off_day \"it's\" {long}"), &[]);
    desk.ask("Something else", &[]);
    for word in ["école", "ПРИВЕТ", "50%", "f_d", "\"it's\""] {
        assert_eq!(snippets(&find(&desk, word)).len(), 1, "{word}");
    }
    let found = find(&desk, "école");
    let snippet = snippets(&found)[0];
    assert!(snippet.starts_with("…Привет Привет") && snippet.ends_with("Привет…"));
    assert!(snippet.contains("ÉCOLE 50%") && snippet.chars().count() <= 122);
    for word in ["%", "_"] {
        assert_eq!(snippets(&find(&desk, word)).len(), 1, "{word}");
    }
    let long = "word ".repeat(1000);
    assert_eq!(desk.request(&request(&long))["code"], "invalid_request");
}

// Misuse: somebody else, or a chat that was not opened to them.
#[test]
fn nobody_else_finds_or_opens_anything() {
    let desk = Desk::new();
    desk.ask("Recipe", &[("recipe.txt", b"salt")]);
    let stranger = Session {
        actor: "other".into(),
        ..Session::owner()
    };
    let outside = Session {
        grants: vec![],
        ..Session::owner()
    };
    for (who, session) in [("stranger", stranger), ("outside", outside)] {
        for request in [request("recipe"), open("item1-0")] {
            let request = serde_json::to_vec(&request).unwrap();
            let reply = desk.workspace().submit(&session, &request);
            let reply = serde_json::to_value(reply).unwrap();
            assert_eq!(reply["status"], "refused", "{who}: {reply}");
        }
    }
}

// Fault: the stored file was changed or is gone.
#[test]
fn a_damaged_file_does_not_open() {
    let desk = Desk::new();
    desk.ask("Recipe", &[("recipe.txt", b"salt")]);
    let stored = desk.root().join("files/objects").join(upload::hex(b"salt"));
    std::fs::remove_file(&stored).unwrap();
    assert_eq!(desk.request(&open("item1-0"))["code"], "unavailable");
    std::fs::write(&stored, b"silt").unwrap();
    assert_eq!(desk.request(&open("item1-0"))["code"], "unavailable");
}

// Use: a chat of years. Run it in a release build.
#[test]
#[ignore = "measures"]
fn three_thousand_requests_take_less_than_a_fifth_of_a_second() {
    let desk = Desk::new();
    let text = "class schedule and travel budget ".repeat(210);
    desk.db().execute_batch(&format!("BEGIN;
        WITH RECURSIVE n(value) AS (SELECT 1 UNION ALL SELECT value+1 FROM n WHERE value<3000)
        INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created)
            SELECT 'm'||value,id,'general','owner','m'||value,'f','[]',value FROM workspace,n;
        INSERT INTO work(id,message_id,state) SELECT 'w'||id,id,'finished' FROM messages;
        INSERT INTO steps(work_id,seq,speaker,say,created) SELECT id,1,'brain','done',1 FROM work;
        INSERT INTO calls(work_id,step,ordinal,call_id,tool,arguments,kind,begun,ended,outcome,refused)
            SELECT id,1,0,'c','read_file','{{}}','read',1,2,'{text}',0 FROM work;
        COMMIT;")).unwrap();
    for word in ["missing", "budget", "BUDGET missing"] {
        let start = std::time::Instant::now();
        find(&desk, word);
        eprintln!("{word}: {:?}", start.elapsed());
        assert!(start.elapsed().as_millis() < 200);
    }
}
