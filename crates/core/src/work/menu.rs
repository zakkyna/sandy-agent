use crate::work::checks::{Evidence, evidence};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rupiah(pub u64);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceVersion {
    pub source_id: String,
    pub version: String,
    pub digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowRef {
    pub source: SourceVersion,
    pub position: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriceRow {
    pub row: RowRef,
    pub name: String,
    pub amount: Rupiah,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriceList {
    pub source: SourceVersion,
    /// The file's own name, whose words a sentence may use. Empty when unknown.
    pub name: String,
    pub rows: Vec<PriceRow>,
    /// Set when the file counts pieces, so the amounts above are for one piece:
    /// what each line comes to, empty when the file does not say.
    pub line_totals: Option<Vec<Rupiah>>,
    /// The file's dates fall in more than one month.
    pub several_months: bool,
    /// They do so too when numbers that could be read either way are read
    /// month first, as in the US.
    pub several_months_either_way: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Question {
    MissingProduct {
        named: String,
        text: String,
    },
    DuplicateName {
        named: String,
        positions: Vec<u32>,
        text: String,
    },
    UnclearAmount {
        text: String,
    },
    UncertainCurrency {
        text: String,
    },
    UnclearBase {
        named: String,
        text: String,
    },
    UnclearTarget {
        text: String,
    },
    UnclearOperation {
        text: String,
    },
    RoundingNeeded {
        numerator: u128,
        denominator: u128,
        text: String,
    },
    UnsupportedFormat {
        text: String,
    },
    /// The file's own total line is not the sum of its rows.
    TotalInFile {
        stated: Rupiah,
        sum: Rupiah,
    },
    /// Pieces are counted, and nothing says what each line comes to.
    NoLineTotals,
}

impl Question {
    pub fn detail(&self) -> Value {
        match self {
            Self::MissingProduct { named, .. } => question_detail("missing_product", named),
            Self::DuplicateName {
                named, positions, ..
            } => {
                let mut detail = question_detail("duplicate_name", named);
                detail["rows"] = json!(positions);
                detail
            }
            Self::UnclearAmount { .. } => json!({"code":"unclear_amount"}),
            Self::UncertainCurrency { .. } => json!({"code":"uncertain_currency"}),
            Self::UnclearBase { named, .. } => question_detail("unclear_base", named),
            Self::UnclearTarget { .. } => json!({"code":"unclear_target"}),
            Self::UnclearOperation { .. } => json!({"code":"unclear_operation"}),
            Self::RoundingNeeded { .. } => json!({"code":"rounding_needed"}),
            Self::UnsupportedFormat { .. } => json!({"code":"unsupported_format"}),
            Self::NoLineTotals => json!({"code":"no_line_totals"}),
            Self::TotalInFile { stated, sum } => {
                json!({"code":"total_in_file","stated":format_rupiah(*stated),"sum":format_rupiah(*sum)})
            }
        }
    }
}

fn question_detail(code: &str, named: &str) -> Value {
    if named.is_empty() {
        json!({"code":code})
    } else {
        json!({"code":code,"named":named})
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuContext {
    pub original: PriceList,
    pub approved: Option<PriceList>,
    pub confirmed: Vec<Direction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Direction {
    text: String,
    source: SourceVersion,
    changes: Vec<Change>,
    /// The whole relative change this direction makes or narrows. A later scope
    /// correction reads it, because `changes` may hold only a rollback. Empty
    /// when the direction is not relative.
    relative: Vec<Change>,
    depends_on_amounts: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approved {
    pub instruction: String,
    pub same_source: bool,
}

pub fn ground_again(approved: &Approved, context: &MenuContext) -> Result<Direction, Question> {
    let direction = ground_instruction(&approved.instruction, context)?;
    if !approved.same_source && direction.depends_on_amounts {
        return Err(Question::UnclearBase {
            named: String::new(),
            text: approved.instruction.clone(),
        });
    }
    Ok(direction)
}

/// An instruction given before the current one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Earlier {
    pub entry: Approved,
    /// Whether it is part of a result Sandy published. One that never was is a
    /// request still waiting, not something the owner has seen and accepted.
    pub published: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    pub context: MenuContext,
    /// Positions in `earlier` that are part of `context`.
    pub applied: Vec<usize>,
}

/// Adds amounts. A sum too large to hold is asked about, never wrapped.
fn sum(rows: &[PriceRow]) -> Result<Rupiah, Question> {
    rows.iter()
        .try_fold(0u64, |sum, row| sum.checked_add(row.amount.0))
        .map(Rupiah)
        .ok_or_else(|| Question::UnclearAmount {
            text: String::new(),
        })
}

fn name_words(name: &str) -> Vec<String> {
    words(name)
        .iter()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned())
        .filter(|word| !word.is_empty())
        .collect()
}

const SUM_WORDS: [&str; 5] = ["total", "subtotal", "jumlah", "sub", "grand"];

/// The list as it can be added up: what each line comes to, without the sums
/// the file has itself, so that Sandy prints its own. A sum that does not add
/// up, or a count with no line totals, is asked about.
pub fn for_total(mut list: PriceList) -> Result<PriceList, Question> {
    if let Some(totals) = list.line_totals.take() {
        if totals.len() != list.rows.len() {
            return Err(Question::NoLineTotals);
        }
        for (row, total) in list.rows.iter_mut().zip(totals) {
            row.amount = total;
        }
    }
    let last = list.rows.len().saturating_sub(1);
    let mut rows: Vec<PriceRow> = Vec::new();
    // Where the lines after the last sum begin.
    let mut since = 0;
    for (at, row) in list.rows.drain(..).enumerate() {
        let name = name_words(&row.name);
        let says_sum = |word: &String| SUM_WORDS[..3].contains(&word.as_str());
        if rows.is_empty() || !name.iter().any(says_sum) {
            rows.push(row);
            continue;
        }
        let (stated, all) = (row.amount, sum(&rows)?);
        if stated == all || since < rows.len() && stated == sum(&rows[since..])? {
            since = rows.len();
            continue;
        }
        // "Total Buah Segar" is a shop, but not on the last line, where a wrong
        // sum would be added as an expense.
        let named_as_sum = name
            .first()
            .is_some_and(|w| SUM_WORDS.contains(&w.as_str()))
            || name.last().is_some_and(says_sum);
        if at == last && named_as_sum || name.iter().all(|w| SUM_WORDS.contains(&w.as_str())) {
            return Err(Question::TotalInFile { stated, sum: all });
        }
        rows.push(row);
    }
    // A row's place is its place in the printed list, which changes go by.
    for (at, row) in rows.iter_mut().enumerate() {
        row.row.position = at as u32;
    }
    list.rows = rows;
    Ok(list)
}

/// Whether the file has a sum line of its own, right or wrong. Such a list is
/// always added up, so its sum is never printed as an item or left behind by a
/// change. A wrong one counts when its name is only sum words or, on the last
/// line, begins with one: "Cuci mobil total" is a product.
pub fn has_sum_line(list: &PriceList) -> bool {
    let mut bare = list.clone();
    bare.line_totals = None;
    let last = list.rows.len().saturating_sub(1);
    let is_sum = |word: &String| SUM_WORDS.contains(&word.as_str());
    for_total(bare).map_or_else(
        |_| {
            list.rows.iter().enumerate().any(|(at, row)| {
                let name = name_words(&row.name);
                !name.is_empty() && name.iter().all(is_sum)
                    || at == last && name.first().is_some_and(is_sum)
            })
        },
        |added| added.rows.len() < list.rows.len(),
    )
}
/// The words a request for a list is made of. One unknown word means that the
/// person wants something Sandy would leave out, so nothing starts.
const MAKING: [&str; 16] = [
    "buat", "buatkan", "buatin", "bikin", "bikinkan", "bikinin", "jadikan", "rapikan", "susun",
    "cetak", "make", "create", "turn", "tidy", "format", "prepare",
];
/// Asking for the sum of a list asks for the list.
const ADD_UP: [&str; 3] = ["jumlahkan", "hitung totalnya", "add it up"];
const ABOUT_A_LIST: [&str; 25] = [
    "pdf",
    "csv",
    "txt",
    "daftar",
    "daftarnya",
    "list",
    "tabel",
    "table",
    "menu",
    "harga",
    "harganya",
    "price",
    "prices",
    "file",
    "ini",
    "this",
    "it",
    "catatan",
    "notes",
    "pengeluaran",
    "expense",
    "expenses",
    "belanja",
    "shopping",
    "total",
];
const FILLING: [&str; 38] = [
    "tolong", "coba", "dong", "ya", "please", "can", "you", "could", "bisa", "saya", "my", "me",
    "for", "untuk", "dari", "from", "of", "the", "a", "an", "yang", "rapi", "neat", "clean",
    "jadi", "menjadi", "ke", "to", "in", "as", "into", "dan", "and", "sebuah", "satu", "one",
    "halaman", "page",
];
/// Filling words that are only harmless together.
const FILLING_PHRASES: [&str; 6] = [
    "this month's",
    "this month",
    "bulan ini",
    "with a total",
    "with total",
    "dengan total",
];
/// Words that leave something out. A file's name never makes them harmless.
const LEAVING_OUT: [&str; 7] = [
    "not", "jangan", "tanpa", "except", "kecuali", "only", "hanya",
];

fn words(text: &str) -> Vec<String> {
    folded(text)
        .replace('\u{2019}', "'")
        .split(|c: char| c.is_whitespace() || "._-,!?:;()/".contains(c))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether the sentence is a request to make a list from the file named
/// `file`, and if so whether it wants a total under it.
fn list_request(text: &str, file: &str) -> Option<bool> {
    if plain(text).contains("what if") || plain(text).contains("bagaimana kalau") {
        return None;
    }
    let spoken = words(text);
    let has = |word: &str| spoken.iter().any(|w| w == word);
    let mut rest = format!(" {} ", spoken.join(" "));
    let adds_up = ADD_UP.iter().any(|p| rest.contains(&format!(" {p} ")));
    let making = adds_up
        || MAKING.iter().any(|word| has(word))
        || (has("ubah") && (rest.contains(" jadi pdf ") || rest.contains(" menjadi pdf ")));
    let total = adds_up
        || ["total", "totalnya", "pengeluaran", "expense", "expenses"]
            .iter()
            .any(|word| has(word));
    for phrase in ADD_UP.iter().chain(&FILLING_PHRASES) {
        rest = rest.replace(&format!(" {phrase} "), " ");
    }
    let named = words(file);
    // The whole name, as in the sentence Sandy offers, may say anything.
    if !named.is_empty() {
        rest = rest.replace(&format!(" {} ", named.join(" ")), " ");
    }
    let known = |word: &str| {
        word == "ubah"
            || (word == "up" && has("tidy"))
            || MAKING.contains(&word)
            || ABOUT_A_LIST.contains(&word)
            || FILLING.contains(&word)
            || (named.iter().any(|w| w == word) && !LEAVING_OUT.contains(&word))
    };
    (making && rest.split_whitespace().all(known)).then_some(total)
}

/// Whether the sentence asks for a list with a total under it.
pub fn wants_total(text: &str, file: &str) -> bool {
    list_request(text, file) == Some(true)
}

const KEEP_UNCHANGED: [&str; 4] = [
    "keep the list unchanged",
    "keep the menu unchanged",
    "jangan ubah",
    "don't change",
];

fn plain(instruction: &str) -> String {
    folded(instruction)
        .trim_end_matches(['.', '!', '?'])
        .trim()
        .to_string()
}

/// A sentence without the polite words around it.
fn without_politeness(mut s: &str) -> &str {
    loop {
        let shorter = ["tolong ", "please ", "coba "]
            .iter()
            .find_map(|word| s.strip_prefix(word))
            .or_else(|| {
                // The comma goes only with its word: "48.000," stays unclear.
                [", ya", ", dong", ", please", " ya", " dong", " please"]
                    .iter()
                    .find_map(|word| s.strip_suffix(word))
            });
        match shorter {
            Some(shorter) => s = shorter,
            None => return s,
        }
    }
}

/// The changes a sentence joins with "and", "dan" or a comma. A comma inside
/// an amount has no space after it.
fn clauses(s: &str) -> Vec<String> {
    s.replace(", and ", " and ")
        .replace(", dan ", " dan ")
        .split(", ")
        .flat_map(|part| part.split(" and "))
        .flat_map(|part| part.split(" dan "))
        .map(str::to_owned)
        .collect()
}

/// What may stand between a product and its new amount.
const NEW_AMOUNT: [&str; 7] = [
    " to ",
    " at ",
    " jadi ",
    " menjadi ",
    " ke ",
    " is now ",
    " sekarang ",
];

/// The product and the amount of a change written without a verb, such as
/// "es teh jadi 5rb". "sekarang" needs "harga", or it would be any remark
/// about the present. A number must follow: "jadi berapa?" is a question.
fn says_the_new_amount(clause: &str) -> Option<(&str, &str)> {
    [" jadi ", " menjadi ", " is now ", " sekarang "]
        .iter()
        .filter(|word| **word != " sekarang " || clause.starts_with("harga "))
        .find_map(|word| clause.split_once(word))
        .filter(|(_, after)| starts_amount(after))
}

/// Whether a number comes first, with or without its currency.
fn starts_amount(s: &str) -> bool {
    s.trim_start_matches("rp")
        .trim_start_matches("idr")
        .trim_start_matches('.')
        .trim_start()
        .starts_with(|c: char| c.is_ascii_digit())
}

/// Whether a clause begins with the product `name`, with or without its place,
/// and goes on to a new amount. A product may be called what a verb is, such as
/// "ganti oli". "sekarang" needs "harga", which no name comes before. Words
/// after the amount, as in "jadi 50rb aja", are asked about as the amount.
fn names_then_amount(clause: &str, name: &str) -> bool {
    let Some(mut rest) = clause.strip_prefix(&encode_name(name)) else {
        return false;
    };
    if let Some(place) = rest.strip_prefix(" #") {
        rest = place.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    NEW_AMOUNT
        .iter()
        .filter(|word| **word != " sekarang ")
        .any(|word| rest.strip_prefix(word).is_some_and(starts_amount))
}

/// "buat es teh jadi 5rb" changes the tea, not a product called "buat es teh".
fn without_making_word(clause: &str) -> &str {
    MAKING
        .iter()
        .find_map(|word| clause.strip_prefix(word)?.strip_prefix(' '))
        .unwrap_or(clause)
}

/// Splits "banana bread 48 ribu" before its amount.
fn split_amount(s: &str) -> Option<(&str, &str)> {
    let (name, last) = s.rsplit_once(' ')?;
    if UNITS.iter().any(|(unit, _)| *unit == last)
        && let Some((name, _)) = name.rsplit_once(' ')
    {
        return Some((name, &s[name.len() + 1..]));
    }
    Some((name, last))
}

fn is_amount(s: &str) -> bool {
    parse_number(s.trim_end_matches('%'), "").is_ok()
}

/// How an instruction with one clause may start, and what it does.
const VERBS: [(&str, &str); 12] = [
    ("change ", "set"),
    ("set ", "set"),
    ("ubah ", "set"),
    ("ganti ", "set"),
    ("raise ", "up"),
    ("increase ", "up"),
    ("naikkan ", "up"),
    ("lower ", "down"),
    ("decrease ", "down"),
    ("turunkan ", "down"),
    ("make ", "match"),
    ("samakan ", "match_id"),
];
/// Narrows an earlier change to one product.
const ONLY_FOR: [&str; 2] = ["only for ", "hanya untuk "];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Make,
    Change,
}

/// What a sentence asks to have done with a list, whether or not it can be done.
/// A hypothetical question asks for nothing.
pub fn asked(text: &str, file: &str) -> Option<Asked> {
    let s = plain(text);
    if s.contains("what if") || s.contains("bagaimana kalau") {
        return None;
    }
    if list_request(text, file).is_some() {
        return Some(Asked::Make);
    }
    let s = without_politeness(&s);
    let change = KEEP_UNCHANGED.contains(&s)
        || ONLY_FOR.iter().any(|start| s.starts_with(start))
        || VERBS.iter().any(|(verb, op)| {
            s.strip_prefix(verb).is_some_and(|rest| {
                *op != "match"
                    || rest.contains(" the same price as ")
                    || split_amount(rest).is_some_and(|(_, amount)| is_amount(amount))
            })
        })
        // A product name may hold "and", so only the amount's end is split off.
        || says_the_new_amount(without_making_word(s))
            .is_some_and(|(_, after)| clauses(after).first().is_some_and(|a| is_amount(a)));
    change.then_some(Asked::Change)
}

/// A product by its folded name, with its place in the file when another
/// product has the same name.
type Named = (String, Option<u32>);

/// The products an instruction names a new amount for. "Only for" narrows an
/// earlier change, so it does not count as naming a new one.
fn targets(instruction: &str, context: &MenuContext) -> Vec<Named> {
    let s = plain(instruction);
    if ONLY_FOR.iter().any(|start| s.starts_with(start)) {
        return Vec::new();
    }
    let Ok(direction) = ground_instruction(instruction, context) else {
        return Vec::new();
    };
    let list = context.approved.as_ref().unwrap_or(&context.original);
    direction
        .changes
        .iter()
        .filter_map(|change| {
            let position = change.row.position;
            let name = folded(&list.rows.get(position as usize)?.name);
            let shared = list.rows.iter().filter(|r| folded(&r.name) == name).count() > 1;
            Some((name, shared.then_some(position)))
        })
        .collect()
}

/// Rebuilds what stands before `current` on the file as it is now.
///
/// A later instruction about the same product replaces a change that was never
/// published, and settles a published one that no longer fits the file. A
/// removed product ends its change. A change that lost its base is asked. An
/// unpublished one that cannot be read otherwise is left out.
pub fn replay(original: PriceList, earlier: &[Earlier], current: &str) -> Result<Replay, Question> {
    let mut context = MenuContext {
        original,
        approved: None,
        confirmed: Vec::new(),
    };
    let fresh = context.clone();
    let mut applied = Vec::new();
    for (index, item) in earlier.iter().enumerate() {
        let later: Vec<&str> = earlier[index + 1..]
            .iter()
            .map(|e| e.entry.instruction.as_str())
            .chain([current])
            .collect();
        let cancelled = later
            .iter()
            .any(|text| KEEP_UNCHANGED.contains(&plain(text).as_str()));
        let mine = targets(&item.entry.instruction, &context);
        let replaced = later
            .iter()
            .any(|text| targets(text, &fresh).iter().any(|name| mine.contains(name)));
        if !item.published && (cancelled || replaced) {
            continue;
        }
        match ground_again(&item.entry, &context) {
            Ok(direction) => {
                context.approved = Some(apply_direction(&direction, &context)?);
                context.confirmed.push(direction);
                applied.push(index);
            }
            Err(_) if cancelled || replaced => {}
            Err(Question::UnclearBase { named, text }) => {
                return Err(Question::UnclearBase {
                    named: if named.is_empty() {
                        first_name(&item.entry.instruction, &context)
                    } else {
                        named
                    },
                    text,
                });
            }
            Err(Question::MissingProduct { .. } | Question::UnclearOperation { .. }) => {}
            Err(_) if !item.published => {}
            Err(question) => return Err(question),
        }
    }
    Ok(Replay { context, applied })
}

/// The first product the instruction names, spelled as in the file.
fn first_name(instruction: &str, context: &MenuContext) -> String {
    let list = context.approved.as_ref().unwrap_or(&context.original);
    let names = targets(instruction, context);
    list.rows
        .iter()
        .find(|row| {
            names
                .first()
                .is_some_and(|(name, _)| *name == folded(&row.name))
        })
        .map(|row| row.name.clone())
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Change {
    row: RowRef,
    amount: Rupiah,
    before: Rupiah,
}

pub(crate) fn folded(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

const NAME_SEPARATORS: [(&str, char); 11] = [
    (" the same price as ", '\u{e000}'),
    (" menjadi ", '\u{e001}'),
    (" dengan ", '\u{e002}'),
    (" and ", '\u{e003}'),
    (" dan ", '\u{e004}'),
    (" to ", '\u{e005}'),
    (" at ", '\u{e006}'),
    (" jadi ", '\u{e007}'),
    (" by ", '\u{e008}'),
    (" ke ", '\u{e009}'),
    (", ", '\u{e00a}'),
];

/// Hides the words inside a product's name that would split a sentence.
fn encode_name(name: &str) -> String {
    NAME_SEPARATORS
        .iter()
        .fold(name.to_string(), |value, (word, marker)| {
            value.replace(word, &marker.to_string())
        })
}

fn decode_name(s: &str) -> String {
    NAME_SEPARATORS
        .iter()
        .fold(s.to_string(), |value, (word, marker)| {
            value.replace(*marker, word)
        })
}

fn find_row<'a>(name: &str, list: &'a PriceList, text: &str) -> Result<&'a PriceRow, Question> {
    let name = decode_name(name.trim());
    if name.is_empty() {
        return Err(Question::UnclearTarget { text: text.into() });
    }
    let found: Vec<_> = list
        .rows
        .iter()
        .filter(|r| folded(&r.name) == folded(&name))
        .collect();
    // "bread #2" is the second row of the file, if that row is still a bread.
    if found.is_empty()
        && let Some((product, place)) = name.rsplit_once(" #")
        && let Ok(place) = place.parse::<usize>()
        && let Some(row) = place.checked_sub(1).and_then(|i| list.rows.get(i))
        && folded(&row.name) == folded(product)
    {
        return Ok(row);
    }
    // "es teh" asks which one of "Es teh, kecil" and "Es teh, besar".
    if found.is_empty() {
        let start = format!("{}, ", folded(&name));
        let variants: Vec<_> = list
            .rows
            .iter()
            .filter(|r| folded(&r.name).starts_with(&start))
            .collect();
        if variants.len() > 1 {
            return Err(Question::DuplicateName {
                positions: variants.iter().map(|r| r.row.position).collect(),
                named: name,
                text: text.into(),
            });
        }
    }
    match found.as_slice() {
        [] => Err(Question::MissingProduct {
            named: name,
            text: text.into(),
        }),
        [row] => Ok(row),
        _ => Err(Question::DuplicateName {
            named: name,
            positions: found.iter().map(|r| r.row.position).collect(),
            text: text.into(),
        }),
    }
}

/// Reads whole digits, or complete groups of three with one separator, and
/// returns that separator. Anything else could mean another amount.
pub fn grouped_amount(number: &str) -> Option<(u64, Option<char>)> {
    let separator = number.chars().find(|c| matches!(c, '.' | ','));
    if let Some(separator) = separator {
        let mut groups = number.split(separator);
        let first = groups.next()?;
        if first.is_empty()
            || first.len() > 3
            || first.starts_with('0')
            || groups.any(|g| g.len() != 3)
        {
            return None;
        }
    }
    let digits: String = number.chars().filter(|c| Some(*c) != separator).collect();
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, separator))
}

const UNITS: [(&str, u64); 4] = [
    ("rb", 1_000),
    ("ribu", 1_000),
    ("jt", 1_000_000),
    ("juta", 1_000_000),
];

/// "48" of a thousand, or "1,5" of a million. A part after the separator has
/// one or two digits, so it cannot be read as a group of thousands.
pub fn in_units(number: &str, unit: u64) -> Option<u64> {
    if let Some((whole, _)) = grouped_amount(number) {
        return whole.checked_mul(unit);
    }
    let (whole, part) = number.split_once(['.', ','])?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(part) || part.len() > 2 {
        return None;
    }
    let hundredths: u64 = format!("{whole}{part:0<2}").parse().ok()?;
    hundredths.checked_mul(unit / 100)
}

fn parse_number(s: &str, text: &str) -> Result<u64, Question> {
    let s = s.trim();
    let s = ["rp.", "rp", "idr"]
        .iter()
        .find_map(|currency| s.strip_prefix(currency))
        .unwrap_or(s)
        .trim();
    UNITS
        .iter()
        .find_map(|(word, unit)| Some((s.strip_suffix(word)?.trim_end(), *unit)))
        .map_or_else(
            || grouped_amount(s).map(|(amount, _)| amount),
            |(number, unit)| in_units(number, unit),
        )
        .ok_or_else(|| Question::UnclearAmount { text: text.into() })
}

fn base<'a>(
    ctx: &'a MenuContext,
    row: &PriceRow,
    selector: Option<bool>,
    text: &str,
) -> Result<&'a PriceRow, Question> {
    let original = ctx
        .original
        .rows
        .get(row.row.position as usize)
        .filter(|r| r.name == row.name);
    let approved = ctx
        .approved
        .as_ref()
        .and_then(|l| l.rows.get(row.row.position as usize))
        .filter(|r| r.name == row.name);
    match (original, approved, selector) {
        (Some(o), Some(a), None) if o.amount != a.amount => Err(Question::UnclearBase {
            named: row.name.clone(),
            text: text.into(),
        }),
        (Some(o), _, Some(false)) => Ok(o),
        (_, Some(a), _) => Ok(a),
        (Some(o), None, _) => Ok(o),
        _ => Err(Question::UnclearBase {
            named: row.name.clone(),
            text: text.into(),
        }),
    }
}

/// Separates a trailing base selector such as "original" from a clause. A
/// compared product may itself end in that word, so its whole name counts first.
fn split_selector<'a>(
    clause: &'a str,
    list: &PriceList,
    text: &str,
) -> Result<(&'a str, Option<bool>), Question> {
    let compared = |clause: &str| {
        let name = [" the same price as ", " dengan "]
            .iter()
            .find_map(|d| clause.split_once(d))
            .map(|(_, name)| folded(&decode_name(name)))?;
        list.rows.iter().find(|r| folded(&r.name) == name)
    };
    for (suffix, value) in [
        (" last approved", true),
        (" original", false),
        (" awal", false),
        (" current", true),
        (" sekarang", true),
    ] {
        let Some(rest) = clause.strip_suffix(suffix) else {
            continue;
        };
        return match (compared(clause), compared(rest)) {
            (Some(whole), Some(_)) => Err(Question::UnclearBase {
                named: whole.name.clone(),
                text: text.into(),
            }),
            (Some(_), None) => Ok((clause, None)),
            (None, _) => Ok((rest, Some(value))),
        };
    }
    Ok((clause, None))
}

/// Whether the text asks for something about this list. A missing item or an
/// unclear amount is still a request, which Core asks about.
pub fn reads_as_request(text: &str, list: &PriceList) -> bool {
    let context = MenuContext {
        original: list.clone(),
        approved: None,
        confirmed: Vec::new(),
    };
    !matches!(
        ground_instruction(text, &context),
        Err(Question::UnclearOperation { .. })
    )
}

/// Whether the text can be applied to a list that already has a version.
/// "Only for" narrows an earlier change, which the file alone does not show.
pub fn changes_list(text: &str, list: &PriceList) -> bool {
    let narrows = ONLY_FOR.iter().any(|start| plain(text).starts_with(start));
    narrows || reads_as_request(text, list)
}

/// The place of the first price the sentence asks for, when every price it asks
/// for is already so.
pub fn already_so(instruction: &str, context: &MenuContext) -> Option<usize> {
    let changes = ground_instruction(instruction, context).ok()?.changes;
    let first = changes.first()?.row.position as usize;
    changes
        .iter()
        .all(|change| change.amount == change.before)
        .then_some(first)
}

pub fn ground_instruction(instruction: &str, context: &MenuContext) -> Result<Direction, Question> {
    let text = instruction.to_string();
    let mut s = folded(instruction);
    let list = context.approved.as_ref().unwrap_or(&context.original);
    let unchanged = || {
        Ok(Direction {
            text: instruction.to_string(),
            source: list.source.clone(),
            changes: Vec::new(),
            relative: Vec::new(),
            depends_on_amounts: false,
        })
    };
    // Before the quotes: "this month's" carries an apostrophe.
    if list_request(instruction, &list.name).is_some() {
        return unchanged();
    }
    if s.contains('"')
        || s.contains('“')
        || s.contains('”')
        || s.contains('\'')
        || s.contains('‘')
        || s.contains('’')
    {
        return Err(Question::UnclearOperation { text });
    }
    s = s.trim_end_matches(['.', '!', '?']).trim().to_string();
    if KEEP_UNCHANGED.contains(&s.as_str()) {
        return unchanged();
    }
    if s.contains("don't ")
        || s.contains("do not ")
        || s.contains("jangan ")
        // "es teh gak jadi 5rb": never mind.
        || ["gak", "ga", "nggak", "enggak", "tidak"]
            .iter()
            .any(|no| format!(" {s}").contains(&format!(" {no} jadi ")))
        || s.contains("what if")
        || s.contains("bagaimana kalau")
    {
        return Err(Question::UnclearOperation { text });
    }
    s = without_politeness(&s).to_string();
    if let Some(name) = ONLY_FOR.iter().find_map(|start| s.strip_prefix(start)) {
        let row = find_row(name, list, &text)?;
        let previous = context
            .confirmed
            .last()
            .filter(|d| !d.relative.is_empty())
            .ok_or_else(|| Question::UnclearOperation { text: text.clone() })?;
        if !previous
            .relative
            .iter()
            .any(|c| c.row.position == row.row.position)
        {
            return Err(Question::UnclearTarget { text });
        }
        // Keep the change on the named row and return every other row it touched
        // to the amount it had before.
        let mut changes = Vec::new();
        for old in &previous.relative {
            let position = old.row.position as usize;
            let original = context.original.rows.get(position);
            let current = list
                .rows
                .get(position)
                .filter(|r| r.amount == old.amount || r.amount == old.before)
                .filter(|r| original.is_some_and(|o| o.name == r.name))
                .ok_or_else(|| Question::UnclearBase {
                    named: row.name.clone(),
                    text: text.clone(),
                })?;
            let amount = if old.row.position == row.row.position {
                old.amount
            } else {
                old.before
            };
            if current.amount != amount {
                changes.push(Change {
                    row: current.row.clone(),
                    before: current.amount,
                    amount,
                });
            }
        }
        return Ok(Direction {
            text,
            source: list.source.clone(),
            changes,
            relative: previous.relative.clone(),
            depends_on_amounts: true,
        });
    }
    if s.chars().any(|c| ('\u{e000}'..='\u{e00a}').contains(&c))
        || list.rows.iter().any(|r| {
            r.name
                .chars()
                .any(|c| ('\u{e000}'..='\u{e00a}').contains(&c))
        })
    {
        return Err(Question::UnclearTarget { text });
    }
    let mut names: Vec<_> = list.rows.iter().map(|row| folded(&row.name)).collect();
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    for name in &names {
        let encoded = encode_name(name);
        if encoded != *name {
            s = s.replace(name, &encoded);
        }
    }
    let mut changes = Vec::new();
    let mut relative = true;
    let mut depends_on_amounts = false;
    let mut unclear_amount = false;
    let mut setting = false;
    let clauses = clauses(&s);
    for clause in &clauses {
        let (part, selector) = split_selector(clause, list, &text)?;
        if selector.is_some() && clauses.len() > 1 {
            return Err(Question::UnclearBase {
                named: String::new(),
                text,
            });
        }
        // A product's name wins over a verb. The names are longest first.
        let (mut op, rest) = names
            .iter()
            .any(|name| names_then_amount(part, name))
            .then_some(("set", part))
            .or_else(|| {
                VERBS
                    .iter()
                    .find_map(|(verb, op)| part.strip_prefix(verb).map(|rest| (*op, rest)))
            })
            // "change A to 5 and B to 6" says the verb once.
            .or_else(|| {
                let said = without_making_word(part);
                (says_the_new_amount(said).is_some() || (setting && part.contains(" to ")))
                    .then_some(("set", said))
            })
            .ok_or_else(|| Question::UnclearOperation { text: text.clone() })?;
        depends_on_amounts |= matches!(op, "up" | "down" | "match" | "match_id");
        let rest = rest
            .strip_prefix("the price of ")
            .or_else(|| rest.strip_prefix("price of "))
            .or_else(|| rest.strip_prefix("harga "))
            .unwrap_or(rest);
        // "make A 48,000" sets an amount, "make A the same price as B" does not.
        if op == "match"
            && !rest.contains(" the same price as ")
            && split_amount(rest).is_some_and(|(_, amount)| is_amount(amount))
        {
            op = "set";
        }
        setting |= op == "set";
        let delimiters: &[&str] = match op {
            "set" => &NEW_AMOUNT,
            "match" => &[" the same price as "],
            "match_id" => &[" dengan "],
            _ => &[" by "],
        };
        // "ke" also names a format, so only an amount may follow it.
        let split = delimiters.iter().find_map(|d| {
            rest.split_once(d)
                .filter(|(_, value)| *d != " ke " || is_amount(value))
        });
        let (name, value) = if let Some(pair) = split {
            pair
        } else if op == "up" || op == "down" {
            split_amount(rest).ok_or_else(|| Question::UnclearAmount { text: text.clone() })?
        } else if let Some(pair) =
            split_amount(rest).filter(|_| op == "set" && part.starts_with("make "))
        {
            pair
        } else {
            return Err(Question::UnclearOperation { text });
        };
        let row = find_row(name, list, &text)?;
        relative &= op == "up" || op == "down";
        if changes
            .iter()
            .any(|c: &Change| c.row.position == row.row.position)
        {
            return Err(Question::UnclearTarget { text });
        }
        let amount = if op == "match" || op == "match_id" {
            let other = find_row(value, list, &text)?;
            base(context, other, selector, &text)?.amount.0
        } else if op == "set" {
            let amount = parse_number(value, &text)?;
            let old = u128::from(row.amount.0);
            let new = u128::from(amount);
            unclear_amount |= old != 0 && (new >= old * 10 || new * 10 <= old);
            amount
        } else {
            let base = base(context, row, selector, &text)?.amount.0;
            let percent = value.ends_with('%');
            let number = parse_number(value.trim_end_matches('%'), &text)?;
            if percent {
                let numerator = if op == "up" {
                    (base as u128).checked_mul(100 + number as u128)
                } else {
                    (100u128)
                        .checked_sub(number as u128)
                        .and_then(|n| (base as u128).checked_mul(n))
                }
                .ok_or_else(|| Question::UnclearAmount { text: text.clone() })?;
                if numerator % 100 != 0 {
                    return Err(Question::RoundingNeeded {
                        numerator,
                        denominator: 100,
                        text,
                    });
                }
                u64::try_from(numerator / 100)
                    .map_err(|_| Question::UnclearAmount { text: text.clone() })?
            } else if op == "up" {
                base.checked_add(number)
                    .ok_or_else(|| Question::UnclearAmount { text: text.clone() })?
            } else {
                base.checked_sub(number)
                    .ok_or_else(|| Question::UnclearAmount { text: text.clone() })?
            }
        };
        changes.push(Change {
            row: row.row.clone(),
            amount: Rupiah(amount),
            before: row.amount,
        });
    }
    if unclear_amount {
        return Err(Question::UnclearAmount { text });
    }
    Ok(Direction {
        text,
        source: list.source.clone(),
        relative: if relative {
            changes.clone()
        } else {
            Vec::new()
        },
        depends_on_amounts,
        changes,
    })
}

pub fn apply_direction(
    direction: &Direction,
    context: &MenuContext,
) -> Result<PriceList, Question> {
    let list = context.approved.as_ref().unwrap_or(&context.original);
    if list.source != direction.source {
        return Err(Question::UnclearBase {
            named: String::new(),
            text: direction.text.clone(),
        });
    }
    let mut result = list.clone();
    for change in &direction.changes {
        let row = result
            .rows
            .get_mut(change.row.position as usize)
            .filter(|r| r.row == change.row && r.amount == change.before)
            .ok_or_else(|| Question::UnclearTarget {
                text: direction.text.clone(),
            })?;
        row.amount = change.amount;
    }
    Ok(result)
}

/// An answer a person can tap instead of typing.
pub struct Choice {
    /// Never depends on wording or language.
    pub id: String,
    pub name: String,
    /// The place in the file, counted from 1.
    pub row: Option<u32>,
    pub amount: Rupiah,
    /// The instruction that gives this answer.
    pub text: String,
}

const MAX_CHOICES: usize = 6;
const MAX_CHOICE_TEXT: usize = 1000;

/// Ready answers to a question about `instruction`. All that fit or none:
/// a part of a long list would hide the answer the person means.
pub fn choices(question: &Question, instruction: &str, context: &MenuContext) -> Vec<Choice> {
    let list = context.approved.as_ref().unwrap_or(&context.original);
    let text = without_politeness(&plain(instruction)).to_string();
    let row_choice = |row: &PriceRow, named: &str, with: String| {
        let place = row.row.position + 1;
        Some(Choice {
            id: format!("row_{place}"),
            name: row.name.clone(),
            row: Some(place),
            amount: row.amount,
            text: replace_word(&text, &folded(named), &with)?,
        })
    };
    let mut offered: Vec<Choice> = match question {
        Question::MissingProduct { named, .. } if list.rows.len() <= MAX_CHOICES => list
            .rows
            .iter()
            .filter_map(|row| row_choice(row, named, folded(&row.name)))
            .collect(),
        Question::DuplicateName {
            named, positions, ..
        } if positions.len() <= MAX_CHOICES => positions
            .iter()
            .filter_map(|position| list.rows.get(*position as usize))
            .filter_map(|row| {
                let with = format!("{} #{}", folded(&row.name), row.row.position + 1);
                row_choice(row, named, with)
            })
            .collect(),
        Question::UnclearBase { named, .. } => [
            ("original", "original", Some(&context.original)),
            ("approved", "last approved", context.approved.as_ref()),
        ]
        .into_iter()
        .filter_map(|(id, selector, base)| {
            let row = base?
                .rows
                .iter()
                .find(|row| folded(&row.name) == folded(named))?;
            Some(Choice {
                id: id.into(),
                name: row.name.clone(),
                row: None,
                amount: row.amount,
                text: format!("{text} {selector}"),
            })
        })
        .collect(),
        _ => Vec::new(),
    };
    offered.retain(|choice| {
        choice.text.len() <= MAX_CHOICE_TEXT && ground_instruction(&choice.text, context).is_ok()
    });
    if offered.len() < 2 {
        offered.clear();
    }
    offered
}

/// Replaces the first `word` that stands on its own, so that a product named
/// "a" is never found inside "change".
fn replace_word(text: &str, word: &str, with: &str) -> Option<String> {
    let (start, _) = text.match_indices(word).find(|(start, _)| {
        let (before, after) = (&text[..*start], &text[start + word.len()..]);
        (before.is_empty() || before.ends_with(' ')) && (after.is_empty() || after.starts_with(' '))
    })?;
    Some(format!(
        "{}{with}{}",
        &text[..start],
        &text[start + word.len()..]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asked_reads_both_languages() {
        for text in ["Make the menu PDF.", "Buatkan PDF menu"] {
            assert_eq!(asked(text, ""), Some(Asked::Make), "{text}");
        }
        for text in [
            "Change banana bread to 48,000",
            "Ubah harga kue pisang jadi 48.000",
            "  Raise brownies by 10% ",
            "Turunkan brownies 2.000",
            "Make brownies the same price as cinnamon roll",
            "Hanya untuk brownies",
            "Jangan ubah",
        ] {
            assert_eq!(asked(text, ""), Some(Asked::Change), "{text}");
        }
        for text in [
            "What is the weather tomorrow?",
            "What if brownies cost 40,000?",
            "Bagaimana kalau brownies jadi 40.000?",
            "Change brownies, what if to 40,000",
            "Make me a short invitation",
            "",
        ] {
            assert_eq!(asked(text, ""), None, "{text}");
        }
    }

    fn list(name: &str, rows: &[(&str, u64)]) -> PriceList {
        let source = SourceVersion {
            source_id: "list".into(),
            version: "1".into(),
            digest: "digest".into(),
        };
        let rows = rows
            .iter()
            .enumerate()
            .map(|(position, (name, amount))| PriceRow {
                row: RowRef {
                    source: source.clone(),
                    position: position as u32,
                },
                name: (*name).into(),
                amount: Rupiah(*amount),
            })
            .collect();
        PriceList {
            source,
            name: name.into(),
            rows,
            line_totals: None,
            several_months: false,
            several_months_either_way: false,
        }
    }

    /// What Sandy does with a sentence and an attached list: "list", "total",
    /// the new amounts, "ask <code>" or "no".
    fn outcome(text: &str, list: &PriceList) -> String {
        let context = MenuContext {
            original: list.clone(),
            approved: None,
            confirmed: Vec::new(),
        };
        let direction = match ground_instruction(text, &context) {
            Ok(direction) => direction,
            Err(Question::UnclearOperation { .. }) => return "no".into(),
            Err(question) => {
                return format!("ask {}", question.detail()["code"].as_str().unwrap());
            }
        };
        if direction.changes.is_empty() {
            return if wants_total(text, &list.name) {
                "total".into()
            } else {
                "list".into()
            };
        }
        // Without the file, as a later correction arrives, it is still a change.
        assert_eq!(asked(text, ""), Some(Asked::Change), "{text}");
        direction
            .changes
            .iter()
            .map(|c| format!("{}={}", list.rows[c.row.position as usize].name, c.amount.0))
            .collect::<Vec<_>>()
            .join(", ")
    }

    // U24 and U44: what a person with a small list types.
    #[test]
    fn the_obvious_indonesian_sentences_are_understood() {
        let warung = list(
            "warung bu sari.csv",
            &[
                ("Nasi goreng", 15_000),
                ("Mie ayam", 12_000),
                ("Es teh", 4_000),
                ("Ayam geprek", 18_000),
            ],
        );
        let laundry = list(
            "laundry.csv",
            &[
                ("Cuci kering", 6_000),
                ("Cuci setrika", 8_000),
                ("Antar ke rumah", 5_000),
            ],
        );
        let pulsa = list(
            "pulsa.csv",
            &[("Pulsa 10 ribu", 12_000), ("Token 20 ribu", 22_000)],
        );
        let bulanan = list(
            "pengeluaran desember.txt",
            &[("listrik", 450_000), ("belanja dapur", 1_250_000)],
        );
        for (text, list, expected) in [
            ("buat pdf daftar harga", &warung, "list"),
            ("tolong buatkan PDF daftar harga ini dong", &warung, "list"),
            ("bikin daftar harga yang rapi", &laundry, "list"),
            ("buatin pdf dong", &warung, "list"),
            ("jadikan pdf", &pulsa, "list"),
            ("ubah ini jadi pdf", &warung, "list"),
            ("bisa cetak daftar ini?", &laundry, "list"),
            ("Buat PDF dari warung bu sari.csv", &warung, "list"),
            ("susun catatan pengeluaran saya", &bulanan, "total"),
            // The example on the first screen.
            ("Rapikan catatan pengeluaran saya", &bulanan, "total"),
            ("rapikan pengeluaran bulan ini", &bulanan, "total"),
            ("buat daftar dengan total", &warung, "total"),
            ("jumlahkan pengeluaran ini", &bulanan, "total"),
            ("buatkan pdf, hitung totalnya ya", &pulsa, "total"),
            ("ubah es teh jadi 5.000", &warung, "Es teh=5000"),
            ("ubah es teh menjadi 5000", &warung, "Es teh=5000"),
            ("ganti harga mie ayam ke 13rb", &warung, "Mie ayam=13000"),
            ("nasi goreng jadi 16 ribu", &warung, "Nasi goreng=16000"),
            (
                "harga ayam geprek sekarang 19.000",
                &warung,
                "Ayam geprek=19000",
            ),
            (
                "tolong naikkan nasi goreng 2.000 ya",
                &warung,
                "Nasi goreng=17000",
            ),
            ("naikkan es teh 25%", &warung, "Es teh=5000"),
            (
                "belanja dapur jadi 1,5 jt",
                &bulanan,
                "belanja dapur=1500000",
            ),
            ("pulsa 10 ribu jadi 13 ribu", &pulsa, "Pulsa 10 ribu=13000"),
            ("antar ke rumah jadi 7rb", &laundry, "Antar ke rumah=7000"),
            (
                "nasi goreng jadi 16rb dan es teh jadi 5rb",
                &warung,
                "Nasi goreng=16000, Es teh=5000",
            ),
            (
                "cuci kering jadi 7rb, cuci setrika jadi 9rb",
                &laundry,
                "Cuci kering=7000, Cuci setrika=9000",
            ),
            ("ubah es teh jadi 48", &warung, "ask unclear_amount"),
            ("es kopi jadi 8rb", &warung, "ask missing_product"),
            ("naikkan semua harga 2.000", &warung, "ask missing_product"),
            ("es teh jadi 5rb dan mie ayam 13rb", &warung, "no"),
            ("buat pdf hanya untuk es teh", &warung, "no"),
            ("buat pdf tanpa harga", &warung, "no"),
            ("buat pdf kecuali es teh", &warung, "no"),
            ("jangan buat pdf dulu", &warung, "no"),
            ("buat pdf warna pink", &warung, "no"),
            ("buat poster promo es teh", &warung, "no"),
            ("bagaimana kalau es teh jadi 5000?", &warung, "no"),
            ("kirim daftar harga ke pelanggan", &warung, "no"),
            (
                "buatkan pdf daftar harga terus kirim lewat WA",
                &warung,
                "no",
            ),
            ("daftar harga", &warung, "no"),
            ("berapa harga es teh?", &warung, "no"),
            ("ubah harga", &warung, "no"),
            ("buat pdfnya lebih menarik", &warung, "no"),
            ("tolong dong", &warung, "no"),
            ("terima kasih ya", &warung, "no"),
            ("hapus es teh", &warung, "no"),
            ("tambah es jeruk 5rb", &warung, "no"),
            ("ubah daftar ini ke excel", &warung, "no"),
            ("buat tulisan promo untuk es teh", &warung, "no"),
            (
                "tolong terjemahkan daftar ini ke bahasa inggris",
                &warung,
                "no",
            ),
            ("cetak 3 rangkap", &warung, "no"),
            // Use: a question about a price or a sum asks for no change.
            ("totalnya jadi berapa?", &warung, "no"),
            ("harga es teh sekarang berapa?", &warung, "no"),
            ("harga es teh jadi berapa?", &warung, "no"),
            // Use: a change that opens like a request to make something.
            ("buat es teh jadi 5rb", &warung, "Es teh=5000"),
            ("bikin harga es teh jadi 5000", &warung, "Es teh=5000"),
            ("coba es teh jadi 5000", &warung, "Es teh=5000"),
            ("coba ubah es teh jadi 5000", &warung, "Es teh=5000"),
            // Use: rupiah written with its dot.
            ("es teh jadi Rp. 5.000", &warung, "Es teh=5000"),
            ("es teh jadi Rp.5.000", &warung, "Es teh=5000"),
            ("es teh jadi rp. 48", &warung, "ask unclear_amount"),
            // Use: never mind.
            ("es teh gak jadi 5rb", &warung, "no"),
            ("mie ayam nggak jadi 13rb", &warung, "no"),
        ] {
            assert_eq!(outcome(text, list), expected, "{text}");
        }
    }

    // U24 and U44, the same in English.
    #[test]
    fn the_obvious_english_sentences_are_understood() {
        let stall = list(
            "food stall.csv",
            &[
                ("fried rice", 15_000),
                ("chicken noodles", 12_000),
                ("iced tea", 4_000),
            ],
        );
        let laundry = list(
            "laundry.csv",
            &[("wash and fold", 6_000), ("ironing", 8_000)],
        );
        let canteen = list(
            "school_canteen.csv",
            &[("toast", 7_000), ("milk box", 5_000)],
        );
        let spending = list(
            "december spending.csv",
            &[("electricity", 450_000), ("groceries", 1_250_000)],
        );
        for (text, list, expected) in [
            ("make a PDF of this price list", &stall, "list"),
            ("please turn this into a PDF", &laundry, "list"),
            ("can you make me a neat one page list?", &canteen, "list"),
            ("create a table from my file", &stall, "list"),
            ("format this menu, please", &stall, "list"),
            ("prepare a price list", &laundry, "list"),
            ("Make a PDF from school_canteen.csv", &canteen, "list"),
            ("tidy up my expenses", &spending, "total"),
            // The example on the first screen.
            ("Tidy up my expense notes", &spending, "total"),
            ("make a list of my expenses this month", &spending, "total"),
            ("make a list with a total", &canteen, "total"),
            ("add it up", &spending, "total"),
            ("change iced tea to 5,000", &stall, "iced tea=5000"),
            ("set fried rice to 16000", &stall, "fried rice=16000"),
            ("make fried rice 16,000", &stall, "fried rice=16000"),
            ("iced tea is now 5,000", &stall, "iced tea=5000"),
            ("please raise iced tea by 25%", &stall, "iced tea=5000"),
            (
                "raise chicken noodles 2,000",
                &stall,
                "chicken noodles=14000",
            ),
            (
                "change wash and fold to 7,000",
                &laundry,
                "wash and fold=7000",
            ),
            (
                "change iced tea to 5,000 and fried rice to 16,000",
                &stall,
                "iced tea=5000, fried rice=16000",
            ),
            (
                "wash and fold is now 7,000, and ironing is now 9,000",
                &laundry,
                "wash and fold=7000, ironing=9000",
            ),
            ("change iced tea to 48", &stall, "ask unclear_amount"),
            ("change coffee to 8,000", &stall, "ask missing_product"),
            ("change iced tea to 5,000 and ironing", &stall, "no"),
            ("make a pdf without prices", &stall, "no"),
            ("make a pdf for the iced tea only", &stall, "no"),
            ("make a pdf except the toast", &canteen, "no"),
            ("don't make a pdf yet", &stall, "no"),
            ("do not change the prices", &stall, "no"),
            ("what if iced tea is 5,000?", &stall, "no"),
            ("make the pdf pink", &stall, "no"),
            ("make it cheaper", &stall, "no"),
            ("make a poster for my stall", &stall, "no"),
            ("send this price list to my customers", &stall, "no"),
            ("make a pdf and email it to me", &stall, "no"),
            ("translate this price list", &stall, "no"),
            ("how much is everything?", &stall, "no"),
            ("price list", &stall, "no"),
            ("thank you", &stall, "no"),
            ("can you help me?", &stall, "no"),
            ("remove the iced tea", &stall, "no"),
            ("add orange juice for 5,000", &stall, "no"),
            // Use: a raise in other words is not a list made unchanged.
            ("make the prices up", &stall, "no"),
            ("tidy this up", &stall, "list"),
            // Use: the sentence Sandy offers for a file, whatever its name says.
            (
                "Make a PDF from menu member only.csv",
                &list("menu member only.csv", &[("toast", 7_000)]),
                "list",
            ),
            (
                "Buat PDF dari harga (tanpa pajak).csv",
                &list("harga (tanpa pajak).csv", &[("toast", 7_000)]),
                "list",
            ),
        ] {
            assert_eq!(outcome(text, list), expected, "{text}");
        }
    }

    // Use: a copy shop or a workshop, where a product is named after what is done.
    #[test]
    fn a_product_named_like_a_verb_is_the_one_changed() {
        let shop = list(
            "harga.csv",
            &[
                ("Foto", 10_000),
                ("Cetak foto", 2_000),
                ("Format ulang", 60_000),
                ("Oli", 45_000),
                ("Ganti oli", 15_000),
                ("Meja", 300_000),
                ("Set meja", 400_000),
            ],
        );
        for (text, expected) in [
            ("cetak foto jadi 3000", "Cetak foto=3000"),
            ("format ulang jadi 70rb", "Format ulang=70000"),
            ("ganti oli jadi 20rb", "Ganti oli=20000"),
            ("ganti oli ke 20rb", "Ganti oli=20000"),
            ("set meja to 450000", "Set meja=450000"),
            ("ganti oli #5 jadi 20rb", "Ganti oli=20000"),
            // The verb and the making word still work beside those names.
            ("ganti harga oli ke 50rb", "Oli=50000"),
            ("ubah cetak foto jadi 3000", "Cetak foto=3000"),
            ("buat foto jadi 11rb", "Foto=11000"),
        ] {
            assert_eq!(outcome(text, &shop), expected, "{text}");
        }
    }

    // Use: a workshop owner who adds a chat word after the new amount.
    #[test]
    fn a_chat_word_after_the_amount_keeps_the_product_named_like_a_verb() {
        let workshop = list(
            "harga.csv",
            &[("Ganti oli", 45_000), ("Tambal ban", 15_000)],
        );
        for text in ["ganti oli jadi 50rb aja", "ganti oli jadi 50rb ya kak"] {
            assert_eq!(outcome(text, &workshop), "ask unclear_amount", "{text}");
        }
    }

    // Use: a copy shop with two sizes of print under one name.
    #[test]
    fn a_name_like_a_verb_that_stands_twice_gets_both_answers() {
        let context = MenuContext {
            original: list("harga.csv", &[("Cetak foto", 2_000), ("Cetak foto", 4_000)]),
            approved: None,
            confirmed: Vec::new(),
        };
        let text = "cetak foto jadi 3000";
        let question = ground_instruction(text, &context).unwrap_err();
        let offered = choices(&question, text, &context);
        assert_eq!(offered.len(), 2, "{question:?}");
        for (row, choice) in offered.iter().enumerate() {
            let direction = ground_instruction(&choice.text, &context).unwrap();
            assert_eq!(direction.changes[0].row.position, row as u32);
        }
    }

    #[test]
    fn other_quoted_text_is_still_refused() {
        let source = SourceVersion {
            source_id: "list".into(),
            version: "1".into(),
            digest: "digest".into(),
        };
        let context = MenuContext {
            original: PriceList {
                source,
                name: String::new(),
                rows: Vec::new(),
                line_totals: None,
                several_months: false,
                several_months_either_way: false,
            },
            approved: None,
            confirmed: Vec::new(),
        };
        for text in [
            "Tidy up this month's expenses from my file",
            "Tidy up this month\u{2019}s expenses from my file.",
        ] {
            assert!(wants_total(text, ""), "{text}");
            assert!(ground_instruction(text, &context).is_ok(), "{text}");
        }
        for text in [
            "Tidy up this month's expenses from my file and make it cheap",
            "Make the month's list",
            "Keep the 'list' unchanged",
        ] {
            assert!(!wants_total(text, ""), "{text}");
            assert!(
                matches!(
                    ground_instruction(text, &context),
                    Err(Question::UnclearOperation { .. })
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn grouped_amount_requires_complete_groups_and_checked_range() {
        assert_eq!(parse_number("48.000", "original"), Ok(48_000));
        assert!(matches!(
            parse_number("1.50", "original"),
            Err(Question::UnclearAmount { .. })
        ));
        assert!(matches!(
            parse_number("18446744073709551616", "original"),
            Err(Question::UnclearAmount { .. })
        ));
    }

    #[test]
    fn every_check_shows_what_was_expected_and_found() {
        let source = SourceVersion {
            source_id: "menu".into(),
            version: "1".into(),
            digest: "digest".into(),
        };
        let rows = [
            ("banana bread", 48_000),
            ("brownies", 30_000),
            ("muffin", 18_000),
        ]
        .into_iter()
        .enumerate()
        .map(|(position, (name, amount))| PriceRow {
            row: RowRef {
                source: source.clone(),
                position: position as u32,
            },
            name: name.into(),
            amount: Rupiah(amount),
        })
        .collect();
        let list = PriceList {
            source: source.clone(),
            name: String::new(),
            rows,
            line_totals: None,
            several_months: false,
            several_months_either_way: false,
        };
        let context = MenuContext {
            original: list.clone(),
            approved: None,
            confirmed: Vec::new(),
        };
        let expected = ExpectedMenu::from_instruction("Change banana bread to 48,000", &context)
            .unwrap()
            .with_title("Menu");
        let observed = ObservedMenu {
            source: source.clone(),
            page_count: 1,
            bare_pages: 0,
            page_size: (595.0, 842.0),
            title: Some(ObservedTitle {
                text: "Menu".into(),
                visible: true,
            }),
            rows: list
                .rows
                .iter()
                .map(|r| ObservedRow {
                    name: r.name.clone(),
                    amount: format_rupiah(r.amount),
                    bounds: [0.0; 4],
                    visible: true,
                })
                .collect(),
            output_digest: "output".into(),
        };
        let proposal = Proposal {
            source,
            changes: vec![ProposedChange {
                position: 0,
                amount: Rupiah(48_000),
            }],
            operation: "Change banana bread to 48,000".into(),
            output_digest: "output".into(),
        };
        let result = verify_result(&expected, &observed, &proposal);
        let row_count = result
            .checks
            .iter()
            .find(|check| check.name == "row_count")
            .unwrap();
        assert_eq!(
            serde_json::to_value(&row_count.evidence).unwrap(),
            serde_json::json!({"expected":"3","found":"3"})
        );
        let amounts = result
            .checks
            .iter()
            .find(|check| check.name == "amounts")
            .unwrap();
        assert_eq!(amounts.evidence.item.as_deref(), Some("banana bread"));
        assert_eq!(amounts.evidence.expected.as_deref(), Some("Rp48.000"));
        assert_eq!(amounts.evidence.found, "Rp48.000");
        let page_count = result
            .checks
            .iter()
            .find(|check| check.name == "page_count")
            .unwrap();
        assert_eq!(
            (
                page_count.evidence.expected.as_deref(),
                page_count.evidence.found.as_str()
            ),
            (Some("1"), "1")
        );
        let proposal_check = result
            .checks
            .iter()
            .find(|check| check.name == "proposal_matches_instruction")
            .unwrap();
        assert_eq!(
            proposal_check.evidence.expected.as_deref(),
            Some("banana bread: Rp48.000")
        );
        assert_eq!(proposal_check.evidence.found, "banana bread: Rp48.000");
        assert!(
            result
                .checks
                .iter()
                .all(|check| check.evidence.expected.is_some())
        );
    }

    #[test]
    fn the_pass_and_fail_rules_did_not_change() {
        let source = SourceVersion {
            source_id: "menu".into(),
            version: "1".into(),
            digest: "digest".into(),
        };
        let rows = [
            ("banana bread", 48_000),
            ("brownies", 30_000),
            ("muffin", 18_000),
        ]
        .into_iter()
        .enumerate()
        .map(|(position, (name, amount))| PriceRow {
            row: RowRef {
                source: source.clone(),
                position: position as u32,
            },
            name: name.into(),
            amount: Rupiah(amount),
        })
        .collect();
        let list = PriceList {
            source: source.clone(),
            name: String::new(),
            rows,
            line_totals: None,
            several_months: false,
            several_months_either_way: false,
        };
        let context = MenuContext {
            original: list.clone(),
            approved: None,
            confirmed: Vec::new(),
        };
        let expected =
            ExpectedMenu::from_instruction("Change banana bread to 48,000", &context).unwrap();
        let mut observed = ObservedMenu {
            source: source.clone(),
            page_count: 1,
            bare_pages: 0,
            page_size: (595.0, 842.0),
            title: None,
            rows: list
                .rows
                .iter()
                .map(|r| ObservedRow {
                    name: r.name.clone(),
                    amount: format_rupiah(r.amount),
                    bounds: [0.0; 4],
                    visible: true,
                })
                .collect(),
            output_digest: "output".into(),
        };
        observed.rows[0].name = "renamed bread".into();
        let proposal = Proposal {
            source: source.clone(),
            changes: vec![ProposedChange {
                position: 0,
                amount: Rupiah(48_000),
            }],
            operation: "Change banana bread to 48,000".into(),
            output_digest: "output".into(),
        };
        let result = verify_result(&expected, &observed, &proposal);
        assert_eq!(
            result
                .checks
                .iter()
                .find(|check| check.name == "amounts")
                .unwrap()
                .state,
            CheckState::Pass
        );
        observed.page_count = 0;
        observed.output_digest.clear();
        let result = verify_result(&expected, &observed, &proposal);
        let digest = result
            .checks
            .iter()
            .find(|check| check.name == "output_digest")
            .unwrap();
        assert_eq!(digest.state, CheckState::Missing);
        assert_eq!(digest.evidence.found, "");
    }

    #[test]
    fn a_second_correction_keeps_the_first() {
        let source = SourceVersion {
            source_id: "menu".into(),
            version: "1".into(),
            digest: "digest".into(),
        };
        let rows = [
            ("banana bread", 45_000),
            ("brownies", 30_000),
            ("muffin", 18_000),
        ]
        .into_iter()
        .enumerate()
        .map(|(position, (name, amount))| PriceRow {
            row: RowRef {
                source: source.clone(),
                position: position as u32,
            },
            name: name.into(),
            amount: Rupiah(amount),
        })
        .collect();
        let published = |instruction: &str| Earlier {
            entry: Approved {
                instruction: instruction.into(),
                same_source: true,
            },
            published: true,
        };
        let context = replay(
            PriceList {
                source,
                name: String::new(),
                rows,
                line_totals: None,
                several_months: false,
                several_months_either_way: false,
            },
            &[
                published("Change banana bread to 48,000"),
                published("Raise brownies by 10%"),
            ],
            "Make the menu",
        )
        .unwrap()
        .context;
        assert_eq!(
            context
                .approved
                .unwrap()
                .rows
                .iter()
                .map(|row| row.amount.0)
                .collect::<Vec<_>>(),
            [48_000, 33_000, 18_000]
        );
    }

    #[test]
    fn a_relative_change_stays_with_the_file_it_was_given_for() {
        let source = SourceVersion {
            source_id: "menu".into(),
            version: "1".into(),
            digest: "digest".into(),
        };
        let rows = [
            ("banana bread", 45_000),
            ("brownies", 30_000),
            ("muffin", 18_000),
        ]
        .into_iter()
        .enumerate()
        .map(|(position, (name, amount))| PriceRow {
            row: RowRef {
                source: source.clone(),
                position: position as u32,
            },
            name: name.into(),
            amount: Rupiah(amount),
        })
        .collect();
        let context = MenuContext {
            original: PriceList {
                source,
                name: String::new(),
                rows,
                line_totals: None,
                several_months: false,
                several_months_either_way: false,
            },
            approved: None,
            confirmed: Vec::new(),
        };
        for instruction in [
            "Raise brownies by 10%",
            "Make brownies the same price as banana bread",
        ] {
            assert!(
                matches!(ground_again(&Approved { instruction: instruction.into(), same_source: false }, &context), Err(Question::UnclearBase { named, .. }) if named.is_empty())
            );
            assert!(
                ground_again(
                    &Approved {
                        instruction: instruction.into(),
                        same_source: true
                    },
                    &context
                )
                .is_ok()
            );
        }
        assert!(
            ground_again(
                &Approved {
                    instruction: "Change banana bread to 48,000".into(),
                    same_source: false
                },
                &context
            )
            .is_ok()
        );
        assert!(
            ground_again(
                &Approved {
                    instruction: "Change banana bread to 48,000".into(),
                    same_source: true
                },
                &context
            )
            .is_ok()
        );
        for instruction in [
            "Set brownies to 31,000",
            "Ubah brownies menjadi 31.000",
            "Make the menu",
        ] {
            let direction = ground_again(
                &Approved {
                    instruction: instruction.into(),
                    same_source: false,
                },
                &context,
            )
            .unwrap();
            assert!(!direction.depends_on_amounts, "{instruction}");
        }
        for instruction in [
            "Raise brownies by 10%",
            "Lower brownies by 1,000",
            "Make brownies the same price as banana bread",
            "Samakan brownies dengan banana bread",
        ] {
            assert!(
                ground_again(
                    &Approved {
                        instruction: instruction.into(),
                        same_source: true
                    },
                    &context
                )
                .unwrap()
                .depends_on_amounts,
                "{instruction}"
            );
        }
        let mixed = "Raise brownies by 10% and Change muffin to 20,000";
        assert!(matches!(
            ground_again(
                &Approved {
                    instruction: mixed.into(),
                    same_source: false
                },
                &context
            ),
            Err(Question::UnclearBase { .. })
        ));
        assert!(
            ground_again(
                &Approved {
                    instruction: mixed.into(),
                    same_source: true
                },
                &context
            )
            .unwrap()
            .depends_on_amounts
        );
    }

    #[test]
    fn no_other_rows_is_not_shown_as_a_price() {
        let source = SourceVersion {
            source_id: "menu".into(),
            version: "1".into(),
            digest: "digest".into(),
        };
        let list = PriceList {
            source: source.clone(),
            name: String::new(),
            rows: vec![PriceRow {
                row: RowRef {
                    source: source.clone(),
                    position: 0,
                },
                name: "banana bread".into(),
                amount: Rupiah(45_000),
            }],
            line_totals: None,
            several_months: false,
            several_months_either_way: false,
        };
        let context = MenuContext {
            original: list,
            approved: None,
            confirmed: Vec::new(),
        };
        let expected =
            ExpectedMenu::from_instruction("Change banana bread to 48,000", &context).unwrap();
        let observed = ObservedMenu {
            source: source.clone(),
            page_count: 1,
            bare_pages: 0,
            page_size: (595.0, 842.0),
            title: None,
            rows: vec![ObservedRow {
                name: "banana bread".into(),
                amount: format_rupiah(Rupiah(48_000)),
                bounds: [0.0; 4],
                visible: true,
            }],
            output_digest: "output".into(),
        };
        let proposal = Proposal {
            source,
            changes: Vec::new(),
            operation: "Change banana bread to 48,000".into(),
            output_digest: "output".into(),
        };
        let result = verify_result(&expected, &observed, &proposal);
        let check = result
            .checks
            .iter()
            .find(|check| check.name == "unchanged_rows")
            .unwrap();
        assert_eq!(
            serde_json::to_value(&check.evidence).unwrap(),
            serde_json::json!({"found":"0"})
        );
    }

    #[test]
    fn a_question_names_its_kind_without_prose() {
        let questions = [
            Question::MissingProduct {
                named: "secret-file".into(),
                text: "private text".into(),
            },
            Question::DuplicateName {
                named: "bread".into(),
                positions: vec![1, 3],
                text: "private text".into(),
            },
            Question::UnclearAmount {
                text: "private text".into(),
            },
            Question::UncertainCurrency {
                text: "private text".into(),
            },
            Question::UnclearBase {
                named: "bread".into(),
                text: "private text".into(),
            },
            Question::UnclearTarget {
                text: "private text".into(),
            },
            Question::UnclearOperation {
                text: "private text".into(),
            },
            Question::RoundingNeeded {
                numerator: 1,
                denominator: 2,
                text: "private text".into(),
            },
            Question::UnsupportedFormat {
                text: "private text".into(),
            },
        ];
        for question in questions {
            let detail = question.detail();
            assert!(!detail.to_string().contains("private text"));
        }
        assert_eq!(
            Question::MissingProduct {
                named: "bread".into(),
                text: "private text".into()
            }
            .detail(),
            json!({"code":"missing_product","named":"bread"})
        );
        assert_eq!(
            Question::DuplicateName {
                named: "bread".into(),
                positions: vec![1, 3],
                text: "private text".into()
            }
            .detail(),
            json!({"code":"duplicate_name","named":"bread","rows":[1,3]})
        );
        assert_eq!(
            Question::UnclearBase {
                named: String::new(),
                text: "private text".into()
            }
            .detail(),
            json!({"code":"unclear_base"})
        );
    }
}

pub const MENU_PURPOSE: &str = "menu_matches_source";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposedChange {
    pub position: u32,
    pub amount: Rupiah,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    pub source: SourceVersion,
    pub changes: Vec<ProposedChange>,
    pub operation: String,
    pub output_digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedMenu {
    source: PriceList,
    result: PriceList,
    instruction: String,
    title: Option<String>,
    changes: Vec<ProposedChange>,
    total: Option<Rupiah>,
}

impl ExpectedMenu {
    /// The new amounts, relative to the list the instruction starts from.
    pub fn changes(&self) -> &[ProposedChange] {
        &self.changes
    }

    pub fn from_instruction(instruction: &str, context: &MenuContext) -> Result<Self, Question> {
        let direction = ground_instruction(instruction, context)?;
        let result = apply_direction(&direction, context)?;
        let source = context
            .approved
            .as_ref()
            .unwrap_or(&context.original)
            .clone();
        let changes = direction
            .changes
            .iter()
            .map(|c| ProposedChange {
                position: c.row.position,
                amount: c.amount,
            })
            .collect();
        Ok(Self {
            source,
            result,
            instruction: instruction.into(),
            title: None,
            changes,
            total: None,
        })
    }
    /// The sum the file must show under its rows.
    pub fn total(&self) -> Option<Rupiah> {
        self.total
    }
    pub fn with_total(mut self) -> Result<Self, Question> {
        self.total = Some(sum(&self.result.rows)?);
        Ok(self)
    }
    pub fn with_title(mut self, title: &str) -> Self {
        self.title = Some(title.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObservedTitle {
    pub text: String,
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObservedRow {
    pub name: String,
    pub amount: String,
    pub bounds: [f32; 4],
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObservedMenu {
    pub source: SourceVersion,
    pub page_count: usize,
    /// Pages that carry no row, which would print as blank sheets.
    pub bare_pages: usize,
    pub page_size: (f32, f32),
    pub title: Option<ObservedTitle>,
    pub rows: Vec<ObservedRow>,
    pub output_digest: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Pass,
    Fail,
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    pub state: CheckState,
    pub evidence: Evidence,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerificationStatus {
    Checked { purpose: String },
    Incomplete,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verification {
    pub source: SourceVersion,
    pub output_digest: String,
    pub purpose: String,
    pub checks: Vec<Check>,
    pub status: VerificationStatus,
}

pub fn format_rupiah(amount: Rupiah) -> String {
    let digits = amount.0.to_string();
    let mut out = String::from("Rp");
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

fn first_difference(expected: &[(String, String)], observed: &[(String, String)]) -> usize {
    let length = expected.len().max(observed.len());
    (0..length)
        .find(|index| expected.get(*index) != observed.get(*index))
        .unwrap_or(0)
}

fn pair_at(
    expected: &[(String, String)],
    observed: &[(String, String)],
    index: usize,
) -> (String, String, String) {
    let e = expected.get(index);
    let o = observed.get(index);
    (
        e.map(|x| x.0.clone())
            .or_else(|| o.map(|x| x.0.clone()))
            .unwrap_or_default(),
        e.map(|x| x.1.clone()).unwrap_or_default(),
        o.map(|x| x.1.clone()).unwrap_or_default(),
    )
}

fn source_label(source: &SourceVersion) -> String {
    format!("{}@{} {}", source.source_id, source.version, source.digest)
}

fn change_text(changes: &[ProposedChange], rows: &[PriceRow]) -> String {
    changes
        .iter()
        .map(|change| {
            let name = rows
                .get(change.position as usize)
                .map(|row| row.name.clone())
                .unwrap_or_else(|| format!("#{}", change.position + 1));
            format!("{name}: {}", format_rupiah(change.amount))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn verify_result(
    expected: &ExpectedMenu,
    observed: &ObservedMenu,
    proposal: &Proposal,
) -> Verification {
    // A list with a total is compared without its last line, which is checked
    // on its own.
    let total_line = expected
        .total
        .and(observed.rows.last())
        .filter(|row| row.name == "Total");
    let rows = &observed.rows[..observed.rows.len() - usize::from(total_line.is_some())];
    let expected_names: Vec<_> = expected
        .result
        .rows
        .iter()
        .map(|r| r.name.clone())
        .collect();
    let observed_names: Vec<_> = rows.iter().map(|r| r.name.clone()).collect();
    let mut sorted_expected = expected_names.clone();
    let mut sorted_observed = observed_names.clone();
    sorted_expected.sort();
    sorted_observed.sort();
    let mut checks = Vec::new();
    let mut add = |name: &'static str, pass: bool, missing: bool, evidence: Evidence| {
        checks.push(Check {
            name,
            state: if missing {
                CheckState::Missing
            } else if pass {
                CheckState::Pass
            } else {
                CheckState::Fail
            },
            evidence,
        });
    };
    let source_expected = source_label(&expected.source.source);
    let source_found = if observed.source != expected.source.source {
        source_label(&observed.source)
    } else if proposal.source != expected.source.source {
        source_label(&proposal.source)
    } else {
        source_label(&observed.source)
    };
    add(
        "source_unchanged",
        observed.source == expected.source.source && proposal.source == expected.source.source,
        false,
        evidence(None, &source_expected, &source_found),
    );
    add(
        "instruction_grounded",
        !expected.instruction.is_empty(),
        false,
        evidence(None, &expected.instruction, &expected.instruction),
    );
    let changes_match = proposal.changes == expected.changes;
    let (proposal_expected, proposal_found) =
        if changes_match && proposal.operation != expected.instruction {
            (expected.instruction.clone(), proposal.operation.clone())
        } else {
            (
                change_text(&expected.changes, &expected.result.rows),
                change_text(&proposal.changes, &expected.result.rows),
            )
        };
    add(
        "proposal_matches_instruction",
        changes_match && proposal.operation == expected.instruction,
        false,
        evidence(None, &proposal_expected, &proposal_found),
    );
    // As many pages as the rows take, each with rows on it.
    add(
        "page_count",
        observed.bare_pages == 0,
        observed.page_count == 0,
        evidence(
            None,
            &(observed.page_count - observed.bare_pages).to_string(),
            &if observed.page_count == 0 {
                String::new()
            } else {
                observed.page_count.to_string()
            },
        ),
    );
    let page_size = format!("{:.0}x{:.0}", observed.page_size.0, observed.page_size.1);
    add(
        "page_size",
        (observed.page_size.0 - 595.276).abs() < 1.0 && (observed.page_size.1 - 841.89).abs() < 1.0,
        observed.page_count == 0,
        evidence(
            None,
            "595x842",
            &if observed.page_count == 0 {
                String::new()
            } else {
                page_size
            },
        ),
    );
    let title_found = observed
        .title
        .as_ref()
        .filter(|t| t.visible)
        .map(|t| t.text.as_str())
        .unwrap_or("");
    let title_expected = expected.title.as_deref().unwrap_or("");
    add(
        "title",
        expected
            .title
            .as_ref()
            .zip(observed.title.as_ref())
            .is_some_and(|(e, o)| e == &o.text && o.visible),
        observed.page_count == 0 || expected.title.is_none(),
        evidence(
            None,
            title_expected,
            if observed.page_count == 0 {
                ""
            } else {
                title_found
            },
        ),
    );
    let order_expected: Vec<_> = expected_names
        .iter()
        .map(|n| (n.clone(), n.clone()))
        .collect();
    let order_found: Vec<_> = observed_names
        .iter()
        .map(|n| (n.clone(), n.clone()))
        .collect();
    let index = first_difference(&order_expected, &order_found);
    let (_item, e, f) = pair_at(&order_expected, &order_found, index);
    add(
        "row_order",
        observed_names == expected_names,
        observed.page_count == 0,
        evidence(Some((index + 1).to_string()), &e, &f),
    );
    let sorted_e: Vec<_> = sorted_expected
        .iter()
        .map(|n| (n.clone(), n.clone()))
        .collect();
    let sorted_f: Vec<_> = sorted_observed
        .iter()
        .map(|n| (n.clone(), n.clone()))
        .collect();
    let index = first_difference(&sorted_e, &sorted_f);
    let (_, e, f) = pair_at(&sorted_e, &sorted_f, index);
    add(
        "names",
        sorted_expected == sorted_observed,
        observed.page_count == 0,
        evidence(None, &e, &f),
    );
    add(
        "row_count",
        expected_names.len() == observed_names.len(),
        observed.page_count == 0,
        evidence(
            None,
            &expected_names.len().to_string(),
            &if observed.page_count == 0 {
                String::new()
            } else {
                observed_names.len().to_string()
            },
        ),
    );
    let amounts_pass = rows.len() == expected.result.rows.len()
        && rows
            .iter()
            .zip(&expected.result.rows)
            .all(|(a, b)| a.amount == format_rupiah(b.amount));
    let mut amount_index = rows
        .iter()
        .zip(&expected.result.rows)
        .position(|(a, b)| a.amount != format_rupiah(b.amount))
        .unwrap_or(0);
    if !amounts_pass
        && amount_index == 0
        && rows
            .first()
            .zip(expected.result.rows.first())
            .is_some_and(|(a, b)| a.amount == format_rupiah(b.amount))
    {
        amount_index = rows.len().min(expected.result.rows.len());
    }
    if amounts_pass && !expected.changes.is_empty() {
        amount_index = expected.changes[0].position as usize;
    }
    let amount_item = expected
        .result
        .rows
        .get(amount_index)
        .map(|r| r.name.clone())
        .or_else(|| rows.get(amount_index).map(|r| r.name.clone()))
        .unwrap_or_default();
    let amount_expected = expected
        .result
        .rows
        .get(amount_index)
        .map(|r| format_rupiah(r.amount))
        .unwrap_or_default();
    let amount_found = rows
        .get(amount_index)
        .map(|r| r.amount.clone())
        .unwrap_or_default();
    add(
        "amounts",
        amounts_pass,
        observed.page_count == 0,
        evidence(
            if amount_item.is_empty() {
                None
            } else {
                Some(amount_item)
            },
            &amount_expected,
            if observed.page_count == 0 {
                ""
            } else {
                &amount_found
            },
        ),
    );
    let unchanged: Vec<_> = rows
        .iter()
        .zip(&expected.source.rows)
        .zip(&expected.result.rows)
        .filter(|((_, source), result)| source.amount == result.amount)
        .map(|((found, source), _)| (source, found))
        .collect();
    let unchanged_pass = rows
        .iter()
        .zip(&expected.source.rows)
        .zip(&expected.result.rows)
        .all(|((found, source), result)| {
            source.amount != result.amount || found.amount == format_rupiah(source.amount)
        });
    let (item, unchanged_expected, unchanged_found) = unchanged
        .iter()
        .find(|(source, found)| found.amount != format_rupiah(source.amount))
        .map(|(source, found)| {
            (
                source.name.clone(),
                format_rupiah(source.amount),
                found.amount.clone(),
            )
        })
        .or_else(|| {
            unchanged.first().map(|(source, found)| {
                (
                    source.name.clone(),
                    format_rupiah(source.amount),
                    found.amount.clone(),
                )
            })
        })
        .unwrap_or_else(|| (String::new(), String::new(), "0".into()));
    let mut unchanged_evidence = evidence(
        Some(item),
        &unchanged_expected,
        if observed.page_count == 0 {
            ""
        } else {
            &unchanged_found
        },
    );
    // With no other row there is nothing to expect, only a count of none.
    if unchanged.is_empty() {
        unchanged_evidence.item = None;
        unchanged_evidence.expected = None;
    }
    add(
        "unchanged_rows",
        unchanged_pass,
        observed.page_count == 0,
        unchanged_evidence,
    );
    let visible_count = rows.iter().filter(|r| r.visible).count();
    let visible_expected = if rows.is_empty() {
        expected.result.rows.len()
    } else {
        rows.len()
    };
    let visible_found = if observed.page_count == 0 {
        String::new()
    } else {
        visible_count.to_string()
    };
    add(
        "visible_rows",
        visible_count > 0 && visible_count == rows.len(),
        observed.page_count == 0,
        evidence(None, &visible_expected.to_string(), &visible_found),
    );
    add(
        "output_digest",
        !observed.output_digest.is_empty() && observed.output_digest == proposal.output_digest,
        observed.page_count == 0 || observed.output_digest.is_empty(),
        evidence(
            None,
            &proposal.output_digest,
            if observed.page_count == 0 {
                ""
            } else {
                &observed.output_digest
            },
        ),
    );
    if let Some(total) = expected.total {
        let total = format_rupiah(total);
        let found = total_line.map_or("", |row| row.amount.as_str());
        let mut total_evidence = evidence(Some("Total".into()), &total, found);
        if observed.page_count == 0 {
            total_evidence.found.clear();
        }
        let pass = total_line.is_some_and(|row| row.visible) && found == total;
        checks.push(Check {
            name: "total",
            state: if observed.page_count == 0 {
                CheckState::Missing
            } else if pass {
                CheckState::Pass
            } else {
                CheckState::Fail
            },
            evidence: total_evidence,
        });
    }
    let status = if checks.iter().any(|c| c.state == CheckState::Fail) {
        VerificationStatus::Rejected
    } else if checks.iter().any(|c| c.state == CheckState::Missing) {
        VerificationStatus::Incomplete
    } else {
        VerificationStatus::Checked {
            purpose: MENU_PURPOSE.into(),
        }
    };
    Verification {
        source: observed.source.clone(),
        output_digest: observed.output_digest.clone(),
        purpose: MENU_PURPOSE.into(),
        checks,
        status,
    }
}
