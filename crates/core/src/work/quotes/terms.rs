use super::OpenKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl Day {
    pub(crate) fn valid(year: u16, month: u8, day: u8) -> Option<Self> {
        if year == 0 || !(1..=12).contains(&month) || day == 0 {
            return None;
        }
        let max_day = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => {
                let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100))
                    || year.is_multiple_of(400);
                if leap { 29 } else { 28 }
            }
            _ => return None,
        };
        (day <= max_day).then_some(Self { year, month, day })
    }
}

pub(crate) struct DateSpan {
    pub range: std::ops::Range<usize>,
    pub readings: Vec<Day>,
}

const VALIDITY: &[&str] = &[
    "valid", "validity", "expires", "expiry", "expired", "berlaku",
];
const VALIDITY_START: &[&str] = &["mulai", "from", "sejak"];
const VALIDITY_WORDS: &[&str] = &[
    "valid", "validity", "expires", "expiry", "expired", "berlaku", "mulai", "from", "sejak",
    "until", "till", "thru", "through", "sampai", "hingga", "s", "d", "sd", "on", "by", "before",
    "sebelum", "date", "tanggal", "tgl",
];
const MINIMUM: &[&str] = &["minimum", "minimal", "min", "moq"];
const TAX_WORDS: &[&str] = &["tax", "vat", "ppn", "pajak"];
const NON_TAX_TERMS: &[&str] = &[
    "discount",
    "diskon",
    "potongan",
    "promo",
    "deposit",
    "surcharge",
    "insurance",
    "asuransi",
];
const INCLUDE_WORDS: &[&str] = &["include", "includes", "included", "including", "termasuk"];

fn month_number(word: &str) -> Option<u8> {
    match word {
        "january" | "januari" | "jan" => Some(1),
        "february" | "februari" | "feb" => Some(2),
        "march" | "maret" | "mar" => Some(3),
        "april" | "apr" => Some(4),
        "may" | "mei" => Some(5),
        "june" | "juni" | "jun" => Some(6),
        "july" | "juli" | "jul" => Some(7),
        "august" | "agustus" | "aug" | "agu" | "agt" => Some(8),
        "september" | "sep" => Some(9),
        "october" | "oktober" | "oct" | "okt" => Some(10),
        "november" | "nov" => Some(11),
        "december" | "desember" | "dec" | "des" => Some(12),
        _ => None,
    }
}

fn parse_month(s: &str) -> Option<(u8, usize)> {
    let word_len = s.bytes().take_while(u8::is_ascii_alphabetic).count();
    let month = month_number(&s[..word_len])?;
    let dot = usize::from(s.as_bytes().get(word_len) == Some(&b'.'));
    Some((month, word_len + dot))
}

fn parse_digits(s: &str, min: usize, max: usize) -> Option<(u16, usize)> {
    let len = s.bytes().take_while(u8::is_ascii_digit).count();
    if !(min..=max).contains(&len) {
        return None;
    }
    Some((s[..len].parse().ok()?, len))
}

fn skip_hws(s: &str, min: usize) -> Option<usize> {
    let len = s
        .char_indices()
        .take_while(|(_, c)| c.is_whitespace() && !matches!(c, '\n' | '\r'))
        .last()
        .map_or(0, |(i, c)| i + c.len_utf8());
    (s[..len].chars().count() >= min).then_some(len)
}

fn numeric_tail_ok(after: &str, sep: char) -> bool {
    if after.chars().next().is_some_and(char::is_alphanumeric) {
        return false;
    }
    !after
        .strip_prefix(sep)
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

fn parse_iso_date(s: &str) -> Option<(usize, Vec<Day>)> {
    let (year, n1) = parse_digits(s, 4, 4)?;
    let rest = s[n1..].strip_prefix('-')?;
    let (month, n2) = parse_digits(rest, 2, 2)?;
    let rest = rest[n2..].strip_prefix('-')?;
    let (day, n3) = parse_digits(rest, 2, 2)?;
    let end = n1 + 1 + n2 + 1 + n3;
    if !numeric_tail_ok(&s[end..], '-') {
        return None;
    }
    Some((
        end,
        Day::valid(year, month as u8, day as u8)
            .into_iter()
            .collect(),
    ))
}

fn parse_numeric_date(s: &str) -> Option<(usize, Vec<Day>)> {
    let (a, n1) = parse_digits(s, 1, 2)?;
    let sep = s[n1..]
        .chars()
        .next()
        .filter(|c| matches!(c, '/' | '-' | '.'))?;
    let rest = &s[n1 + sep.len_utf8()..];
    let (b, n2) = parse_digits(rest, 1, 2)?;
    let rest = rest[n2..].strip_prefix(sep)?;
    let (year, n3) = parse_digits(rest, 4, 4)?;
    let end = n1 + sep.len_utf8() + n2 + sep.len_utf8() + n3;
    if !numeric_tail_ok(&s[end..], sep) {
        return None;
    }
    let mut readings = Vec::new();
    if let Some(d) = Day::valid(year, b as u8, a as u8) {
        readings.push(d);
    }
    if let Some(d) = Day::valid(year, a as u8, b as u8)
        && !readings.contains(&d)
    {
        readings.push(d);
    }
    Some((end, readings))
}

fn parse_dmy_date(s: &str) -> Option<(usize, Vec<Day>)> {
    let (day, n1) = parse_digits(s, 1, 2)?;
    let ws1 = skip_hws(&s[n1..], 1)?;
    let (month, n2) = parse_month(&s[n1 + ws1..])?;
    let ws2 = skip_hws(&s[n1 + ws1 + n2..], 1)?;
    let (year, n3) = parse_digits(&s[n1 + ws1 + n2 + ws2..], 4, 4)?;
    let end = n1 + ws1 + n2 + ws2 + n3;
    if s[end..].chars().next().is_some_and(char::is_alphanumeric) {
        return None;
    }
    Some((
        end,
        Day::valid(year, month, day as u8).into_iter().collect(),
    ))
}

fn parse_mdy_date(s: &str) -> Option<(usize, Vec<Day>)> {
    let (month, n1) = parse_month(s)?;
    let ws1 = skip_hws(&s[n1..], 1)?;
    let (day, n2) = parse_digits(&s[n1 + ws1..], 1, 2)?;
    let after_day = &s[n1 + ws1 + n2..];
    let (comma, after_comma) = match after_day.strip_prefix(',') {
        Some(rest) => (1, rest),
        None => (0, after_day),
    };
    let ws2 = skip_hws(after_comma, usize::from(comma == 0))?;
    let (year, n3) = parse_digits(&after_comma[ws2..], 4, 4)?;
    let end = n1 + ws1 + n2 + comma + ws2 + n3;
    if s[end..].chars().next().is_some_and(char::is_alphanumeric) {
        return None;
    }
    Some((
        end,
        Day::valid(year, month, day as u8).into_iter().collect(),
    ))
}

pub(crate) fn find_dates(text: &str) -> Vec<DateSpan> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lower.len() {
        let Some(ch) = lower[i..].chars().next() else {
            break;
        };
        let prev = lower[..i].chars().next_back();
        if prev.is_some_and(char::is_alphanumeric) {
            i += ch.len_utf8();
            continue;
        }
        let numeric_prev_ok = !prev.is_some_and(|c| matches!(c, '-' | '/' | '.'));
        let tail = &lower[i..];
        let matched = (numeric_prev_ok.then(|| parse_iso_date(tail)).flatten())
            .or_else(|| numeric_prev_ok.then(|| parse_numeric_date(tail)).flatten())
            .or_else(|| parse_dmy_date(tail))
            .or_else(|| parse_mdy_date(tail));
        if let Some((len, readings)) = matched {
            out.push(DateSpan {
                range: i..i + len,
                readings,
            });
            i += len;
        } else {
            i += ch.len_utf8();
        }
    }
    out
}

fn has_word(s: &str, terms: &[&str]) -> bool {
    s.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|w| terms.contains(&w))
}

pub(crate) fn is_validity_clause(s: &str) -> bool {
    has_word(s, VALIDITY)
}

pub(crate) fn is_validity_word(word: &str) -> bool {
    VALIDITY_WORDS.contains(&word)
}

pub(crate) fn check_validity(s: &str, clause_dates: &[&DateSpan], today: Day) -> Option<OpenKind> {
    if !is_validity_clause(s) {
        return None;
    }
    if clause_dates.len() != 1 || clause_dates[0].readings.is_empty() || has_word(s, VALIDITY_START)
    {
        return Some(OpenKind::ValidityUnclear);
    }
    let readings = &clause_dates[0].readings;
    if readings.iter().all(|&d| d < today) {
        Some(OpenKind::PriceExpired)
    } else if readings.iter().any(|&d| d < today) {
        Some(OpenKind::ValidityUnclear)
    } else {
        None
    }
}

pub(crate) fn is_minimum_order(s: &str) -> bool {
    has_word(s, MINIMUM)
}

fn has_percent(s: &str) -> bool {
    s.match_indices('%').any(|(i, _)| {
        s[..i]
            .trim_end()
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_digit())
    })
}

pub(crate) fn is_other_term(s: &str) -> bool {
    has_word(s, TAX_WORDS) || has_word(s, NON_TAX_TERMS) || has_percent(s)
}

pub(crate) fn is_tax_included(s: &str, negative: bool) -> bool {
    has_word(s, TAX_WORDS) && !has_word(s, NON_TAX_TERMS) && has_word(s, INCLUDE_WORDS) && !negative
}
