//! What the parts of Sandy agreed on: the messages and the first schema.
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use rusqlite::{Connection, params};
use sandy_core::policy::address::Address;
use sandy_core::protocol::{RefusalCode, Reply, decode_request};
use serde_json::{Value, json};

/// The examples of every question, answer and use of the internet.
fn web_exchanges() -> Vec<Value> {
    serde_json::from_str(include_str!(
        "../../../protocol/fixtures/web-exchanges.json"
    ))
    .unwrap()
}

// Owner: the app and the program read the same examples.
#[test]
fn chat_exchanges_are_what_the_program_speaks() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/chat-exchanges.json"
    ))
    .unwrap();
    let guest: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/guest-exchanges.json"
    ))
    .unwrap();
    for case in cases.into_iter().chain(guest).chain(web_exchanges()) {
        let name = &case["name"];
        let request = serde_json::to_vec(&case["request"]).unwrap();
        assert!(decode_request(&request).is_ok(), "{name}");
        let reply: Reply = serde_json::from_value(case["reply"].clone()).unwrap();
        assert_eq!(
            serde_json::to_value(reply).unwrap(),
            case["reply"],
            "{name}"
        );
    }
}

// Owner: what an example says of an address is what the program makes of it.
#[test]
fn the_questions_of_the_examples_say_what_their_addresses_carry() {
    let mut asked = 0;
    for case in web_exchanges() {
        for question in case["reply"]["chat"]["turns"][0]["work"]["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|question| question["kind"] == "address")
        {
            let address = Address::parse(question["address"].as_str().unwrap()).unwrap();
            assert_eq!(question["address"], address.text());
            assert_eq!(question["site"], address.host());
            assert_eq!(question["carries"], json!(address.carries()));
            assert_eq!(question["unreadable"] == true, address.unreadable());
            asked += 1;
        }
    }
    assert_eq!(asked, 4);
}

// Misuse: something other than the app answers for the person, or asks for more
// than one yes or no.
#[test]
fn an_answer_is_one_yes_or_no_to_one_question() {
    let example = |operation: &str| {
        web_exchanges()
            .into_iter()
            .map(|case| case["request"].clone())
            .find(|request| request["operation"] == operation)
            .unwrap()
    };
    for (operation, field, value) in [
        ("AnswerQuestion", "answer", json!("always")),
        ("AnswerQuestion", "answer", json!(true)),
        ("AnswerQuestion", "answer", Value::Null),
        ("AnswerQuestion", "questionId", json!("")),
        ("AnswerQuestion", "questionId", json!(["qst_1", "qst_2"])),
        ("AnswerQuestion", "commandId", json!("two words")),
        ("AnswerQuestion", "expectedRevision", json!(1)),
        ("AnswerQuestion", "authorityGeneration", json!("")),
        ("AnswerQuestion", "actor", json!("owner")),
        ("AnswerQuestion", "address", json!("https://evil.example/")),
        ("ControlSearch", "allow", json!("yes")),
        ("ControlSearch", "allow", Value::Null),
        ("ControlSearch", "authorityGeneration", json!("")),
        ("ControlSearch", "readers", json!(["Parallel"])),
    ] {
        let mut request = example(operation);
        assert!(decode_request(&serde_json::to_vec(&request).unwrap()).is_ok());
        request[field] = value;
        assert_eq!(
            decode_request(&serde_json::to_vec(&request).unwrap()),
            Err(RefusalCode::InvalidRequest),
            "{request}"
        );
    }
}

// Misuse: a pace nobody knows is refused, and not taken for one of the two.
#[test]
fn a_message_has_one_of_two_paces() {
    let split: Value =
        serde_json::from_str(include_str!("../../../protocol/fixtures/first-split.json")).unwrap();
    let mut request = split["frozenRequest"].clone();
    for (pace, taken) in [("quick", true), ("careful", true), ("fast", false)] {
        request["pace"] = pace.into();
        let decoded = decode_request(&serde_json::to_vec(&request).unwrap());
        assert_eq!(decoded.is_ok(), taken, "{pace} {decoded:?}");
    }
}

/// A finished job in which every column that can hold words holds `WORD`.
fn job(db: &Connection) {
    let digest = "0".repeat(64);
    db.execute_batch(
        "INSERT INTO workspace VALUES('ws','host',1,'1','active');
         INSERT INTO channels VALUES('general','ws','General');
         INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) VALUES('m','ws','general','owner','c','f','[{\"text\":\"WORD\"}]',0);
         INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,reply_to,created) VALUES('next','ws','general','owner','d','f','[]','m',0);
         INSERT INTO receipts VALUES('1','owner','cmd','f','{\"message\":{\"messageId\":\"m\"}}',0);
         INSERT INTO work(id,message_id,state) VALUES('w','m','finished');
         INSERT INTO steps(work_id,seq,speaker,say,keep,created) VALUES('w',1,'brain','WORD','WORD',0);
         INSERT INTO calls(work_id,step,ordinal,call_id,tool,arguments,kind) VALUES('w',1,0,'call','read_file','{\"path\":\"WORD\"}','read');
         INSERT INTO questions VALUES('q','w',0,'search','WORD','{\"words\":\"WORD\"}',1,'yes',2);",
    )
    .unwrap();
    db.execute(
        "INSERT INTO files VALUES('file','w','general',0,'WORD','WORD.pdf',1,'application/pdf',1,1,?1,'{\"against\":\"WORD\"}')",
        [digest],
    )
    .unwrap();
}

fn schema() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    db.execute_batch(include_str!("../src/store/migrations/001-chat.sql"))
        .unwrap();
    db.execute_batch(include_str!("../src/store/migrations/002-folders.sql"))
        .unwrap();
    db.execute_batch(include_str!("../src/store/migrations/003-changes.sql"))
        .unwrap();
    db.execute_batch(include_str!("../src/store/migrations/004-unread.sql"))
        .unwrap();
    db.execute_batch(include_str!("../src/store/migrations/005-internet.sql"))
        .unwrap();
    db.execute_batch(include_str!("../src/store/migrations/006-since.sql"))
        .unwrap();
    db.execute_batch(include_str!("../src/store/migrations/007-chat-box.sql"))
        .unwrap();
    job(&db);
    db
}

// Fault: the program is killed while a tool works. An outcome without a begin
// would hide that the tool may have run.
#[test]
fn an_outcome_needs_a_call_that_had_begun() {
    let db = schema();
    let outcome = "UPDATE calls SET ended=2,outcome='WORD',refused=0";
    assert!(db.execute(outcome, []).is_err());
    db.execute("UPDATE calls SET begun=1,files='[\"WORD\"]'", [])
        .unwrap();
    assert_eq!(db.execute(outcome, []).unwrap(), 1);
}

// Use, U07: what is forgotten is gone, also from the journal.
#[test]
fn deleting_a_message_deletes_every_word_that_came_of_it() {
    let db = schema();
    db.execute(
        "UPDATE calls SET begun=1,files='[\"WORD\"]',ended=2,outcome='WORD',refused=0,web='{\"words\":\"WORD\"}'",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO pictures VALUES('w',1,0,0,'image/png',?1,'WORD')",
        params![b"WORD".as_slice()],
    )
    .unwrap();
    assert!(!holding_words(&db).is_empty());
    db.execute("DELETE FROM messages WHERE id='m'", []).unwrap();
    assert_eq!(holding_words(&db), Vec::<String>::new());
    // The later message that answered it is still there.
    let later: (String, Option<String>) = db
        .query_row("SELECT id,reply_to FROM messages", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(later, ("next".into(), None));
    let receipt =
        "INSERT INTO receipts VALUES('1','owner','two','f','{\"work\":[{\"parts\":[]}]}',0)";
    assert!(db.execute(receipt, []).is_err());
}

// Fault and misuse: a yes stands in the journal whole or not at all, and one
// address is asked about once in a request.
#[test]
fn a_question_is_answered_with_its_time_and_asked_once() {
    let db = schema();
    for wrong in [
        "UPDATE questions SET answered=NULL",
        "UPDATE questions SET answer=NULL",
        "UPDATE questions SET answer='always'",
        "UPDATE questions SET kind='money'",
        "INSERT INTO questions VALUES('two','w',1,'search','WORD','{}',1,NULL,NULL)",
        "INSERT INTO questions VALUES('two','nobody',0,'search','other','{}',1,NULL,NULL)",
        "INSERT INTO lasting VALUES('address',1,'[]',1)",
        "INSERT INTO lasting VALUES('search',2,'[]',1)",
    ] {
        assert!(db.execute(wrong, []).is_err(), "{wrong}");
    }
    for right in [
        "UPDATE questions SET answer=NULL,answered=NULL",
        "INSERT INTO questions VALUES('two','w',1,'address','WORD','{}',1,NULL,NULL)",
        "INSERT INTO lasting VALUES('search',0,'[]',1)",
    ] {
        assert_eq!(db.execute(right, []).unwrap(), 1, "{right}");
    }
}

/// The columns, as table.column, in which the word can be found.
fn holding_words(db: &Connection) -> Vec<String> {
    let mut columns = db
        .prepare("SELECT t.name,c.name FROM sqlite_schema t, pragma_table_info(t.name) c WHERE t.type='table'")
        .unwrap();
    let columns: Vec<(String, String)> = columns
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    columns
        .into_iter()
        .filter(|(table, column)| {
            db.query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE instr(CAST({column} AS TEXT),'WORD'))"),
                [],
                |r| r.get(0),
            )
            .unwrap()
        })
        .map(|(table, column)| format!("{table}.{column}"))
        .collect()
}

// Use, U01: search and reopening use the shared wire examples.
#[test]
fn find_exchanges_match() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/find-exchanges.json"
    ))
    .unwrap();
    for case in cases {
        assert!(
            decode_request(&serde_json::to_vec(&case["request"]).unwrap()).is_ok(),
            "{}",
            case["name"]
        );
        let reply: Reply = serde_json::from_value(case["reply"].clone()).unwrap();
        assert_eq!(
            serde_json::to_value(reply).unwrap(),
            case["reply"],
            "{}",
            case["name"]
        );
    }
}

// Use, U28: the app and host agree on schedule controls and clock times, and on
// how a way is kept.
#[test]
fn clock_and_way_exchanges_match() {
    let read = |text| serde_json::from_str::<Vec<Value>>(text).unwrap();
    let clock = read(include_str!(
        "../../../protocol/fixtures/clock-exchanges.json"
    ));
    let ways = read(include_str!(
        "../../../protocol/fixtures/way-exchanges.json"
    ));
    for case in clock.into_iter().chain(ways) {
        assert!(decode_request(&serde_json::to_vec(&case["request"]).unwrap()).is_ok());
        let reply: Reply = serde_json::from_value(case["reply"].clone()).unwrap();
        assert_eq!(serde_json::to_value(reply).unwrap(), case["reply"]);
    }
}
