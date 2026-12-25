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
    temp: tempfile::TempDir,
    workspace: Workspace,
}
impl Desk {
    fn new(item: &str, file: &[u8], text: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let workspace = open_workspace_with_ids(temp.path(), At, Ids::default()).unwrap();
        let desk = Self { temp, workspace };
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
        include_bytes!("../assets/fonts/Roboto-Regular.ttf")
            .to_vec()
            .into(),
        0,
    )
    .unwrap();
    let mut doc = Document::new();
    let mut page = doc.start_page_with(PageSettings::from_wh(595.276, 841.89).unwrap());
    let mut surface = page.surface();
    let draw = |surface: &mut krilla::surface::Surface<'_>, x, y, size, text: &str| {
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
    // A sheet with its own total line, and typed notes that end in one.
    for file in [
        &b"item,amount (Rp)\nelectricity,450000\ninternet,375000\nGrand  Total,825000\n"[..],
        b"electricity Rp450.000\ninternet Rp375.000\nTotal: Rp825.000\n",
    ] {
        let desk = Desk::new("december", file, TIDY);
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{card}");
        assert_eq!(card["items"], 2, "{card}");
        assert_eq!(card["total"], "Rp825.000");
    }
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

// Use: an expense table with a count beside the price of one, as shops keep it.
#[test]
fn a_counted_list_adds_the_line_totals_never_the_unit_prices() {
    // The last column may be headed with or without the currency.
    for file in [
        "keterangan,qty,harga (Rp),jumlah (Rp)\nsabun,3,5000,15000\nberas,2,70000,140000\n",
        "item,qty,price (Rp),amount (Rp)\nsoap,3,5000,15000\nrice,2,70000,140000\n",
        "nama,qty,harga (Rp),jumlah\nsabun,3,5000,15000\nberas,2,70000,140000\n",
        "nama,qty,harga,jumlah\nsabun,3,Rp5000,Rp15000\nberas,2,Rp70000,Rp140000\n",
        "item,qty,price (Rp),amount\nsoap,3,5000,15000\nrice,2,70000,140000\n",
        // A laundry bill, by the kilo.
        "keterangan,berat,harga (Rp),jumlah\ncuci kering,\"2,5 kg\",7000,17500\ncuci setrika,3 kg,10000,30000\nselimut,1 pcs.,107500,107500\n",
        // A rental, by the day.
        "keterangan,hari,harga (Rp),jumlah (Rp)\nsewa tenda,1,150000,150000\nsewa kursi,5,1000,5000\n",
        // A delivery fee or a bed cover has no count.
        "nama,qty,harga (Rp),jumlah\nsabun,3,5000,15000\nberas,2,65000,130000\nongkir,,10000,10000\n",
        "keterangan,berat,harga (Rp),jumlah\ncuci kering,3 kg,7000,21000\nbed cover,-,134000,134000\n",
        // A market list with half a kilo.
        "nama,qty,harga (Rp),jumlah\ncabai,1/2 kg,30000,15000\nberas,2,70000,140000\n",
        // The usual headings of an Indonesian nota.
        "nama barang,qty,harga,jumlah\nsabun,3,Rp5000,Rp15000\nberas,2,Rp70000,Rp140000\n",
        "nama barang,qty,harga satuan,jumlah harga\nsabun,3,Rp5000,Rp15000\nberas,2,Rp70000,Rp140000\n",
        "nama,qty,harga satuan (Rp),total (Rp)\nsabun,3,5000,15000\nberas,2,70000,140000\n",
        "nama,qty,harga satuan (IDR),jumlah harga (IDR)\nsabun,3,5000,15000\nberas,2,70000,140000\n",
        "nama,qty,harga (Rp),jumlah harga (Rp)\nsabun,3,5000,15000\nberas,2,70000,140000\n",
        "nama,qty,harga (Rp),total harga (Rp)\nsabun,3,5000,15000\nberas,2,70000,140000\n",
    ] {
        let desk = Desk::new(
            "december",
            file.as_bytes(),
            "rapikan catatan pengeluaran saya",
        );
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{file} {card}");
        assert_eq!(card["total"], "Rp155.000", "{file}");
    }
}

// Use: a nota with a discount on one line, and a sheet that calls the count
// "amount" beside the unit.
#[test]
fn a_column_that_is_not_the_count_times_the_price_is_no_line_total() {
    for file in [
        "nama,qty,harga (Rp),jumlah\nsabun,3,5000,15000\nberas,2,70000,130000\n",
        "item,amount,unit,price (Rp)\nsoap,3,pcs,5000\nrice,2,kg,70000\n",
    ] {
        assert_eq!(
            refused(file.as_bytes(), "rapikan catatan pengeluaran saya"),
            "no_line_totals",
            "{file}"
        );
    }
}

// Use: rentals by the day, fees by the month and laundry by the kilo, where
// nothing says what each line comes to.
#[test]
fn a_price_per_day_month_or_kilo_is_not_added_once() {
    for file in [
        "keterangan,hari,harga (Rp)\nsewa tenda,3,150000\n",
        "keterangan,hari,harga (Rp)\nsewa tenda,3 hari,150000\n",
        "item,day,price (Rp)\ntent hire,3,150000\n",
        "keterangan,bulan,harga (Rp)\niuran sampah,3,25000\n",
        "item,month,price (Rp)\ngym,3,200000\n",
        "keterangan,berat,harga (Rp)\ncuci kering,3 kg,7000\n",
        "item,weight,price (Rp)\nwash and fold,3 kg,7000\n",
    ] {
        assert_eq!(
            refused(file.as_bytes(), "rapikan catatan pengeluaran saya"),
            "no_line_totals",
            "{file}"
        );
    }
}

/// The answer to a file that nothing was made of.
fn refused(file: &[u8], text: &str) -> String {
    let desk = Desk::new("december", file, text);
    desk.run();
    let view = desk.view();
    assert_eq!(view["work"], json!([]), "{view}");
    assert_eq!(view["results"], json!([]), "{view}");
    view["replies"][0]["reason"]
        .as_str()
        .unwrap_or_else(|| view["replies"][0]["code"].as_str().unwrap())
        .to_owned()
}

// Use: the same table without a column for what each line comes to.
#[test]
fn a_counted_list_without_line_totals_is_not_added_up() {
    let file = b"nama,jumlah,harga (Rp)\nsabun,3,5000\nberas,2,70000\n";
    assert_eq!(
        refused(file, "rapikan catatan pengeluaran saya"),
        "no_line_totals"
    );
}

// Use: a stock or price sheet whose count column is called jumlah or amount.
#[test]
fn a_price_wins_over_a_count_called_jumlah_or_amount() {
    for (file, text) in [
        (
            &b"nama,jumlah,harga (Rp)\nsabun,3,5000\nberas,2,70000\n"[..],
            "buat pdf daftar harga",
        ),
        (
            b"item,amount,price (Rp)\nsoap,3,5000\nrice,2,70000\n",
            "make a price list",
        ),
    ] {
        let desk = Desk::new("december", file, text);
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{card}");
        assert_eq!(card["items"], 2, "{card}");
        assert!(card.get("total").is_none(), "{card}");
    }
}

// Use: the other names people give the last line of their own sheet.
#[test]
fn a_total_line_under_another_name_is_not_added_again() {
    for name in [
        "Jumlah total",
        "Total belanja",
        "Total keseluruhan",
        "TOTAL BULAN INI",
        "Total (Rp)",
        "Total =",
        "Subtotal",
    ] {
        let file = format!("keterangan,jumlah (Rp)\nlistrik,400000\nair,100000\n{name},500000\n");
        let desk = Desk::new(
            "december",
            file.as_bytes(),
            "rapikan catatan pengeluaran saya",
        );
        desk.run();
        let card = desk.card();
        assert_eq!(card["items"], 2, "{name} {card}");
        assert_eq!(card["total"], "Rp500.000", "{name}");
    }
}

// Use: one sheet that keeps several months.
#[test]
fn other_months_are_not_presented_as_this_month() {
    let file = b"date,description,amount (Rp)\n2026-11-03,rent,400000\n2026-11-20,school,900000\n2026-12-02,groceries,375000\n";
    assert_eq!(refused(file, TIDY), "several_months");
    let file =
        b"tanggal,keterangan,jumlah (Rp)\n30/11/2026,listrik,400000\n02/12/2026,air,100000\n";
    assert_eq!(
        refused(file, "rapikan pengeluaran bulan ini"),
        "several_months"
    );
    // One month, or no word about the month, is added up.
    let one = b"tanggal,keterangan,jumlah (Rp)\n01/12/2026,listrik,400000\n15/12/2026,air,100000\n";
    for (file, text) in [
        (&one[..], "rapikan pengeluaran bulan ini"),
        (&file[..], "rapikan catatan pengeluaran saya"),
    ] {
        let desk = Desk::new("december", file, text);
        desk.run();
        assert_eq!(desk.card()["total"], "Rp500.000", "{text}");
    }
}

// Use: dates in numbers only, which a person in the US reads month first.
#[test]
fn this_month_needs_one_month_however_the_numbers_are_read() {
    let file = b"date,description,amount (Rp)\n11/1/2026,rent,400000\n12/1/2026,school,100000\n";
    assert_eq!(refused(file, TIDY), "several_months");
    let desk = Desk::new(
        "december",
        file,
        "rapikan catatan pengeluaran saya bulan ini",
    );
    desk.run();
    assert_eq!(desk.card()["total"], "Rp500.000");
}

// Use: a file shared without words that no button could turn into a list.
#[test]
fn an_unreadable_file_without_words_is_named_at_once() {
    assert_eq!(refused(b"PK\x03\x04\xff\xfe", ""), "unsupported_format");
}

// Use: the headings shops give their count column.
#[test]
fn a_count_under_any_heading_is_not_ignored() {
    for heading in [
        "banyaknya",
        "pcs",
        "unit",
        "Qty.",
        "jumlah barang",
        "jumlah (pcs)",
        "kuantiti",
        "porsi",
        // "number of" in an English order or quotation sheet.
        "no. of items",
        "# of items",
        "# Items",
        "No. Pax",
        // A shopping list.
        "beli",
    ] {
        for (soap, rice) in [("3", "2 kg"), ("1/2 kg", "2 kg"), ("1/2", "1/4")] {
            let file =
                format!("keterangan,{heading},harga (Rp)\nsabun,{soap},5000\nberas,{rice},70000\n");
            assert_eq!(
                refused(file.as_bytes(), "rapikan catatan pengeluaran saya"),
                "no_line_totals",
                "{heading} {soap}"
            );
        }
    }
    // A row number, a date or a note is not a count.
    let file = b"no,waktu,keterangan,catatan,harga (Rp)\n1,1/12/2026,sabun,warung,5000\n2,2/12/2026,beras,,70000\n";
    let desk = Desk::new("december", file, "rapikan catatan pengeluaran saya");
    desk.run();
    assert_eq!(desk.card()["total"], "Rp75.000");
}

// Use: a sheet that keeps a running total beside each expense.
#[test]
fn a_running_total_is_not_added_up() {
    for heading in ["total (Rp)", "jumlah (Rp)"] {
        let file =
            format!("keterangan,harga (Rp),{heading}\nlistrik,400000,400000\nair,100000,500000\n");
        let desk = Desk::new(
            "december",
            file.as_bytes(),
            "rapikan catatan pengeluaran saya",
        );
        desk.run();
        assert_eq!(desk.card()["total"], "Rp500.000", "{heading}");
    }
    // A column that is neither the running sum nor the price is not guessed at.
    let file = b"keterangan,harga (Rp),total (Rp)\nsabun,5000,15000\nberas,70000,140000\n";
    assert_eq!(
        refused(file, "rapikan catatan pengeluaran saya"),
        "no_line_totals"
    );
}

// Use: one month, with the dates as phones and spreadsheets write them.
#[test]
fn one_month_is_read_from_any_usual_date() {
    for (first, second) in [
        ("12/1/2026", "12/15/2026"),
        ("\"Selasa, 1 Des 2026\"", "\"Rabu, 2 Des 2026\""),
        ("\"Tue, Dec 1 2026\"", "\"Wed, Dec 2 2026\""),
    ] {
        let file =
            format!("date,description,amount (Rp)\n{first},rent,400000\n{second},school,100000\n");
        let desk = Desk::new("december", file.as_bytes(), TIDY);
        desk.run();
        assert_eq!(desk.card()["total"], "Rp500.000", "{first}");
    }
    // A day past 12 says that the month is written first.
    let file = b"date,description,amount (Rp)\n11/1/2026,rent,400000\n12/15/2026,school,100000\n";
    assert_eq!(refused(file, TIDY), "several_months");
}

// Use: a fruit shop whose name starts with Total. On the last line it cannot be
// told from the file's own total, so it is asked about.
#[test]
fn a_shop_called_total_is_an_expense_before_the_last_line() {
    let file = b"keterangan,jumlah (Rp)\nTotal Buah Segar,85000\nlistrik,400000\n";
    let desk = Desk::new("december", file, "rapikan catatan pengeluaran saya");
    desk.run();
    let card = desk.card();
    assert_eq!(card["items"], 2, "{card}");
    assert_eq!(card["total"], "Rp485.000", "{card}");
    let file = b"keterangan,jumlah (Rp)\nlistrik,400000\nTotal Buah Segar,85000\n";
    assert_eq!(
        refused(file, "rapikan catatan pengeluaran saya"),
        "total_in_file"
    );
}

// Use: a sheet whose own total is named after the month, and is out of date.
#[test]
fn a_last_line_called_total_that_does_not_add_up_is_named() {
    for name in [
        "Total Desember",
        "Total Des",
        "Total biaya",
        "Total pengeluaran Desember 2026",
    ] {
        let file = format!(
            "keterangan,jumlah (Rp)\nsewa,1500000\nlistrik,400000\nair,100000\n{name},500000\n"
        );
        let desk = Desk::new(
            "december",
            file.as_bytes(),
            "rapikan catatan pengeluaran saya",
        );
        desk.run();
        let view = desk.view();
        let reply = &view["replies"][0];
        assert_eq!(reply["reason"], "total_in_file", "{name} {view}");
        assert_eq!(reply["stated"], "Rp500.000", "{name}");
        assert_eq!(reply["sum"], "Rp2.000.000", "{name}");
    }
}

// Use: a month kept by week, each week with its own sum, and the word "total"
// at the end of the name.
#[test]
fn sums_inside_a_file_are_not_added_again() {
    let file = b"keterangan,jumlah (Rp)\nberas,70000\nsabun,5000\nSubtotal minggu 1,75000\nlistrik,400000\nair,100000\nJumlah,500000\nBelanja total,575000\n";
    let desk = Desk::new("december", file, "rapikan catatan pengeluaran saya");
    desk.run();
    let card = desk.card();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["items"], 4, "{card}");
    assert_eq!(card["total"], "Rp575.000", "{card}");
    // A sum that is wrong inside the file is named, not added.
    let file = b"keterangan,jumlah (Rp)\nberas,70000\nsabun,5000\nSubtotal,80000\nlistrik,400000\n";
    assert_eq!(
        refused(file, "rapikan catatan pengeluaran saya"),
        "total_in_file"
    );
}

// Use: how people write a count in their own sheet.
#[test]
fn a_count_heading_decides_whatever_the_cells_look_like() {
    for (first, second) in [
        ("3 pcs.", "2 kg."),
        ("3\u{d7}", "2\u{d7}"),
        ("x3", "x2"),
        ("1/2 kg", "2"),
    ] {
        let file =
            format!("keterangan,banyaknya,harga (Rp)\nsabun,{first},5000\nberas,{second},70000\n");
        assert_eq!(
            refused(file.as_bytes(), "rapikan catatan pengeluaran saya"),
            "no_line_totals",
            "{first}"
        );
    }
}

// Use: sheets with a size, a year or a day beside each price.
#[test]
fn a_column_that_names_something_else_is_no_count() {
    for file in [
        "keterangan,ukuran,harga (Rp)\nsabun,250 ml,5000\nberas,5 kg,70000\n",
        "keterangan,tahun,harga (Rp)\nsabun,2026,5000\nberas,2026,70000\n",
        "hari,keterangan,harga (Rp)\n1 Des,sabun,5000\n2 Des,beras,70000\n",
        "hari,keterangan,harga (Rp)\nSenin,sabun,5000\nSelasa,beras,70000\n",
        "hari,keterangan,harga (Rp)\n1/12,sabun,5000\n2/12,beras,70000\n",
        "waktu,keterangan,harga (Rp)\n1/12,sabun,5000\n2/12,beras,70000\n",
        "No. Nota,keterangan,harga (Rp)\n1023,sabun,5000\n1187,beras,70000\n",
        "No. Urut,keterangan,harga (Rp)\n1,sabun,5000\n2,beras,70000\n",
    ] {
        let desk = Desk::new(
            "december",
            file.as_bytes(),
            "rapikan catatan pengeluaran saya",
        );
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{file} {card}");
        assert_eq!(card["total"], "Rp75.000", "{file}");
    }
}

// Use: "Rp." with its dot, in a table and in plain lines.
#[test]
fn rupiah_with_a_dot_is_read_from_a_file() {
    for file in [
        &b"keterangan,harga (Rp)\nsabun,Rp. 5.000\nberas,Rp.70.000\n"[..],
        b"sabun Rp. 5.000\nberas Rp.70.000\n",
    ] {
        let desk = Desk::new("december", file, "rapikan catatan pengeluaran saya");
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{card}");
        assert_eq!(card["total"], "Rp75.000", "{card}");
    }
}

/// The finished file of the card.
fn pdf_of(desk: &Desk, card: &Value) -> sandy_host::files::inspect_pdf::ObservedDocument {
    let digest = card["artifact"]["digest"].as_str().unwrap();
    let bytes = std::fs::read(desk.temp.path().join("files/objects").join(digest)).unwrap();
    sandy_host::files::inspect_pdf::inspect_pdf(&bytes).unwrap()
}

// Use: a month of spending, which fills more than one page. Forty-one lines
// leave no room for the total under them.
#[test]
fn a_month_of_60_expenses_has_its_total_on_the_last_page() {
    for (lines, total) in [(41, "Rp1.025.000"), (60, "Rp1.500.000")] {
        let mut file = String::from("keterangan,jumlah (Rp)\n");
        for day in 1..=lines {
            file.push_str(&format!("belanja dapur {day},25000\n"));
        }
        let desk = Desk::new(
            "pengeluaran",
            file.as_bytes(),
            "rapikan catatan pengeluaran saya",
        );
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{card}");
        assert_eq!(card["items"], lines);
        assert_eq!(card["total"], total);
        assert_eq!(card["pages"], 2, "{card}");
        let pages = pdf_of(&desk, &card).row_pages;
        assert_eq!(pages.len(), lines + 1);
        // The total is last, on page 2, and not alone there.
        assert_eq!(pages[pages.len() - 2..], [2, 2], "{lines}");
    }
}

/// A warung's menu of 120 dishes, with the price of each.
fn warung() -> (String, Vec<String>) {
    let dishes = [
        "nasi goreng",
        "mie goreng",
        "mie rebus",
        "nasi uduk",
        "ayam geprek",
        "es teh",
        "es jeruk",
        "kopi hitam",
        "soto ayam",
        "bubur ayam",
        "gado-gado",
        "pisang goreng",
    ];
    let kinds = [
        "biasa", "telur", "keju", "bakso", "sosis", "seafood", "pedas", "jumbo", "kornet", "susu",
    ];
    let names: Vec<String> = dishes
        .iter()
        .flat_map(|dish| kinds.iter().map(move |kind| format!("{dish} {kind}")))
        .collect();
    let file = names
        .iter()
        .fold(String::from("menu,harga (Rp)\n"), |file, name| {
            file + name + ",12000\n"
        });
    (file, names)
}

// Use: an ordinary price list of 120 dishes, and a price change further down.
#[test]
fn a_list_of_120_items_is_checked_on_every_page() {
    let (file, names) = warung();
    let desk = Desk::new("warung", file.as_bytes(), "buatkan pdf daftar harga");
    desk.run();
    let card = desk.card();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["pages"], 3, "{card}");
    let read = pdf_of(&desk, &card);
    let printed: Vec<&str> = read.rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(printed, names);
    assert!(read.rows.iter().all(|row| row.visible));

    let reply = desk.send(&message("second", "es teh biasa jadi 6rb", None));
    assert_eq!(reply["status"], "ok", "{reply}");
    desk.run();
    let card = desk.card();
    assert_eq!(card["version"], "2", "{card}");
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["pages"], 3);
    let change = &card["changes"][0];
    assert_eq!(change["name"], "es teh biasa", "{card}");
    assert_eq!(change["after"], "Rp6.000");
    assert_eq!(change["page"], 2, "{card}");
    assert!(change["at"].is_array(), "{card}");
}

// Use: a bank app's long transfer description.
#[test]
fn a_long_name_takes_more_lines() {
    let name = "transfer untuk keperluan rumah tangga ".repeat(5);
    let name = name.trim_end();
    for lines in [1, 30] {
        let mut file = String::from("keterangan,jumlah (Rp)\n");
        for _ in 0..lines {
            file.push_str(&format!("{name},10000\n"));
        }
        let desk = Desk::new(
            "pengeluaran",
            file.as_bytes(),
            "rapikan catatan pengeluaran saya",
        );
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{lines} {card}");
        let read = pdf_of(&desk, &card);
        assert_eq!(read.rows.len(), lines + 1);
        assert!(
            read.rows[..lines].iter().all(|row| row.name == name),
            "{:?}",
            read.rows[0].name
        );
    }
}

impl Desk {
    /// The next sentence in the chat.
    fn say(&self, command: &str, text: &str) {
        let reply = self.send(&message(command, text, None));
        assert_eq!(reply["status"], "ok", "{reply}");
        self.run();
    }
    fn answers(&self) -> Vec<Value> {
        self.view()["replies"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }
}

fn amounts(desk: &Desk, card: &Value) -> Vec<String> {
    let read = pdf_of(desk, card);
    read.rows
        .iter()
        .map(|row| format!("{} {}", row.name, row.amount))
        .collect()
}

// Use: a month of spending with a sum after each group, and changes further down.
#[test]
fn a_price_after_a_subtotal_is_changed() {
    let file = b"keterangan,jumlah (Rp)\nberas,70000\nsabun,5000\nSubtotal dapur,75000\nbensin,20000\nbensin,30000\nlistrik,400000\nair,100000\n";
    let desk = Desk::new("belanja", file, "rapikan catatan pengeluaran saya");
    desk.run();
    desk.say("second", "listrik jadi 100rb");
    assert_eq!(desk.answers(), Vec::<Value>::new());
    let card = desk.card();
    assert_eq!(card["version"], "2", "{card}");
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["total"], "Rp325.000");
    assert_eq!(card["changes"][0]["name"], "listrik");

    desk.say("third", "air jadi 100rb");
    assert_eq!(desk.answers()[0]["name"], "air", "{:?}", desk.answers());
    assert_eq!(desk.card()["version"], "2");

    desk.say("fourth", "bensin jadi 25rb");
    let choices = desk.view()["questions"][0]["detail"]["choices"].clone();
    assert_eq!(choices.as_array().map(Vec::len), Some(2), "{}", desk.view());
    assert_eq!(choices[1]["amount"], "Rp30.000");
}

// Fault: a total written in the file that is wrong, or right, on a path that
// was not asked to add up.
#[test]
fn a_total_line_of_the_file_is_never_an_item() {
    let wrong = b"keterangan,jumlah (Rp)\nberas,70000\nsabun,5000\ntelur,30000\nTotal,150000\n";
    assert_eq!(
        refused(wrong, "Buat PDF dari december.csv"),
        "total_in_file"
    );

    let right = b"keterangan,jumlah (Rp)\nberas,70000\nsabun,5000\ntelur,30000\nTotal,105000\n";
    let desk = Desk::new("belanja", right, "Buat PDF dari belanja.csv");
    desk.run();
    let card = desk.card();
    assert_eq!(
        (&card["items"], &card["total"]),
        (&json!(3), &json!("Rp105.000")),
        "{card}"
    );
    desk.say("second", "beras jadi 80rb");
    let card = desk.card();
    assert_eq!(card["state"], "checked", "{card}");
    assert_eq!(card["total"], "Rp115.000", "{card}");
}

// Fault: a spreadsheet export or a note that ends in empty rows.
#[test]
fn empty_rows_say_nothing() {
    for file in [
        "nama,harga (Rp)\nsoto,12000\nes teh,5000\n\n",
        "nama,harga (Rp)\r\nsoto,12000\r\nes teh,5000\r\n,\r\n,\r\n",
        "soto Rp12.000\nes teh Rp5.000\n\n",
        "soto Rp12.000\r\nes teh Rp5.000\r\n \r\n",
    ] {
        let desk = Desk::new("warung", file.as_bytes(), "buatkan pdf daftar harga");
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{file:?} {card}");
        assert_eq!(card["items"], 2, "{file:?}");
    }
}

// Use: a laundry's list with a service beside each item, and a menu with sizes.
#[test]
fn a_column_that_tells_two_items_apart_is_printed() {
    for (file, rows) in [
        (
            "layanan,barang,harga (Rp)\nCuci kering,selimut,25000\nCuci kering,jas,30000\n",
            ["selimut Rp25.000", "jas Rp30.000"],
        ),
        (
            "menu,ukuran,harga (Rp)\nEs teh,kecil,5000\nEs teh,besar,7000\n",
            ["Es teh, kecil Rp5.000", "Es teh, besar Rp7.000"],
        ),
    ] {
        let desk = Desk::new("daftar", file.as_bytes(), "buatkan pdf daftar harga");
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{card}");
        assert_eq!(amounts(&desk, &card), rows);
        // The name without what tells them apart still asks which one.
        if file.starts_with("menu") {
            desk.say("second", "es teh jadi 6rb");
            let choices = desk.view()["questions"][0]["detail"]["choices"].clone();
            assert_eq!(choices.as_array().map(Vec::len), Some(2), "{}", desk.view());
        }
    }
}

// Use: a warung's menu copied from a chat app, with a picture sign in a name.
#[test]
fn a_name_the_page_cannot_print_is_named() {
    let file = "menu,harga (Rp)\nnasi goreng \u{1f336}\u{fe0f},15000\nes teh,5000\n";
    let desk = Desk::new("warung", file.as_bytes(), "Buat PDF dari warung.csv");
    desk.run();
    let answer = desk.answers()[0].clone();
    assert_eq!(answer["reason"], "unprintable_name", "{}", desk.view());
    assert_eq!(answer["item"], "nasi goreng \u{1f336}\u{fe0f}");
    assert_eq!(desk.view()["work"], json!([]));
}

// Use: bank app transfer texts and shopping notes, with brackets and amounts
// in the name itself.
#[test]
fn a_name_with_brackets_or_rupiah_in_it_is_checked() {
    let names = [
        "TRSF E-BANKING DB 0112/FTFVA/WS95031 (TOKOPEDIA) PEMBAYARAN BELANJA BULANAN DAPUR (REF 2212039)",
        "Paket nasi box (ayam goreng, tempe, sambal, lalapan) dengan kerupuk dan air mineral untuk rapat kantor",
        "Pembayaran tagihan listrik rumah bulan Desember Rp100.000",
        "Transfer ke rekening ibu untuk belanja bulanan Rp1.000.000",
        "Rp10.000 pulsa",
    ];
    // A short list takes large print, a long one the smallest.
    for filler in [0, 40] {
        let mut file = String::from("keterangan,jumlah (Rp)\n");
        for name in names {
            file.push_str(&format!("\"{name}\",25000\n"));
        }
        for day in 0..filler {
            file.push_str(&format!("belanja dapur {day},25000\n"));
        }
        let desk = Desk::new(
            "pengeluaran",
            file.as_bytes(),
            "rapikan catatan pengeluaran saya",
        );
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{filler} {card}");
        let read = pdf_of(&desk, &card);
        let printed: Vec<&str> = read.rows[..names.len()]
            .iter()
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(printed, names);
    }
}

// Use: a warung's menu of twelve dishes, looked at on the card in the chat.
#[test]
fn the_card_is_cut_between_lines_and_says_how_many_follow() {
    let file = |count: usize| {
        (1..=count).fold(String::from("menu,harga (Rp)\n"), |file, n| {
            file + &format!("masakan {n},12000\n")
        })
    };
    // Which rows are whole within the cut; none may be crossed by it.
    let pictured = |desk: &Desk, card: &Value| -> Vec<usize> {
        let read = pdf_of(desk, card);
        let height = f64::from(read.page_size.1);
        let top = card["cut"]["top"].as_f64().unwrap() * height;
        let bottom = card["cut"]["bottom"].as_f64().unwrap() * height;
        let mut whole = Vec::new();
        for (at, row) in read.rows.iter().enumerate() {
            let (from, to) = (f64::from(row.bounds[1]), f64::from(row.bounds[3]));
            if from >= top && to <= bottom {
                whole.push(at + 1);
            } else {
                assert!(to <= top || from >= bottom, "row {} is cut", at + 1);
            }
        }
        whole
    };
    let six = Desk::new("warung", file(6).as_bytes(), "buatkan pdf daftar harga");
    six.run();
    let card = six.card();
    assert_eq!(card["cut"]["more"], 0, "{card}");
    assert_eq!(pictured(&six, &card), [1, 2, 3, 4, 5, 6]);

    let desk = Desk::new("warung", file(12).as_bytes(), "buatkan pdf daftar harga");
    desk.run();
    let card = desk.card();
    assert_eq!(card["cut"]["more"], 4, "{card}");
    assert_eq!(pictured(&desk, &card), [1, 2, 3, 4, 5, 6, 7, 8]);
    desk.say("second", "masakan 11 jadi 15rb");
    let card = desk.card();
    assert_eq!(card["cut"]["more"], 0, "{card}");
    assert_eq!(pictured(&desk, &card), [5, 6, 7, 8, 9, 10, 11, 12]);
}

// Use: a toothpaste and a car wash package that have the word in their names.
#[test]
fn a_product_with_total_in_its_name_is_listed() {
    for (file, last) in [
        (
            "nama,harga (Rp)\nBeras,15000\nPepsodent Total,12000\n",
            "Pepsodent Total Rp12.000",
        ),
        (
            "nama,harga (Rp)\nCuci motor,15000\nCuci mobil total,50000\n",
            "Cuci mobil total Rp50.000",
        ),
    ] {
        let desk = Desk::new("warung", file.as_bytes(), "Buat PDF dari warung.csv");
        desk.run();
        let card = desk.card();
        assert_eq!(card["state"], "checked", "{card} {:?}", desk.answers());
        assert_eq!(card["items"], 2, "{card}");
        assert_eq!(amounts(&desk, &card)[1], last);
    }
}
