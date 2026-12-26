//! What the parts of Sandy agreed on: the messages and the first schema.
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use rusqlite::{Connection, params};
use sandy_core::protocol::{Reply, decode_request};
use serde_json::Value;

// Owner: the app and the program read the same examples.
#[test]
fn chat_exchanges_are_what_the_program_speaks() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/chat-exchanges.json"
    ))
    .unwrap();
    for case in cases {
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
         INSERT INTO calls(work_id,step,ordinal,call_id,tool,arguments,kind) VALUES('w',1,0,'call','read_file','{\"path\":\"WORD\"}','read');",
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
        "UPDATE calls SET begun=1,files='[\"WORD\"]',ended=2,outcome='WORD',refused=0",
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
