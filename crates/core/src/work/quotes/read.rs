use super::*;
use crate::work::menu::grouped_amount;

const PACK: &[&str] = &[
    "pack", "packs", "pak", "paket", "bundle", "bundles", "ikat", "carton", "cartons", "karton",
    "dus", "bal",
];
const GROUPS: &[&str] = &[
    "dozen", "dozens", "lusin", "selusin", "gross", "kodi", "sekodi", "rim", "serim", "hundred",
    "ratus", "seratus",
];
const DELIVERY: &[&str] = &[
    "delivery",
    "shipping",
    "ongkir",
    "ongkos kirim",
    "biaya kirim",
    "pengiriman",
];
// A price or charge is firm only when every other word beside it is one of these.
const KNOWN: &[&str] = &[
    "a",
    "all",
    "an",
    "and",
    "are",
    "at",
    "berisi",
    "biaya",
    "charge",
    "charges",
    "contain",
    "contains",
    "contents",
    "cost",
    "costs",
    "dalam",
    "dan",
    "delivery",
    "dengan",
    "each",
    "every",
    "fee",
    "for",
    "harga",
    "hold",
    "holds",
    "idr",
    "in",
    "is",
    "isi",
    "juta",
    "jt",
    "k",
    "kirim",
    "million",
    "of",
    "on",
    "one",
    "ongkir",
    "ongkos",
    "order",
    "orders",
    "our",
    "pengiriman",
    "per",
    "pesanan",
    "plus",
    "price",
    "prices",
    "rb",
    "ribu",
    "rp",
    "rupiah",
    "satu",
    "satuan",
    "sell",
    "semua",
    "setiap",
    "shipping",
    "sold",
    "sudah",
    "the",
    "thousand",
    "tiap",
    "untuk",
    "we",
    "whole",
    "with",
];
const MEASURES: &[&str] = &[
    "x", "cm", "mm", "m", "gsm", "g", "gr", "kg", "ml", "l", "oz", "inch",
];
const NEGATORS: &[&str] = &[
    "not",
    "no",
    "never",
    "neither",
    "belum",
    "blm",
    "tidak",
    "tdk",
    "bukan",
    "excluding",
    "excludes",
    "excluded",
    "excl",
];
const FOREIGN: &[&str] = &[
    "usd", "eur", "gbp", "jpy", "sgd", "myr", "aud", "cny", "rmb", "rm", "thb", "krw", "vnd",
    "php", "inr", "hkd", "chf", "dollar", "dollars", "dolar", "ringgit", "baht", "yuan", "peso",
    "pesos", "rupee", "rupees",
];
const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "januari",
    "februari",
    "maret",
    "mei",
    "juni",
    "juli",
    "agustus",
    "oktober",
    "desember",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "agu",
    "sep",
    "oct",
    "okt",
    "nov",
    "dec",
    "des",
];
// Words that limit who gets a charge, even when they stand in another sentence.
const DETACHED: &[&str] = &[
    "if",
    "jika",
    "kalau",
    "only",
    "hanya",
    "khusus",
    "above",
    "di atas",
    "minimum",
    "minimal",
    "min",
    "moq",
    "or more",
    "atau lebih",
    "orders of",
    "order over",
    "orders over",
    "pembelian",
];
const ITEMS: &[&[&str]] = &[
    &["box", "boxes", "kotak", "kardus", "boks"],
    &["bag", "bags", "kantong"],
    &["cup", "cups", "gelas"],
    &["bottle", "bottles", "botol"],
    &["lid", "lids", "tutup"],
    &["sheet", "sheets", "lembar"],
    &["piece", "pieces", "pc", "pcs", "buah", "biji"],
];
fn words(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .collect()
}
fn first_word(s: &str) -> &str {
    s.split(|c: char| !c.is_alphanumeric() && c != '_')
        .find(|w| !w.is_empty())
        .unwrap_or("")
}
fn item_word(word: &str, item: &str) -> bool {
    ITEMS.iter().any(|group| group.contains(&word)) || item_matches(word, item)
}
fn number_word(word: &str) -> bool {
    let digits = word
        .strip_prefix("rp")
        .or_else(|| word.strip_prefix("idr"))
        .unwrap_or(word);
    digits.starts_with(|c: char| c.is_numeric())
        && ["", "k", "rb", "jt"].contains(&digits.trim_start_matches(char::is_numeric))
}
fn priced_line_understood(s: &str, item: &str, allow_validity: bool) -> bool {
    let w = words(s);
    w.iter().enumerate().all(|(i, word)| {
        KNOWN.contains(word)
            || number_word(word)
            || PACK.contains(word)
            || GROUPS.contains(word)
            || MEASURES.contains(word)
            || item_word(word, item)
            || (allow_validity && terms::is_validity_word(word))
            // A description of the counted thing, as in "of 36 paper cups".
            || (i >= 2
                && ["of", "isi"].contains(&w[i - 2])
                && number_word(w[i - 1])
                && w.get(i + 1).is_some_and(|next| item_word(next, item)))
    })
}
fn bad_delivery_basis(s: &str) -> bool {
    let order = [
        "order",
        "delivery",
        "shipment",
        "pesanan",
        "pengiriman",
        "kirim",
    ];
    words(s)
        .windows(2)
        .any(|w| ["per", "tiap", "setiap"].contains(&w[0]) && !order.contains(&w[1]))
        || s.split_once('/')
            .is_some_and(|(_, tail)| !order.contains(&first_word(tail)))
}
// "include" starts a clause of its own, so what the sentence said before it must be checked.
fn words_before_include(before: &str, item: &str) -> Vec<String> {
    let sentence = before
        .trim_end()
        .rsplit(['.', ';', '!', '?'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let w = words(&sentence);
    let from = w
        .iter()
        .rposition(|word| number_word(word) || PACK.contains(word) || item_word(word, item))
        .map_or(0, |i| i + 1);
    w[from..].iter().map(|word| word.to_string()).collect()
}
fn has(s: &str, terms: &[&str]) -> bool {
    let w = words(s);
    terms.iter().any(|t| {
        if t.contains([' ', '-']) {
            !phrase_ranges(s, t).is_empty()
        } else {
            w.contains(t)
        }
    })
}
fn item_matches(a: &str, b: &str) -> bool {
    ITEMS.iter().any(|g| g.contains(&a) && g.contains(&b))
        || a == b
        || a.strip_suffix("es") == Some(b)
        || b.strip_suffix("es") == Some(a)
        || a.strip_suffix('s') == Some(b)
        || b.strip_suffix('s') == Some(a)
}
fn item_in(s: &str, item: &str) -> bool {
    words(s)
        .iter()
        .any(|w| item_matches(&w.to_lowercase(), item))
}
#[derive(Clone)]
struct Clause {
    text: String,
    line: u32,
    start: usize,
}
impl Clause {
    fn place(&self) -> Place {
        Place {
            line: self.line,
            words: self.text.clone(),
        }
    }
}
fn phrase_prefix(text: &str, phrase: &str) -> Option<usize> {
    let mut rest = text;
    for (i, word) in phrase.split(' ').enumerate() {
        if i != 0 {
            if !rest.starts_with(char::is_whitespace) {
                return None;
            }
            rest = rest.trim_start_matches(char::is_whitespace);
        }
        rest = rest.strip_prefix(word)?;
    }
    if rest.chars().next().is_some_and(|ch| ch.is_alphanumeric()) {
        return None;
    }
    Some(text.len() - rest.len())
}
fn phrase_ranges(text: &str, phrase: &str) -> Vec<std::ops::Range<usize>> {
    text.char_indices()
        .filter_map(|(i, _)| {
            if i > 0
                && text[..i]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric)
            {
                return None;
            }
            phrase_prefix(&text[i..], phrase).map(|len| i..i + len)
        })
        .collect()
}
fn mask_dates(lower: &str, clause_start: usize, clause_dates: &[&terms::DateSpan]) -> String {
    if clause_dates.is_empty() {
        return lower.to_string();
    }
    let mut bytes = lower.as_bytes().to_vec();
    for d in clause_dates {
        let start = d.range.start.saturating_sub(clause_start);
        let end = d.range.end.saturating_sub(clause_start).min(bytes.len());
        if start < end {
            bytes[start..end].fill(b' ');
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| lower.to_string())
}
fn clauses(text: &str, dates: &[terms::DateSpan]) -> Vec<Clause> {
    let mut out = Vec::new();
    let mut offset = 0;
    for (i, line) in text.split_inclusive('\n').enumerate() {
        let line = line.trim_end_matches(['\r', '\n']);
        let lower = line.to_ascii_lowercase();
        let mut starts = vec![0];
        let mut ends = Vec::new();
        let bytes = line.as_bytes();
        let mut j = 0;
        while j < bytes.len() {
            if !line.is_char_boundary(j) {
                j += 1;
                continue;
            }
            let abs = offset + j;
            if dates
                .iter()
                .any(|d| d.range.start <= abs && abs < d.range.end)
            {
                j += 1;
                continue;
            }
            let tail = &lower[j..];
            if tail.starts_with(char::is_whitespace) {
                let next = tail.trim_start_matches(char::is_whitespace);
                let leading = tail.len() - next.len();
                let separator = ["plus", "and", "with", "dan", "dengan", "+"]
                    .iter()
                    .find_map(|word| {
                        next.strip_prefix(word)
                            .filter(|rest| rest.starts_with(char::is_whitespace))
                            .map(|rest| {
                                let trailing =
                                    rest.len() - rest.trim_start_matches(char::is_whitespace).len();
                                leading + word.len() + trailing
                            })
                    });
                if let Some(n) = separator {
                    ends.push(j);
                    starts.push(j + n);
                    j += n;
                    continue;
                }
            }
            let special = [
                "not including",
                "belum termasuk",
                "tidak termasuk",
                "sudah termasuk",
                "termasuk",
                "including",
                "includes",
                "include",
                "excluding",
                "excludes",
                "excl",
            ]
            .iter()
            .find_map(|phrase| {
                (j == 0
                    || !lower[..j]
                        .chars()
                        .next_back()
                        .is_some_and(char::is_alphanumeric))
                .then(|| phrase_prefix(tail, phrase))
                .flatten()
            });
            if let Some(matched) = special {
                if j > *starts.last().unwrap_or(&0) {
                    ends.push(j);
                    starts.push(j);
                }
                j += matched;
                continue;
            }
            let c = bytes[j];
            if matches!(c, b';' | b'(' | b')' | b'.' | b',') {
                let inside_number = matches!(c, b'.' | b',')
                    && j > 0
                    && line[..j].chars().next_back().is_some_and(char::is_numeric)
                    && (line[j + 1..].chars().next().is_some_and(char::is_numeric)
                        || bytes.get(j + 1) == Some(&b'-'));
                let abbreviation = c == b'.'
                    && ["rp", "idr", "min", "no", "approx"]
                        .iter()
                        .any(|s| lower[..j].ends_with(s));
                if !inside_number && !abbreviation {
                    ends.push(j);
                    starts.push(j + 1);
                }
            }
            j += 1;
        }
        ends.push(line.len());
        for (a, b) in starts.into_iter().zip(ends) {
            if a > b {
                continue;
            }
            let part = &line[a..b];
            let trimmed = part.trim();
            let trimmed = if a == 0 {
                match trimmed.chars().next() {
                    Some(bullet @ ('-' | '*' | '•')) => {
                        let tail = &trimmed[bullet.len_utf8()..];
                        if tail.starts_with(char::is_whitespace) {
                            tail.trim_start()
                        } else {
                            trimmed
                        }
                    }
                    _ => trimmed,
                }
            } else {
                trimmed
            };
            if !trimmed.is_empty() {
                let pos = line[a..b].find(trimmed).unwrap_or(0) + a;
                out.push(Clause {
                    text: trimmed.into(),
                    line: i as u32 + 1,
                    start: offset + pos,
                });
            }
        }
        offset += text[offset..]
            .find('\n')
            .map_or(text.len() - offset, |n| n + 1);
    }
    out
}
#[derive(Clone)]
struct Num {
    start: usize,
    end: usize,
    value: Option<u64>,
    amount: bool,
    count: bool,
    firm: bool,
    mark: bool,
    marked: bool,
}
fn numbers(s: &str, item: &str) -> Vec<Num> {
    let lower = s.to_ascii_lowercase();
    let b = lower.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let pack = has(&lower, PACK);
    let money_line = has(&lower, DELIVERY)
        || has(
            &lower,
            &[
                "price", "prices", "harga", "biaya", "fee", "charge", "cost", "costs", "handling",
            ],
        );
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        if i > 0
            && lower[..i]
                .chars()
                .next_back()
                .is_some_and(char::is_alphabetic)
            && !lower[..i].ends_with("rp")
            && !lower[..i].ends_with("idr")
        {
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            continue;
        }
        i += 1;
        while i < b.len()
            && (b[i].is_ascii_digit()
                || ((b[i] == b'.' || b[i] == b',') && b.get(i + 1).is_some_and(u8::is_ascii_digit)))
        {
            i += 1;
        }
        let end = i;
        let before = lower[..start].trim_end();
        let after = lower[end..]
            .trim_start_matches([',', '.', '-'])
            .trim_start();
        let mark = before.ends_with("rp")
            || before.ends_with("rp.")
            || before.ends_with("idr")
            || first_word(after) == "rupiah";
        let multiplier = [
            ("thousand", 1000),
            ("million", 1000000),
            ("ribu", 1000),
            ("juta", 1000000),
            ("rb", 1000),
            ("jt", 1000000),
        ]
        .iter()
        .find(|(w, _)| {
            after.starts_with(w)
                && after[w.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphabetic())
        })
        .map(|(_, v)| *v)
        .or_else(|| {
            if lower[end..]
                .strip_prefix('k')
                .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
            {
                Some(1000)
            } else {
                None
            }
        });
        let number = &lower[start..end];
        let parse = || -> Option<u64> {
            if let Some(mult) = multiplier {
                if let Some((a, b)) = number.split_once(['.', ',']) {
                    if b.is_empty()
                        || b.len() > 2
                        || b.contains(['.', ','])
                        || (a.len() > 1 && a.starts_with('0'))
                    {
                        return None;
                    }
                    let whole: u64 = a.parse().ok()?;
                    let fraction: u64 = b.parse().ok()?;
                    return whole
                        .checked_mul(mult)?
                        .checked_add(fraction.checked_mul(mult / 10_u64.pow(b.len() as u32))?);
                }
                if number.len() > 1 && number.starts_with('0') {
                    return None;
                }
                return number.parse::<u64>().ok()?.checked_mul(mult);
            }
            if number.len() > 1 && number.starts_with('0') {
                return None;
            }
            let base = if number.ends_with(",00") && number.contains('.')
                || number.ends_with(".00") && number.contains(',')
            {
                &number[..number.len() - 3]
            } else {
                number
            };
            grouped_amount(base).map(|v| v.0)
        };
        let direct = first_word(after);
        let measure = MEASURES.contains(&direct)
            || [
                "km", "hari", "day", "days", "week", "weeks", "minggu", "hour", "hours", "jam",
            ]
            .contains(&direct)
            || after.starts_with(['%', '×'])
            || before.ends_with('×')
            || before.ends_with('x');
        let count_word = PACK.contains(&direct) || item_word(direct, item);
        let value = parse();
        let after_month = before
            .rsplit(|c: char| !c.is_alphanumeric())
            .next()
            .is_some_and(|word| MONTHS.contains(&word));
        let year = value.is_some_and(|v| (1900..=2099).contains(&v))
            && !count_word
            && !number.contains(['.', ','])
            && (after_month || (!pack && !money_line));
        let amount = mark
            || multiplier.is_some()
            || (!count_word
                && !measure
                && !year
                && (value.is_some_and(|v| number.contains(['.', ',']) || v >= 1000)
                    || (number.contains(['.', ',']) && (pack || money_line))));
        let sign_context = ["rp.", "idr", "rp"]
            .iter()
            .find_map(|mark| before.strip_suffix(mark))
            .unwrap_or(before);
        let negative = sign_context.strip_suffix(['-', '−']).is_some_and(|prior| {
            prior
                .chars()
                .next_back()
                .is_none_or(|ch| !ch.is_alphanumeric())
        });
        let firm = ![
            "from",
            "starting at",
            "mulai",
            "mulai dari",
            "about",
            "around",
            "approx",
            "approx.",
            "approximately",
            "estimated",
            "estimasi",
            "sekitar",
            "kira-kira",
            "up to",
            "hingga",
            "sampai",
            "±",
            "~",
        ]
        .iter()
        .any(|w| {
            before.ends_with(w)
                || before
                    .strip_suffix("rp")
                    .or_else(|| before.strip_suffix("rp."))
                    .or_else(|| before.strip_suffix("idr"))
                    .is_some_and(|s| s.trim_end().ends_with(w))
        });
        out.push(Num {
            start,
            end,
            value: if negative { None } else { value },
            amount,
            count: !amount && !measure && !year,
            firm,
            mark,
            marked: mark || multiplier.is_some(),
        });
    }
    out
}
fn free_phrase(s: &str) -> Option<std::ops::Range<usize>> {
    let free = [
        "free",
        "gratis",
        "bebas",
        "included",
        "include",
        "includes",
        "including",
        "termasuk",
    ];
    let delivery = [
        "delivery",
        "shipping",
        "ongkir",
        "ongkos kirim",
        "biaya kirim",
        "pengiriman",
    ];
    for first in free {
        for a in phrase_ranges(s, first) {
            for second in delivery {
                for b in phrase_ranges(s, second) {
                    let (start, end, between) = if a.end <= b.start {
                        (a.start, b.end, &s[a.end..b.start])
                    } else if b.end <= a.start {
                        (b.start, a.end, &s[b.end..a.start])
                    } else {
                        continue;
                    };
                    let tokens = words(between);
                    if tokens.iter().all(|word| *word == "is")
                        && between.chars().all(|ch| {
                            ch.is_whitespace()
                                || matches!(ch, ':' | '-' | '=' | '|')
                                || ch.is_alphabetic()
                        })
                    {
                        return Some(start..end);
                    }
                }
            }
        }
    }
    None
}
fn add_open(open: &mut Vec<OpenFact>, kind: OpenKind, side: Side, places: Vec<Place>) {
    if let Some(o) = open.iter_mut().find(|o| o.kind == kind) {
        for p in places {
            if !o.places.contains(&p) {
                o.places.push(p);
            }
        }
    } else {
        open.push(OpenFact {
            kind,
            side: Some(side),
            places,
        });
    }
}
fn fact(
    facts: &mut Vec<SourceFact>,
    kind: FactKind,
    value: u64,
    c: &Clause,
    range: std::ops::Range<usize>,
) {
    facts.push(SourceFact {
        kind,
        value,
        place: c.place(),
        range: c.start + range.start..c.start + range.end,
    });
}
pub fn read_offer(quote: &QuoteText, item: &str, side: Side) -> Offer {
    read_offer_on(quote, item, side, None)
}
pub(crate) fn read_offer_on(
    quote: &QuoteText,
    item: &str,
    side: Side,
    today: Option<Day>,
) -> Offer {
    let dates = terms::find_dates(&quote.text);
    let cs = clauses(&quote.text, &dates);
    let item = item.to_lowercase();
    let mut facts = Vec::new();
    let mut open = Vec::new();
    let mut delivery_mentions = Vec::new();
    let mut unclear_delivery = Vec::new();
    let folded = quote.text.to_ascii_lowercase();
    let currency = has(&folded, &["rp", "idr", "rupiah"])
        || words(&folded).iter().any(|word| {
            ["rp", "idr"].iter().any(|mark| {
                word.strip_prefix(mark)
                    .is_some_and(|rest| rest.starts_with(|ch: char| ch.is_ascii_digit()))
            })
        });
    let mut foreign = Vec::new();
    let mut amount_places = Vec::new();
    let detached: Vec<Place> = cs
        .iter()
        .filter(|c| {
            let s = c.text.to_ascii_lowercase();
            has(&s, DETACHED) && !has(&s, DELIVERY)
        })
        .map(Clause::place)
        .collect();
    for c in &cs {
        let s = c.text.to_ascii_lowercase();
        let clause_dates: Vec<&terms::DateSpan> = dates
            .iter()
            .filter(|d| d.range.start >= c.start && d.range.end <= c.start + c.text.len())
            .collect();
        let masked = mask_dates(&s, c.start, &clause_dates);
        let mut ns = numbers(&masked, &item);
        let whole_line = quote
            .text
            .lines()
            .nth(c.line as usize - 1)
            .unwrap_or("")
            .to_ascii_lowercase();
        let line = whole_line
            .trim_start()
            .trim_start_matches(['-', '*', '•'])
            .trim_start();
        let reference = [
            "phone",
            "tel",
            "telp",
            "telepon",
            "hp",
            "wa",
            "whatsapp",
            "fax",
            "ref",
            "quote no",
            "quotation no",
            "offer no",
            "no",
            "nomor",
            "jl",
            "jalan",
            "address",
            "alamat",
        ]
        .iter()
        .any(|prefix| {
            line.strip_prefix(prefix)
                .is_some_and(|rest| rest.chars().next().is_none_or(|ch| !ch.is_alphanumeric()))
        });
        if reference {
            ns.retain(|n| n.mark);
        }
        if let Some((start, _)) = masked
            .char_indices()
            .find(|(_, ch)| ch.is_numeric() && !ch.is_ascii_digit())
        {
            for n in &mut ns {
                n.value = None;
            }
            if ns.is_empty() && !reference {
                let end = masked[start..]
                    .char_indices()
                    .find(|(_, ch)| !ch.is_numeric() && !matches!(ch, '.' | ','))
                    .map_or(masked.len(), |(i, _)| start + i);
                let before = masked[..start].trim_end();
                let after = masked[end..].trim_start();
                let mark = before.ends_with("rp")
                    || before.ends_with("rp.")
                    || before.ends_with("idr")
                    || first_word(after) == "rupiah";
                let direct = first_word(after);
                let count_word = PACK.contains(&direct) || item_word(direct, &item);
                let amount = mark
                    || (!count_word
                        && (has(&masked, PACK)
                            || has(
                                &masked,
                                &["price", "harga", "delivery", "shipping", "ongkir"],
                            )));
                ns.push(Num {
                    start,
                    end,
                    value: None,
                    amount,
                    count: !amount,
                    firm: true,
                    mark,
                    marked: mark,
                });
            }
        }
        let amounts: Vec<_> = ns.iter().filter(|n| n.amount).collect();
        if has(&s, FOREIGN)
            || words(&s).iter().any(|word| {
                FOREIGN.iter().any(|code| {
                    word.strip_prefix(code)
                        .is_some_and(|rest| rest.starts_with(|ch: char| ch.is_ascii_digit()))
                })
            })
            || s.contains(['$', '€', '£', '¥', '₹'])
        {
            if !amounts.is_empty() {
                amount_places.push(c.place());
            }
            foreign.push(c.place());
            continue;
        }
        let delivery = has(&s, DELIVERY);
        let allow_validity = terms::is_validity_clause(&s);
        if let Some(day) = today
            && let Some(kind) = terms::check_validity(&s, &clause_dates, day)
        {
            add_open(&mut open, kind, side, vec![c.place()]);
        }
        if !delivery && terms::is_minimum_order(&s) {
            add_open(&mut open, OpenKind::MinimumOrder, side, vec![c.place()]);
            continue;
        }
        if !delivery && terms::is_other_term(&s) {
            let lead = if ["include", "includes", "including", "termasuk"].contains(&first_word(&s))
            {
                words_before_include(&quote.text[..c.start], &item)
            } else {
                Vec::new()
            };
            let negative = has(&s, NEGATORS) || lead.iter().any(|w| NEGATORS.contains(&w.as_str()));
            if !amounts.is_empty() {
                amount_places.push(c.place());
                add_open(&mut open, OpenKind::OtherAmount, side, vec![c.place()]);
            } else if !terms::is_tax_included(&s, negative) {
                add_open(&mut open, OpenKind::OtherTerm, side, vec![c.place()]);
            }
            continue;
        }
        if !amounts.is_empty() {
            amount_places.push(c.place());
        }
        let pack = has(&s, PACK);
        let condition = has(
            &whole_line,
            &[
                "if",
                "jika",
                "kalau",
                "within",
                "area",
                "only",
                "hanya",
                "khusus",
                "above",
                "over",
                "di atas",
                "up to",
                "or more",
                "atau lebih",
                "minimum",
                "minimal",
                "min",
                "moq",
                "orders of",
                "pembelian",
            ],
        );
        if delivery {
            delivery_mentions.push(c.place());
            let free = has(
                &s,
                &[
                    "free",
                    "gratis",
                    "bebas",
                    "included",
                    "include",
                    "includes",
                    "including",
                    "termasuk",
                ],
            );
            let lead = if ["include", "includes", "including", "termasuk"].contains(&first_word(&s))
            {
                words_before_include(&quote.text[..c.start], &item)
            } else {
                Vec::new()
            };
            let negative = has(&s, NEGATORS) || lead.iter().any(|w| NEGATORS.contains(&w.as_str()));
            let unknown_lead = lead.iter().any(|w| !KNOWN.contains(&w.as_str()));
            let extra = words(&s).iter().any(|w| {
                ![
                    "free",
                    "gratis",
                    "bebas",
                    "included",
                    "include",
                    "includes",
                    "including",
                    "termasuk",
                    "delivery",
                    "shipping",
                    "ongkir",
                    "ongkos",
                    "kirim",
                    "biaya",
                    "pengiriman",
                    "a",
                    "all",
                    "charge",
                    "charges",
                    "each",
                    "every",
                    "harga",
                    "in",
                    "is",
                    "of",
                    "on",
                    "order",
                    "orders",
                    "our",
                    "per",
                    "pesanan",
                    "price",
                    "prices",
                    "semua",
                    "setiap",
                    "sudah",
                    "the",
                ]
                .contains(w)
            });
            // A basis such as "per pack" may stand after a comma or in brackets.
            let bad_basis = bad_delivery_basis(&masked)
                || cs.iter().any(|other| {
                    let text = other.text.to_ascii_lowercase();
                    other.line == c.line
                        && !text.contains(|ch: char| ch.is_numeric())
                        && !has(&text, DELIVERY)
                        && bad_delivery_basis(&text)
                });
            if let Some(range) = free_phrase(&s).filter(|_| {
                !negative
                    && ns.is_empty()
                    && !extra
                    && !unknown_lead
                    && !condition
                    && !bad_basis
                    && detached.is_empty()
            }) {
                fact(&mut facts, FactKind::Delivery, 0, c, range);
            } else if free && !negative || !amounts.is_empty() {
                if !free
                    && amounts.len() == 1
                    && ns.len() == 1
                    && amounts[0].firm
                    && !condition
                    && !bad_basis
                    && words(&masked).iter().all(|w| {
                        KNOWN.contains(w)
                            || number_word(w)
                            || (allow_validity && terms::is_validity_word(w))
                    })
                    && amounts[0].value.is_some_and(|v| v == 0 || v >= 1000)
                {
                    let n = amounts[0];
                    fact(
                        &mut facts,
                        FactKind::Delivery,
                        n.value.unwrap_or(0),
                        c,
                        n.start..n.end,
                    );
                } else {
                    unclear_delivery.push(c.place());
                    if free {
                        unclear_delivery.extend(detached.clone());
                    }
                }
            }
            continue;
        }
        if !amounts.is_empty() {
            let n = amounts[0];
            let unit = has(
                &s,
                &[
                    "box", "boxes", "kotak", "bag", "bags", "kantong", "cup", "cups", "botol",
                    "bottle", "each", "satuan",
                ],
            );
            let tokens = words(&s);
            let mut pack_basis = false;
            let mut unit_basis = false;
            // "per box" is a container, not one item, when the person asked for cups.
            let mut container = false;
            for pair in tokens.windows(2) {
                if ["per", "tiap", "setiap", "each"].contains(&pair[0]) {
                    pack_basis |= PACK.contains(&pair[1]);
                    unit_basis |= item_matches(pair[1], &item);
                    container |= item_word(pair[1], &item) && !item_matches(pair[1], &item);
                }
            }
            for part in masked.split('/').skip(1) {
                let word = first_word(part);
                pack_basis |= PACK.contains(&word);
                unit_basis |= item_matches(word, &item);
                container |= item_word(word, &item) && !item_matches(word, &item);
            }
            let bare_each = tokens.contains(&"each") && !pack_basis && !unit_basis;
            let basis = match (pack_basis, unit_basis) {
                _ if container => None,
                // "for Rp60,000 each" prices a pack; any other bare "each" has two readings.
                _ if bare_each => (pack && tokens.contains(&"for")).then_some(FactKind::PackPrice),
                (true, false) => Some(FactKind::PackPrice),
                (false, true) => Some(FactKind::UnitPrice),
                (true, true) => None,
                (false, false) if pack => Some(FactKind::PackPrice),
                (false, false) if item_in(&s, &item) || tokens.contains(&"satuan") => {
                    Some(FactKind::UnitPrice)
                }
                _ => None,
            };
            let multiple_packs = ns
                .iter()
                .any(|n| PACK.contains(&first_word(&masked[n.end..])) && n.value != Some(1));
            let range = ns.windows(2).any(|pair| {
                if !masked[pair[0].end..pair[1].start]
                    .trim()
                    .ends_with(['-', '–'])
                {
                    return false;
                }
                if pair[0].marked == pair[1].marked {
                    return true;
                }
                let other = if pair[0].marked { &pair[1] } else { &pair[0] };
                let direct = first_word(&masked[other.end..]);
                !(other.count && (PACK.contains(&direct) || item_word(direct, &item)))
            });
            // A unit price next to a quantity other than one may be the price of that quantity.
            let several_units = basis == Some(FactKind::UnitPrice)
                && (ns.iter().any(|n| n.count && n.value != Some(1)) || has(&s, GROUPS));
            if has(&s, &["handling"]) {
                add_open(&mut open, OpenKind::OtherAmount, side, vec![c.place()]);
            } else if amounts.len() == 1
                && n.firm
                && !condition
                && !range
                && !multiple_packs
                && !several_units
                && basis.is_some()
                && priced_line_understood(&masked, &item, allow_validity)
                && n.value.is_some_and(|v| {
                    v >= if basis == Some(FactKind::PackPrice) {
                        1000
                    } else {
                        100
                    }
                })
            {
                fact(
                    &mut facts,
                    basis.unwrap_or(FactKind::PackPrice),
                    n.value.unwrap_or(0),
                    c,
                    n.start..n.end,
                );
            } else if pack
                || unit
                || has(
                    &s,
                    &[
                        "price", "prices", "harga", "biaya", "fee", "charge", "cost", "costs",
                    ],
                )
            {
                add_open(&mut open, OpenKind::PriceUnclear, side, vec![c.place()]);
            } else {
                add_open(&mut open, OpenKind::OtherAmount, side, vec![c.place()]);
            }
        }
        // "a carton of 10 packs": which pack the price buys is a question.
        let nested = ns.iter().any(|n| {
            let counted = first_word(&masked[n.end..]);
            PACK.contains(&counted)
                && n.value != Some(1)
                && words(&masked).iter().any(|w| {
                    PACK.contains(w) && w.trim_end_matches('s') != counted.trim_end_matches('s')
                })
        });
        if nested {
            add_open(&mut open, OpenKind::PackSizeUnclear, side, vec![c.place()]);
        }
        if pack
            || has(
                &s,
                &[
                    "isi", "berisi", "contain", "contains", "hold", "holds", "contents",
                ],
            )
        {
            let counts: Vec<_> = ns
                .iter()
                .filter(|n| n.count && !PACK.contains(&first_word(&masked[n.end..])))
                .collect();
            if counts.len() == 1 && counts[0].firm && counts[0].value.is_some_and(|v| v > 0) {
                let n = counts[0];
                fact(
                    &mut facts,
                    FactKind::PackSize,
                    n.value.unwrap_or(0),
                    c,
                    n.start..n.end,
                );
                let rest = &masked[n.end..];
                let end = rest
                    .char_indices()
                    .find(|(_, ch)| ch.is_ascii_digit() || matches!(ch, '/' | '=' | '|'))
                    .map_or(rest.len(), |(i, _)| i);
                let rest = &rest[..end];
                let end = rest
                    .match_indices("per")
                    .find(|(i, _)| {
                        (*i == 0
                            || !rest[..*i]
                                .chars()
                                .next_back()
                                .is_some_and(char::is_alphanumeric))
                            && rest[*i + 3..]
                                .chars()
                                .next()
                                .is_none_or(|ch| !ch.is_alphanumeric())
                    })
                    .map_or(rest.len(), |(i, _)| i);
                let rest = &rest[..end];
                if !item_in(rest, &item) {
                    // "each box holds 6 cupcakes": the requested item is the container.
                    let holds_other = !first_word(rest).is_empty() && item_in(&s[..n.start], &item);
                    if holds_other
                        || ITEMS
                            .iter()
                            .take(6)
                            .any(|g| has(rest, g) && !g.contains(&item.as_str()))
                    {
                        add_open(&mut open, OpenKind::DifferentItem, side, vec![c.place()]);
                    } else if !item_in(&quote.text.to_lowercase(), &item) {
                        add_open(&mut open, OpenKind::ItemUnclear, side, vec![c.place()]);
                    }
                }
            } else if !counts.is_empty() {
                add_open(&mut open, OpenKind::PackSizeUnclear, side, vec![c.place()]);
            }
        }
    }
    facts.sort_by_key(|f| f.range.start);
    let values = |kind| facts.iter().filter(|f| f.kind == kind).collect::<Vec<_>>();
    if !foreign.is_empty() || !currency {
        let kind = if foreign.is_empty() {
            OpenKind::CurrencyMissing
        } else {
            OpenKind::OtherCurrency
        };
        let places = if kind == OpenKind::CurrencyMissing {
            amount_places
        } else {
            foreign
        };
        facts.retain(|f| !places.contains(&f.place));
        return Offer {
            source: quote.source.clone(),
            facts,
            pack_size: None,
            pack_price: None,
            delivery: None,
            open: vec![OpenFact {
                kind,
                side: Some(side),
                places,
            }],
        };
    }
    let sizes = values(FactKind::PackSize);
    let packs = values(FactKind::PackPrice);
    let units = values(FactKind::UnitPrice);
    let deliveries = values(FactKind::Delivery);
    let distinct = |v: &[&SourceFact]| {
        v.iter()
            .any(|f| v.first().is_some_and(|first| f.value != first.value))
    };
    let places = |v: &[&SourceFact]| v.iter().map(|f| f.place.clone()).collect::<Vec<_>>();
    if distinct(&sizes) {
        add_open(
            &mut open,
            OpenKind::ConflictingPackSize,
            side,
            places(&sizes),
        );
    }
    let size = if distinct(&sizes)
        || open.iter().any(|o| {
            matches!(
                o.kind,
                OpenKind::PackSizeUnclear | OpenKind::DifferentItem | OpenKind::ItemUnclear
            )
        }) {
        None
    } else {
        sizes.first().map(|f| f.value)
    };
    if sizes.is_empty() && !open.iter().any(|o| o.kind == OpenKind::PackSizeUnclear) {
        add_open(&mut open, OpenKind::PackSizeMissing, side, places(&units));
    }
    let overflow = units
        .first()
        .zip(size)
        .is_some_and(|(u, s)| u.value.checked_mul(s).is_none());
    if overflow {
        add_open(&mut open, OpenKind::PriceUnclear, side, places(&units));
    }
    let conflict = distinct(&packs)
        || distinct(&units)
        || packs
            .first()
            .zip(units.first())
            .zip(size)
            .is_some_and(|((p, u), s)| {
                u.value.checked_mul(s).is_some_and(|value| value != p.value)
            });
    if conflict {
        let mut p = places(&packs);
        p.extend(places(&units));
        p.sort_by_key(|p| p.line);
        p.dedup();
        add_open(&mut open, OpenKind::ConflictingPrice, side, p);
    }
    if packs.is_empty()
        && units.is_empty()
        && !open.iter().any(|o| o.kind == OpenKind::PriceUnclear)
    {
        add_open(&mut open, OpenKind::PackPriceMissing, side, vec![]);
    }
    let price = if conflict || open.iter().any(|o| o.kind == OpenKind::PriceUnclear) {
        None
    } else {
        packs.first().map(|f| f.value).or_else(|| {
            units
                .first()
                .zip(size)
                .and_then(|(u, s)| u.value.checked_mul(s))
        })
    }
    .map(Rupiah);
    let delivery = if !unclear_delivery.is_empty() {
        unclear_delivery.extend(places(&deliveries));
        add_open(&mut open, OpenKind::DeliveryUnknown, side, unclear_delivery);
        None
    } else if distinct(&deliveries) {
        add_open(
            &mut open,
            OpenKind::ConflictingDelivery,
            side,
            places(&deliveries),
        );
        None
    } else if let Some(d) = deliveries.first() {
        Some(Rupiah(d.value))
    } else {
        add_open(
            &mut open,
            OpenKind::DeliveryUnknown,
            side,
            delivery_mentions,
        );
        None
    };
    for gap in &mut open {
        gap.places.sort_by_key(|place| {
            cs.iter()
                .position(|c| c.place() == *place)
                .unwrap_or(usize::MAX)
        });
        gap.places.dedup();
    }
    open.sort_by_key(|o| o.kind);
    Offer {
        source: quote.source.clone(),
        facts,
        pack_size: size,
        pack_price: price,
        delivery,
        open,
    }
}

const FORBIDDEN_NEED: &[&str] = &[
    "no more than",
    "at most",
    "max",
    "maximum",
    "maksimal",
    "paling banyak",
    "up to",
    "less than",
    "kurang dari",
    "under",
    "more than",
    "lebih dari",
    "about",
    "around",
    "sekitar",
    "kira-kira",
];

pub fn read_need(request: &str) -> Result<Need, OpenFact> {
    let dates = terms::find_dates(request);
    let cs = clauses(request, &dates);
    let mut all = Vec::new();
    let mut candidates = Vec::new();
    for clause in &cs {
        let lower = clause.text.to_ascii_lowercase();
        let clause_dates: Vec<&terms::DateSpan> = dates
            .iter()
            .filter(|d| {
                d.range.start >= clause.start && d.range.end <= clause.start + clause.text.len()
            })
            .collect();
        let masked = mask_dates(&lower, clause.start, &clause_dates);
        for n in numbers(&masked, "") {
            let after = &clause.text[n.end..];
            let next = words(after);
            let item = next.iter().take(3).find(|w| {
                let lower = w.to_lowercase();
                ITEMS.iter().any(|g| g.contains(&lower.as_str()))
            });
            if !n.mark
                && let Some(matched) = item
            {
                candidates.push((clause.clone(), n.clone(), (*matched).to_string()));
            }
            all.push((
                clause.clone(),
                n,
                next.first().copied().unwrap_or("").to_string(),
            ));
        }
    }
    if candidates.is_empty() && all.len() == 1 && !all[0].1.mark {
        candidates.push(all.remove(0));
    }
    let mut places: Vec<Place> = Vec::new();
    for (c, _, _) in &candidates {
        let place = c.place();
        if !places.contains(&place) {
            places.push(place);
        }
    }
    let unclear = OpenFact {
        kind: OpenKind::QuantityUnclear,
        side: None,
        places,
    };
    if candidates.len() != 1 {
        return Err(unclear);
    }
    let (clause, n, item) = &candidates[0];
    let lower = clause.text.to_lowercase();
    let Some(quantity) = n.value.filter(|&v| v >= 1) else {
        return Err(unclear);
    };
    if n.marked || item.is_empty() || has(&lower, FORBIDDEN_NEED) {
        return Err(unclear);
    }
    Ok(Need {
        quantity,
        item: item.clone(),
        place: clause.place(),
        range: clause.start + n.start..clause.start + n.end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_need_handles_bounds_multipliers_and_fallback() {
        let ok = read_need("We need at least 110 boxes.").unwrap();
        assert_eq!(ok.quantity, 110);
        assert_eq!(ok.item, "boxes");

        let min_id = read_need("Kami butuh minimal 95 kotak.").unwrap();
        assert_eq!(min_id.quantity, 95);
        assert_eq!(min_id.item, "kotak");

        let fallback = read_need("We need 50 peaches.").unwrap();
        assert_eq!(fallback.quantity, 50);
        assert_eq!(fallback.item, "peaches");

        for unclear in [
            "We need kira-kira 110 boxes.",
            "We need around 110 boxes.",
            "We need 110k boxes.",
            "We need 0 boxes.",
            "We need boxes.",
        ] {
            assert_eq!(
                read_need(unclear).unwrap_err().kind,
                OpenKind::QuantityUnclear,
                "{unclear}"
            );
        }
    }
}
