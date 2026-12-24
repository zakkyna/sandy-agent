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
fn has(s: &str, terms: &[&str]) -> bool {
    let w = words(s);
    terms.iter().any(|t| {
        if t.contains(' ') {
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
fn clauses(text: &str) -> Vec<Clause> {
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
            || words(after).first() == Some(&"rupiah");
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
            if lower[end..].starts_with('k') {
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
        let direct = words(after).first().copied().unwrap_or("");
        let measure = [
            "x", "cm", "mm", "m", "gsm", "g", "gr", "kg", "ml", "l", "oz", "inch", "km", "hari",
            "day", "days", "week", "weeks", "minggu", "hour", "hours", "jam",
        ]
        .contains(&direct)
            || after.starts_with(['%', '×'])
            || before.ends_with('×')
            || before.ends_with('x');
        let count_word = PACK.contains(&direct)
            || ITEMS.iter().any(|g| g.contains(&direct))
            || item_matches(direct, item);
        let value = parse();
        let year = value.is_some_and(|v| (1900..=2099).contains(&v))
            && !count_word
            && !number.contains(['.', ','])
            && !has(&lower, PACK)
            && !has(
                &lower,
                &[
                    "delivery",
                    "shipping",
                    "ongkir",
                    "ongkos kirim",
                    "biaya kirim",
                    "pengiriman",
                    "price",
                    "prices",
                    "harga",
                    "biaya",
                    "fee",
                    "charge",
                    "cost",
                    "costs",
                    "handling",
                ],
            );
        let amount = mark
            || multiplier.is_some()
            || (!count_word
                && !measure
                && !year
                && (value.is_some_and(|v| number.contains(['.', ',']) || v >= 1000)
                    || (number.contains(['.', ','])
                        && (has(&lower, PACK)
                            || has(
                                &lower,
                                &[
                                    "delivery",
                                    "shipping",
                                    "ongkir",
                                    "ongkos kirim",
                                    "biaya kirim",
                                    "pengiriman",
                                    "price",
                                    "prices",
                                    "harga",
                                    "biaya",
                                    "fee",
                                    "charge",
                                    "cost",
                                    "costs",
                                    "handling",
                                ],
                            )))));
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
    let cs = clauses(&quote.text);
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
    for c in &cs {
        let s = c.text.to_ascii_lowercase();
        let mut ns = numbers(&s, &item);
        let line = quote
            .text
            .lines()
            .nth(c.line as usize - 1)
            .unwrap_or("")
            .trim_start()
            .trim_start_matches(['-', '*', '•'])
            .trim_start()
            .to_ascii_lowercase();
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
        if let Some((start, _)) = s
            .char_indices()
            .find(|(_, ch)| ch.is_numeric() && !ch.is_ascii_digit())
        {
            for n in &mut ns {
                n.value = None;
            }
            if ns.is_empty() && !reference {
                let end = s[start..]
                    .char_indices()
                    .find(|(_, ch)| !ch.is_numeric() && !matches!(ch, '.' | ','))
                    .map_or(s.len(), |(i, _)| start + i);
                let before = s[..start].trim_end();
                let after = s[end..].trim_start();
                let mark = before.ends_with("rp")
                    || before.ends_with("rp.")
                    || before.ends_with("idr")
                    || words(after).first() == Some(&"rupiah");
                let direct = words(after).first().copied().unwrap_or("");
                let count_word = PACK.contains(&direct)
                    || ITEMS.iter().any(|group| group.contains(&direct))
                    || item_matches(direct, &item);
                let amount = mark
                    || (!count_word
                        && (has(&s, PACK)
                            || has(&s, &["price", "harga", "delivery", "shipping", "ongkir"])));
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
        if !amounts.is_empty() {
            amount_places.push(c.place());
        }
        if has(
            &s,
            &[
                "usd", "eur", "gbp", "jpy", "sgd", "myr", "aud", "cny", "dollar", "dollars",
                "dolar",
            ],
        ) || words(&s).iter().any(|word| {
            ["usd", "eur", "gbp", "jpy", "sgd", "myr", "aud", "cny"]
                .iter()
                .any(|code| {
                    word.strip_prefix(code)
                        .is_some_and(|rest| rest.starts_with(|ch: char| ch.is_ascii_digit()))
                })
        }) || s.contains(['$', '€', '£', '¥', '₹'])
        {
            foreign.push(c.place());
            continue;
        }
        let delivery = has(
            &s,
            &[
                "delivery",
                "shipping",
                "ongkir",
                "ongkos kirim",
                "biaya kirim",
                "pengiriman",
            ],
        );
        let pack = has(&s, PACK);
        let condition = has(
            &s,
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
            let negative = has(
                &s,
                &[
                    "not",
                    "no",
                    "belum",
                    "tidak",
                    "excluding",
                    "excludes",
                    "excluded",
                    "excl",
                ],
            );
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
            let tokens = words(&s);
            let bad_basis = tokens.windows(2).any(|w| {
                ["per", "tiap", "setiap"].contains(&w[0])
                    && ![
                        "order",
                        "delivery",
                        "shipment",
                        "pesanan",
                        "pengiriman",
                        "kirim",
                    ]
                    .contains(&w[1])
            }) || s.split_once('/').is_some_and(|(_, tail)| {
                words(tail).first().is_none_or(|w| {
                    ![
                        "order",
                        "delivery",
                        "shipment",
                        "pesanan",
                        "pengiriman",
                        "kirim",
                    ]
                    .contains(w)
                })
            });
            if let Some(range) = free_phrase(&s).filter(|_| !negative && ns.is_empty() && !extra) {
                fact(&mut facts, FactKind::Delivery, 0, c, range);
            } else if free && !negative || !amounts.is_empty() {
                if !free
                    && amounts.len() == 1
                    && ns.len() == 1
                    && amounts[0].firm
                    && !condition
                    && !bad_basis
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
            for pair in tokens.windows(2) {
                if ["per", "tiap", "setiap", "each"].contains(&pair[0]) {
                    pack_basis |= PACK.contains(&pair[1]);
                    unit_basis |= ITEMS.iter().any(|group| group.contains(&pair[1]))
                        || item_matches(pair[1], &item);
                }
            }
            for part in s.split('/').skip(1) {
                if let Some(word) = words(part).first() {
                    pack_basis |= PACK.contains(word);
                    unit_basis |=
                        ITEMS.iter().any(|group| group.contains(word)) || item_matches(word, &item);
                }
            }
            let basis = match (pack_basis, unit_basis) {
                (true, false) => Some(FactKind::PackPrice),
                (false, true) => Some(FactKind::UnitPrice),
                (true, true) => None,
                (false, false) if pack => Some(FactKind::PackPrice),
                (false, false) if unit || item_in(&s, &item) => Some(FactKind::UnitPrice),
                _ => None,
            };
            let multiple_packs = ns.iter().any(|n| {
                words(&s[n.end..]).first().is_some_and(|w| PACK.contains(w)) && n.value != Some(1)
            });
            let range = ns.windows(2).any(|pair| {
                if !s[pair[0].end..pair[1].start].trim().ends_with(['-', '–']) {
                    return false;
                }
                if pair[0].marked == pair[1].marked {
                    return true;
                }
                let other = if pair[0].marked { &pair[1] } else { &pair[0] };
                let direct = words(&s[other.end..]).first().copied().unwrap_or("");
                !(other.count
                    && (PACK.contains(&direct)
                        || ITEMS.iter().any(|group| group.contains(&direct))
                        || item_matches(direct, &item)))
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
                .filter(|n| {
                    n.count && !words(&s[n.end..]).first().is_some_and(|w| PACK.contains(w))
                })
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
                let rest = &s[n.end..];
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
                    if ITEMS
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
