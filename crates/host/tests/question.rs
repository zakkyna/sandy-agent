//! A question with ready answers, asked once and answered once.
use sandy_core::ports::{Clock, IdSource, UnixMillis};
use sandy_core::protocol::Query;
use sandy_core::work::menu::{MenuContext, ground_instruction};
use sandy_host::files::inspect_pdf::inspect_pdf;
use sandy_host::files::price_list::{DeclaredFormat, read_price_list};
use sandy_host::scripted::Scripted;
use sandy_host::work_loop::{read_next, step};
use sandy_host::workspace::{Workspace, open_workspace_with_ids};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "common/upload.rs"]
#[allow(dead_code)]
mod upload;
use upload::{message, put};

const BREADS: &[u8] = b"product,price (Rp)\nbread,30000\nbread,45000\nrolls,18000\n";
const BAKERY: &[u8] = include_bytes!("../../../tests/fixtures/menu/bakery.csv");
const EXPENSES: &[u8] = b"item,price (Rp)\nelectricity,350000\ninternet,275000\nwater,90000\n";

struct At;
impl Clock for At {
    fn now(&self) -> UnixMillis {
        UnixMillis(1_798_000_000_000)
    }
}
struct Ids;
impl IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Ok(format!("{prefix}{}", NEXT.fetch_add(1, Ordering::SeqCst)))
    }
}
struct Desk {
    temp: tempfile::TempDir,
    workspace: Workspace,
}
impl Desk {
    /// A desk that has carried out one request about `file`.
    fn new(file: &[u8], text: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let workspace = open_workspace_with_ids(temp.path(), At, Ids).unwrap();
        let desk = Self { temp, workspace };
        let reply = desk.send(&put("list", file, 0, file.len()));
        assert_eq!(reply["input"]["state"], "available", "{reply}");
        desk.send(&message("first", text, Some(("list", file))));
        desk.run();
        desk
    }
    fn reopen(self) -> Self {
        let Self { temp, workspace } = self;
        drop(workspace);
        let workspace = open_workspace_with_ids(temp.path(), At, Ids).unwrap();
        Self { temp, workspace }
    }
    fn send(&self, request: &Value) -> Value {
        let session = self.workspace.local_session().unwrap();
        let bytes = serde_json::to_vec(request).unwrap();
        serde_json::to_value(self.workspace.submit(&session, &bytes)).unwrap()
    }
    fn say(&self, command: &str, text: &str) {
        let reply = self.send(&message(command, text, None));
        assert_eq!(reply["status"], "ok", "{command} {reply}");
    }
    fn run(&self) {
        let mut steps = 0;
        while step(&self.workspace, &Scripted, &Scripted).unwrap() {
            steps += 1;
            assert!(steps < 20, "the loop keeps reporting progress");
        }
    }
    fn view(&self) -> Value {
        let query = Query::GetOverview {
            view_ref: "general".into(),
        };
        let session = self.workspace.local_session().unwrap();
        serde_json::to_value(self.workspace.query(&session, query)).unwrap()["view"].clone()
    }
    /// The only open question.
    fn question(&self) -> Value {
        let view = self.view();
        assert_eq!(view["questions"].as_array().unwrap().len(), 1, "{view}");
        view["questions"][0].clone()
    }
    fn choices(&self) -> Vec<Value> {
        let detail = self.question()["detail"].clone();
        detail["choices"].as_array().cloned().unwrap_or_default()
    }
    /// What the app sends when a ready answer is tapped.
    fn answer(&self, command: &str, choice: &Value) -> Value {
        let work = self.view()["work"][0].clone();
        json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":command,"authorityGeneration":"1","directionRef":work["workId"],"expectedRevision":work["revision"],"scopeRef":work["scopeRef"],"change":choice["change"]})
    }
    fn tap(&self, command: &str, index: usize) {
        let request = self.answer(command, &self.choices()[index]);
        let reply = self.send(&request);
        assert_eq!(reply["status"], "ok", "{command} {reply}");
        self.run();
    }
    fn results(&self) -> i64 {
        rusqlite::Connection::open(self.temp.path().join("state/workspace.db"))
            .unwrap()
            .query_row("SELECT count(*) FROM results", [], |r| r.get(0))
            .unwrap()
    }
    /// The amounts in the newest file, read independently.
    fn amounts(&self) -> Vec<String> {
        let view = self.view();
        let card = view["results"][0].clone();
        assert!(card.is_object(), "no file: {view}");
        let mut bytes = Vec::new();
        loop {
            let reply = self.send(&json!({"protocol":{"major":1,"minor":0},"operation":"ReadArtifact","resultId":card["resultId"],"version":card["version"],"offset":bytes.len(),"length":4096}));
            let chunk = decode(reply["data"].as_str().unwrap_or_else(|| panic!("{reply}")));
            let done = chunk.len() < 4096;
            bytes.extend(chunk);
            if done {
                break;
            }
        }
        let document = inspect_pdf(&bytes).unwrap();
        document.rows.iter().map(|row| row.amount.clone()).collect()
    }
}
fn decode(data: &str) -> Vec<u8> {
    let (mut out, mut n, mut bits) = (Vec::new(), 0u32, 0);
    for c in data.bytes().filter(|c| *c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        n = (n << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    out
}
fn row_choice(row: u32, name: &str, amount: &str, text: &str) -> Value {
    json!({"choiceId":format!("row_{row}"),"name":name,"row":row,"amount":amount,"change":{"kind":"text_choice","text":text}})
}

#[test]
fn one_answer_picks_the_size_and_resumes_once() {
    let desk = Desk::new(BREADS, "Change bread to 48,000");
    let detail = desk.question()["detail"].clone();
    assert_eq!(detail["code"], "duplicate_name", "{detail}");
    assert_eq!(
        detail["choices"],
        json!([
            row_choice(1, "bread", "Rp30.000", "change bread #1 to 48,000"),
            row_choice(2, "bread", "Rp45.000", "change bread #2 to 48,000"),
        ])
    );
    let first = desk.answer("answer", &desk.choices()[1]);
    let other = desk.answer("other", &desk.choices()[0]);
    let receipt = desk.send(&first);
    assert_eq!(receipt["status"], "ok", "{receipt}");
    desk.run();
    assert_eq!(desk.amounts(), ["Rp30.000", "Rp48.000", "Rp18.000"]);
    assert_eq!(desk.view()["questions"], json!([]));
    assert_eq!(desk.send(&first), receipt);
    desk.run();
    assert_eq!(desk.results(), 1);
    assert_eq!(desk.send(&other)["code"], "conflict");
}

#[test]
fn a_missing_item_offers_the_items_of_the_file() {
    let list = read_price_list(EXPENSES, "expenses", "1", DeclaredFormat::default()).unwrap();
    let context = MenuContext {
        original: list,
        approved: None,
        confirmed: Vec::new(),
    };
    for (text, offered) in [
        ("Change rent to 400,000", "change {} to 400,000"),
        ("Ubah sewa jadi 400.000", "ubah {} jadi 400.000"),
    ] {
        let desk = Desk::new(EXPENSES, text);
        let expected: Vec<_> = [
            ("electricity", "Rp350.000"),
            ("internet", "Rp275.000"),
            ("water", "Rp90.000"),
        ]
        .into_iter()
        .zip(1..)
        .map(|((name, amount), row)| row_choice(row, name, amount, &offered.replace("{}", name)))
        .collect();
        assert_eq!(desk.choices(), expected, "{text}");
        for choice in desk.choices() {
            let offered = choice["change"]["text"].as_str().unwrap();
            assert!(ground_instruction(offered, &context).is_ok(), "{offered}");
        }
    }
}

#[test]
fn a_long_list_offers_nothing_rather_than_a_part() {
    let long = b"item,price (Rp)\na,1000\nb,1000\nc,1000\nd,1000\ne,1000\nf,1000\ng,1000\n";
    let desk = Desk::new(long, "Change rent to 2,000");
    assert_eq!(
        desk.question()["detail"],
        json!({"code":"missing_product","named":"rent"})
    );
}

#[test]
fn an_unclear_base_offers_both_amounts() {
    let desk = Desk::new(BAKERY, "Change banana bread to 48,000");
    desk.say("raise", "Raise banana bread by 10%");
    desk.run();
    let base = |id: &str, amount: &str, selector: &str| json!({"choiceId":id,"name":"banana bread","amount":amount,"change":{"kind":"text_choice","text":format!("raise banana bread by 10% {selector}")}});
    assert_eq!(
        desk.choices(),
        [
            base("original", "Rp45.000", "original"),
            base("approved", "Rp48.000", "last approved")
        ]
    );
    desk.tap("answer", 0);
    assert_eq!(desk.amounts()[0], "Rp49.500");
}

// U24: the same, written politely.
#[test]
fn a_polite_sentence_still_offers_ready_answers() {
    let desk = Desk::new(BAKERY, "Change banana bread to 48,000");
    desk.say("raise", "Please raise banana bread by 10%, please");
    desk.run();
    assert_eq!(desk.choices().len(), 2, "{}", desk.question());
}

#[test]
fn a_question_and_its_choices_survive_a_restart() {
    let desk = Desk::new(BREADS, "Change bread to 48,000");
    let question = desk.question();
    let desk = desk.reopen();
    desk.run();
    assert_eq!(desk.question(), question);
    desk.tap("answer", 0);
    assert_eq!(desk.amounts(), ["Rp48.000", "Rp45.000", "Rp18.000"]);
}

#[test]
fn an_answer_after_stop_changes_nothing() {
    let desk = Desk::new(BREADS, "Change bread to 48,000");
    let answer = desk.answer("answer", &desk.choices()[0]);
    let work = desk.view()["work"][0].clone();
    let stopped = desk.send(&json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"stop","authorityGeneration":"1","workId":work["workId"],"expectedRevision":work["revision"],"control":"stop"}));
    assert_eq!(stopped["status"], "ok", "{stopped}");
    assert_eq!(desk.view()["questions"], json!([]));
    assert_eq!(desk.send(&answer)["code"], "conflict");
    desk.run();
    assert_eq!(desk.results(), 0);
    assert_eq!(desk.view()["work"][0]["state"], "stopped");
}

#[test]
fn two_rows_with_one_name_keep_their_own_changes() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = open_workspace_with_ids(temp.path(), At, Ids).unwrap();
    let desk = Desk { temp, workspace };
    desk.send(&put("list", BREADS, 0, BREADS.len()));
    desk.send(&message(
        "first",
        "Change bread #1 to 31,000",
        Some(("list", BREADS)),
    ));
    assert!(read_next(&desk.workspace, &Scripted).unwrap());
    // Both wait for the first version, so neither may replace the other.
    desk.say("second", "Change bread #2 to 46,000");
    desk.run();
    assert_eq!(desk.amounts(), ["Rp31.000", "Rp46.000", "Rp18.000"]);

    let desk = Desk::new(
        BREADS,
        "Raise bread #1 by 1,000 and raise bread #2 by 1,000",
    );
    assert_eq!(desk.amounts(), ["Rp31.000", "Rp46.000", "Rp18.000"]);
    desk.say("narrow", "Only for bread #2");
    desk.run();
    assert_eq!(desk.amounts(), ["Rp30.000", "Rp46.000", "Rp18.000"]);
}

#[test]
fn a_name_that_really_ends_in_a_number_sign_wins() {
    let file = b"product,price (Rp)\nbread #2,10000\nbread,20000\nbread,30000\n";
    let desk = Desk::new(file, "Change bread #2 to 11,000");
    assert_eq!(desk.amounts(), ["Rp11.000", "Rp20.000", "Rp30.000"]);
}

#[test]
fn question_fixture_matches_the_host() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../protocol/fixtures/question-overview.json"
    ))
    .unwrap();
    let desk = Desk::new(BREADS, "Change bread to 48,000");
    let view = desk.view();
    let request = desk.answer("answer", &desk.choices()[1]);
    let (work, question) = (&view["work"][0], &view["questions"][0]);
    let named = [
        (&work["workId"], "work"),
        (&work["messageId"], "message"),
        (&work["revision"], "revision"),
        (&work["scopeRef"], "scope"),
        (&question["questionId"], "question"),
    ];
    let stable = |value: &Value| {
        let mut text = value.to_string();
        for (id, name) in named {
            text = text.replace(&id.to_string(), &format!("\"{name}\""));
        }
        serde_json::from_str::<Value>(&text).unwrap()
    };
    for field in ["questions", "work"] {
        assert_eq!(stable(&view[field]), cases[0]["reply"]["view"][field]);
    }
    assert_eq!(stable(&request), cases[1]["request"]);
    assert_eq!(desk.send(&request)["status"], "ok");
}

// Use: two items share a name, and the answer is the one that already costs
// that.
#[test]
fn choosing_the_item_that_already_has_the_price_makes_no_new_version() {
    let desk = Desk::new(
        b"produk,harga (Rp)\nkerupuk,2000\nkerupuk,3000\n",
        "buatkan pdf daftar harga",
    );
    desk.say("second", "kerupuk jadi 2rb");
    desk.run();
    desk.tap("third", 0);
    let desk = desk.reopen();
    desk.run();
    let view = desk.view();
    assert_eq!(desk.results(), 1, "{view}");
    assert_eq!(view["questions"], json!([]), "{view}");
    assert_eq!(view["work"][0]["state"], "finished", "{view}");
    let asked = view["messages"].as_array().unwrap().last().unwrap();
    let answer = &view["replies"][0];
    assert_eq!(
        (&answer["code"], &answer["name"], &answer["amount"]),
        (&json!("already"), &json!("kerupuk"), &json!("Rp2.000")),
        "{view}"
    );
    assert_eq!(answer["messageId"], asked["messageId"], "{view}");

    // The list goes on from where it stood.
    desk.say("fourth", "kerupuk jadi 4rb");
    desk.run();
    desk.tap("fifth", 1);
    assert_eq!(desk.results(), 2);
    assert_eq!(desk.amounts(), ["Rp2.000", "Rp4.000"]);
}
