//! A tidied expense list whose total Sandy adds, prints, reads back and checks.
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::Point;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::text::{Font, TextDirection};
use sandy_core::ports::{
    Assignment, Cancellation, Clock, IdSource, UnixMillis, Worker, WorkerProposal, WorkerReply,
};
use sandy_core::protocol::Query;
use sandy_core::work::menu::{Proposal, format_rupiah};
use sandy_host::scripted::Scripted;
use sandy_host::work_loop::step;
use sandy_host::workspace::{Workspace, open_workspace_with_ids};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "common/upload.rs"]
#[allow(dead_code)]
mod upload;
use upload::{message, put};

const DECEMBER: &[u8] = include_bytes!("../../../tests/fixtures/expenses/december.csv");
const DESEMBER: &[u8] = include_bytes!("../../../tests/fixtures/expenses/desember.txt");
const TIDY: &str = "Tidy up this month's expenses from my file";

struct At;
impl Clock for At {
    fn now(&self) -> UnixMillis {
        UnixMillis(1_798_000_000_000)
    }
}
#[derive(Default)]
struct Ids(AtomicU64);
impl IdSource for Ids {
    fn id(&self, prefix: &str) -> std::io::Result<String> {
        Ok(format!("{prefix}{}", self.0.fetch_add(1, Ordering::SeqCst)))
    }
}
struct Desk {
    _temp: tempfile::TempDir,
    workspace: Workspace,
}
impl Desk {
    fn new(item: &str, file: &[u8], text: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let workspace = open_workspace_with_ids(temp.path(), At, Ids::default()).unwrap();
        let desk = Self {
            _temp: temp,
            workspace,
        };
        let reply = desk.send(&put(item, file, 0, file.len()));
        assert_eq!(reply["input"]["state"], "available", "{reply}");
        let reply = desk.send(&message("first", text, Some((item, file))));
        assert_eq!(reply["status"], "ok", "{reply}");
        desk
    }
    fn send(&self, request: &Value) -> Value {
        let session = self.workspace.local_session().unwrap();
        let bytes = serde_json::to_vec(request).unwrap();
        serde_json::to_value(self.workspace.submit(&session, &bytes)).unwrap()
    }
    fn run_with(&self, worker: &dyn Worker) {
        let mut steps = 0;
        while step(&self.workspace, &Scripted, worker).unwrap() {
            steps += 1;
            assert!(steps < 20, "the loop keeps reporting progress");
        }
    }
    fn run(&self) {
        self.run_with(&Scripted);
    }
    fn view(&self) -> Value {
        let query = Query::GetOverview {
            view_ref: "general".into(),
        };
        let session = self.workspace.local_session().unwrap();
        serde_json::to_value(self.workspace.query(&session, query)).unwrap()["view"].clone()
    }
    fn card(&self) -> Value {
        let view = self.view();
        assert!(view["results"][0].is_object(), "no file: {view}");
        view["results"][0].clone()
    }
}
fn key(file: &str) -> Value {
    let keys: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/expenses/keys.json")).unwrap();
    keys[file].clone()
}
fn check(card: &Value, name: &str) -> Value {
    card["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["name"] == name)
        .cloned()
        .unwrap_or_default()
}
fn total_check(outcome: &str, expected: &str, found: &str) -> Value {
    json!({"name":"total","outcome":outcome,"evidence":{"item":"Total","expected":expected,"found":found}})
}

#[test]
fn an_expense_file_becomes_a_list_with_a_checked_total() {
    let desk = Desk::new("december", DECEMBER, TIDY);
    desk.run();
    let card = desk.card();
    let total = key("december.csv")["total"].as_str().unwrap().to_owned();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["title"], "December");
    assert_eq!(card["total"], total.as_str(), "{card}");
    assert_eq!(check(&card, "total"), total_check("pass", &total, &total));
    assert_eq!(card["items"], 8);
    assert_eq!(card["changes"], json!([]));
    assert_eq!(card["source"]["othersMatch"], true);
}

#[test]
fn the_indonesian_sentence_gives_the_same() {
    for (item, file, fixture, text) in [
        (
            "desember",
            DESEMBER,
            "desember.txt",
            "Rapikan pengeluaran bulan ini dari file saya.",
        ),
        (
            "desember",
            DESEMBER,
            "desember.txt",
            "rapikan catatan pengeluaran saya",
        ),
        (
            "december",
            DECEMBER,
            "december.csv",
            "Tidy up this month\u{2019}s expenses from my file!",
        ),
        (
            "december",
            DECEMBER,
            "december.csv",
            "Tidy up my expense notes",
        ),
    ] {
        let desk = Desk::new(item, file, text);
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{text} {card}");
        assert_eq!(card["total"], key(fixture)["total"], "{text}");
        assert_eq!(card["items"], 8, "{text}");
        let language = if item == "desember" { "id" } else { "en" };
        assert_eq!(card["language"], language, "{text}");
    }
}

#[test]
fn a_correction_moves_the_total() {
    let desk = Desk::new("december", DECEMBER, TIDY);
    desk.run();
    desk.send(&message("second", "Change internet to 300,000", None));
    desk.run();
    let card = desk.card();
    assert_eq!(card["version"], "2", "{card}");
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["total"], "Rp2.610.000");
    assert_eq!(card["items"], 8);
    assert_eq!(card["changes"].as_array().unwrap().len(), 1);
    assert_eq!(card["changes"][0]["name"], "internet");
}

#[derive(Clone, Copy, Debug)]
enum Wrong {
    Sum,
    Missing,
    Hidden,
    Twice,
}
impl Worker for Wrong {
    fn run(&self, assignment: &Assignment, cancellation: &dyn Cancellation) -> WorkerReply {
        let WorkerReply::Proposal(honest) = Scripted.run(assignment, cancellation) else {
            return WorkerReply::Failed;
        };
        let total = assignment.total.unwrap();
        let mut list = assignment.base.clone();
        let output = match self {
            Self::Sum => sandy_host::files::menu_pdf::write_menu_pdf(&document(
                assignment,
                list,
                Some(sandy_core::work::menu::Rupiah(total.0 + 1)),
            ))
            .unwrap(),
            Self::Missing => {
                sandy_host::files::menu_pdf::write_menu_pdf(&document(assignment, list, None))
                    .unwrap()
            }
            Self::Twice => {
                let mut row = list.rows[0].clone();
                row.name = "Total".into();
                row.amount = total;
                list.rows.push(row);
                sandy_host::files::menu_pdf::write_menu_pdf(&document(
                    assignment,
                    list,
                    Some(total),
                ))
                .unwrap()
            }
            Self::Hidden => covered(assignment),
        };
        let output_digest = Sha256::digest(&output)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        WorkerReply::Proposal(WorkerProposal {
            proposal: Proposal {
                output_digest,
                ..honest.proposal
            },
            output,
        })
    }
}
fn document(
    assignment: &Assignment,
    list: sandy_core::work::menu::PriceList,
    total: Option<sandy_core::work::menu::Rupiah>,
) -> sandy_host::files::menu_pdf::MenuDocument {
    sandy_host::files::menu_pdf::MenuDocument {
        title: assignment.title.clone(),
        language: assignment.language.clone(),
        list,
        total,
    }
}
/// The right page, except that the total is printed in white.
fn covered(assignment: &Assignment) -> Vec<u8> {
    let font = Font::new(
        include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf")
            .to_vec()
            .into(),
        0,
    )
    .unwrap();
    let mut doc = Document::new();
    let mut page = doc.start_page_with(PageSettings::from_wh(595.276, 841.89).unwrap());
    let mut surface = page.surface();
    let mut draw = |surface: &mut krilla::surface::Surface<'_>, x, y, size, text: &str| {
        surface.draw_text(
            Point::from_xy(x, y),
            font.clone(),
            size,
            text,
            false,
            TextDirection::Auto,
        );
    };
    draw(&mut surface, 56.0, 90.0, 34.0, &assignment.title);
    let mut y = 130.0;
    for row in &assignment.base.rows {
        draw(&mut surface, 56.0, y, 17.0, &row.name);
        draw(&mut surface, 440.0, y, 17.0, &format_rupiah(row.amount));
        y += 30.0;
    }
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(255, 255, 255).into(),
        ..Default::default()
    }));
    draw(&mut surface, 56.0, y, 17.0, "Total");
    draw(
        &mut surface,
        440.0,
        y,
        17.0,
        &format_rupiah(assignment.total.unwrap()),
    );
    surface.finish();
    page.finish();
    doc.finish().unwrap()
}

#[test]
fn a_wrong_or_missing_total_is_never_checked() {
    let total = "Rp2.685.000";
    for (wrong, name, expected) in [
        (
            Wrong::Sum,
            "total",
            total_check("fail", total, "Rp2.685.001"),
        ),
        (Wrong::Missing, "total", total_check("fail", total, "")),
        (Wrong::Hidden, "total", total_check("fail", total, total)),
        (
            Wrong::Twice,
            "row_count",
            json!({"name":"row_count","outcome":"fail","evidence":{"expected":"8","found":"9"}}),
        ),
    ] {
        let desk = Desk::new("december", DECEMBER, TIDY);
        desk.run_with(&wrong);
        let card = desk.card();
        assert_ne!(card["state"], "checked", "{wrong:?} {card}");
        assert_eq!(check(&card, name), expected, "{wrong:?}");
    }
}

#[test]
fn a_total_already_in_the_file_is_not_added_twice() {
    let file = b"item,amount (Rp)\nelectricity,450000\ninternet,375000\nGrand  Total,825000\n";
    let desk = Desk::new("december", file, TIDY);
    desk.run();
    let card = desk.card();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["items"], 2);
    assert_eq!(card["total"], "Rp825.000");
}

#[test]
fn a_total_in_the_file_that_does_not_add_up_is_named() {
    let file = b"item,amount (Rp)\nelectricity,450000\ninternet,375000\njumlah,800000\n";
    let desk = Desk::new("december", file, TIDY);
    desk.run();
    let view = desk.view();
    let mut reply = view["replies"][0].clone();
    reply.as_object_mut().unwrap().remove("messageId");
    assert_eq!(
        reply,
        json!({"code":"file_unclear","name":"december.csv","reason":"total_in_file","stated":"Rp800.000","sum":"Rp825.000","scripted":true}),
        "{view}"
    );
    assert_eq!(view["work"], json!([]));
}

#[test]
fn a_sum_too_large_is_asked_not_wrapped() {
    let file = b"item,amount (Rp)\nhouse,18446744073709551615\nwater,1\n";
    let desk = Desk::new("december", file, TIDY);
    desk.run();
    let view = desk.view();
    assert_eq!(view["results"], json!([]), "{view}");
    assert_eq!(
        view["questions"][0]["detail"],
        json!({"code":"unclear_amount"})
    );
}

#[test]
fn a_list_without_a_total_has_the_same_checks_as_before() {
    let bakery = include_bytes!("../../../tests/fixtures/menu/bakery.csv");
    let desk = Desk::new("bakery", bakery, "Change banana bread to 48,000");
    desk.run();
    let card = desk.card();
    let names: Vec<_> = card["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| check["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "source_unchanged",
            "instruction_grounded",
            "proposal_matches_instruction",
            "page_count",
            "page_size",
            "title",
            "row_order",
            "names",
            "row_count",
            "amounts",
            "unchanged_rows",
            "visible_rows",
            "output_digest",
            "purpose"
        ]
    );
    assert!(card.get("total").is_none(), "{card}");
    assert_eq!(card["state"], "checked");
}
