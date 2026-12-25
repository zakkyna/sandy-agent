use sandy_core::work::menu::{
    PriceList, PriceRow, Question, RowRef, Rupiah, SourceVersion, grouped_amount, in_units,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeclaredFormat {
    pub rupiah: bool,
    pub locale: Option<Locale>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    English,
    Indonesian,
}

fn csv_records(input: &str) -> Option<Vec<Vec<String>>> {
    // Excel separates with ';' where ',' is the decimal mark, as in Indonesia.
    let first = input.lines().next().unwrap_or_default();
    let separator = if first.contains(';') && !first.contains(',') {
        ';'
    } else {
        ','
    };
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut chars = input.chars().peekable();
    let mut quoted = false;
    let mut closed = false;
    while let Some(ch) = chars.next() {
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                    closed = true;
                }
            } else {
                cell.push(ch);
            }
        } else {
            match ch {
                '"' if cell.is_empty() && !closed => quoted = true,
                _ if ch == separator => {
                    row.push(std::mem::take(&mut cell));
                    closed = false;
                }
                '\n' => {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                    closed = false;
                }
                '\r' if chars.peek() == Some(&'\n') => {}
                _ if closed => return None,
                '"' => return None,
                _ => cell.push(ch),
            }
        }
    }
    if quoted {
        return None;
    }
    if !row.is_empty() || !cell.is_empty() || closed {
        row.push(cell);
        rows.push(row);
    }
    Some(rows)
}

fn header(s: &str, names: &[&str]) -> bool {
    names.contains(&s.trim().to_lowercase().as_str())
}

fn header_has(cell: &str, code: &str) -> bool {
    cell.to_lowercase().contains(code)
}

/// What follows "Rp", "Rp." or "IDR", when a lowercased cell starts with one.
fn after_currency(cell: &str) -> Option<&str> {
    ["rp.", "rp", "idr"]
        .iter()
        .find_map(|currency| cell.strip_prefix(currency))
}

fn line_amount(cell: &str) -> Option<Rupiah> {
    let lower = cell.trim().to_lowercase();
    let number = after_currency(&lower).unwrap_or(&lower);
    grouped_amount(number.trim()).map(|(amount, _)| Rupiah(amount))
}

/// How the names of months start, in English and Indonesian. Weekdays do not.
const MONTHS: [&str; 17] = [
    "jan", "feb", "mar", "apr", "may", "mei", "jun", "jul", "aug", "agu", "agt", "sep", "oct",
    "okt", "nov", "dec", "des",
];

/// Whether dates such as 2026-12-02, 02/12/2026 or 2 Dec 2026 fall in more
/// than one month: read day first, as they are written in Indonesia, unless one
/// of them can only be read month first, and then also in any way they can be.
fn several_months<'a>(dates: impl Iterator<Item = &'a str>) -> (bool, bool) {
    let dates: Vec<Vec<String>> = dates
        .map(|date| {
            date.split(|c: char| !c.is_alphanumeric())
                .filter(|part| !part.is_empty())
                .map(str::to_lowercase)
                .collect()
        })
        .collect();
    // Whether some date has a number past 12 where only a day can stand.
    let day_at = |at: usize| {
        dates.iter().any(|parts| {
            parts.first().is_some_and(|first| first.len() <= 2)
                && parts
                    .get(at)
                    .is_some_and(|p| p.parse::<u32>().is_ok_and(|day| day > 12))
        })
    };
    let month_first = day_at(1);
    let several = months(&dates, month_first).len() > 1;
    let either = !month_first && !day_at(0);
    (several, several || either && months(&dates, true).len() > 1)
}

fn months(dates: &[Vec<String>], month_first: bool) -> BTreeSet<(String, String)> {
    dates
        .iter()
        .filter_map(|parts| {
            let named = parts.iter().find_map(|part| {
                MONTHS
                    .iter()
                    .find(|month| part.starts_with(**month))
                    .map(|month| month.to_string())
            });
            let month = named.or_else(|| {
                let first = month_first && parts.first().is_some_and(|p| p.len() <= 2);
                let number = parts.get(usize::from(!first))?;
                Some(number.trim_start_matches('0').to_string())
            })?;
            let year = parts
                .iter()
                .find(|part| part.len() == 4 && part.parse::<u32>().is_ok());
            Some((
                month,
                year.or_else(|| parts.get(2)).cloned().unwrap_or_default(),
            ))
        })
        .collect()
}

/// Headings of a column that says how many. "jumlah (Rp)" is money.
const COUNTS: [&str; 16] = [
    "qty",
    "quantity",
    "count",
    "pcs",
    "pieces",
    "unit",
    "units",
    "kuantitas",
    "kuantiti",
    "banyak",
    "banyaknya",
    "jml",
    "porsi",
    "jumlah",
    "berat",
    "weight",
];
/// Headings of a column that never counts pieces, whatever it holds.
const NOT_COUNTS: [&str; 15] = [
    "ukuran", "size", "isi", "tahun", "year", "date", "tanggal", "tgl", "waktu", "nota", "invoice",
    "kode", "code", "catatan", "note",
];
/// All that the heading of a row number says. "# Items" says how many.
const ROW_NUMBER: [&str; 4] = ["no", "nomor", "#", "urut"];
/// Headings under which a cell is either how long, such as 3, or when, such as 1 Des.
const TIMES: [&str; 4] = ["hari", "day", "bulan", "month"];

/// Whether a column counts pieces. Its heading decides, and its cells only
/// under a heading that says neither. A dash or an empty cell says nothing.
fn counts<'a>(heading: &str, cells: impl Iterator<Item = &'a str>) -> bool {
    let heading = heading.to_lowercase();
    let words: Vec<&str> = heading
        .split(|c: char| !c.is_alphanumeric() && c != '#')
        .filter(|word| !word.is_empty())
        .collect();
    let any = |list: &[&str]| words.iter().any(|word| list.contains(word));
    if any(&["rp", "idr"]) {
        false
    } else if any(&COUNTS) {
        true
    } else if any(&NOT_COUNTS) || words.iter().all(|word| ROW_NUMBER.contains(word)) {
        false
    } else {
        let mut cells = cells
            .map(str::trim)
            .filter(|cell| !matches!(*cell, "" | "-"))
            .peekable();
        let timed = any(&TIMES);
        cells.peek().is_some()
            && cells
                .all(|cell| quantity(cell) && !(timed && (cell.contains('/') || names_month(cell))))
    }
}

fn names_month(cell: &str) -> bool {
    let cell = cell.to_lowercase();
    cell.split(|c: char| !c.is_alphabetic())
        .any(|word| MONTHS.iter().any(|month| word.starts_with(month)))
}

/// Whether a cell says how many, such as 3, 2,5, 1/2 or "3 pcs". A date does not.
fn quantity(cell: &str) -> bool {
    if cell.contains('/') {
        return pieces(cell).is_some();
    }
    let rest = cell.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ',');
    rest.len() < cell.len() && rest.chars().all(|c| c.is_alphabetic() || c == ' ')
}

/// How many a cell says, as a fraction: "3 kg" is 300 of 100 and "1/2 kg" is
/// 1 of 2. A line that says no count, such as a delivery fee, is one.
fn pieces(cell: &str) -> Option<(u64, u64)> {
    let cell = cell.trim();
    if matches!(cell, "" | "-") {
        return Some((1, 1));
    }
    let number = cell.trim_end_matches(|c: char| c.is_alphabetic() || c == ' ' || c == '.');
    match number.split_once('/') {
        Some((part, whole)) => Some((grouped_amount(part)?.0, grouped_amount(whole)?.0)),
        None => Some((in_units(number, 100)?, 100)),
    }
}

/// Headings of a column that says which one of a thing a row is.
const VARIANTS: [&str; 12] = [
    "menu", "layanan", "ukuran", "size", "varian", "variant", "rasa", "jenis", "tipe", "type",
    "kategori", "satuan",
];

/// Adds to rows with the same name what such a column says, where it differs.
fn tell_apart(entries: &mut [(String, String)], records: &[Vec<String>], product: usize) {
    let (first, rows) = (&records[0], &records[1..]);
    let names: Vec<String> = entries.iter().map(|e| e.0.trim().to_lowercase()).collect();
    for at in (0..first.len()).filter(|&at| at != product && header(&first[at], &VARIANTS)) {
        for (row, name) in names.iter().enumerate() {
            let differs = names
                .iter()
                .zip(rows)
                .any(|(other, cells)| other == name && cells[at].trim() != rows[row][at].trim());
            let cell = rows[row][at].trim();
            if differs && !cell.is_empty() {
                entries[row].0 = format!("{}, {cell}", entries[row].0);
            }
        }
    }
}

pub fn read_price_list(
    bytes: &[u8],
    source_id: &str,
    version: &str,
    declared: DeclaredFormat,
) -> Result<PriceList, Question> {
    let raw = std::str::from_utf8(bytes).map_err(|_| Question::UnsupportedFormat {
        text: String::new(),
    })?;
    let input = raw.trim_start_matches('\u{feff}');
    let bad = || Question::UnsupportedFormat { text: raw.into() };
    let mut records = csv_records(input).ok_or_else(bad)?;
    // A spreadsheet or a note often ends in rows with nothing in them.
    records.retain(|row| row.iter().any(|cell| !cell.trim().is_empty()));
    let first = records.first().ok_or_else(bad)?;
    let column = |names: &[&str]| first.iter().position(|h| header(h, names));
    let product = column(&[
        "product",
        "product name",
        "name",
        "item",
        "produk",
        "nama produk",
        "nama barang",
        "nama",
        "barang",
        "expense",
        "description",
        "pengeluaran",
        "keterangan",
    ])
    // Beside one of the above, these say the kind of thing, not which one.
    .or_else(|| column(&["menu", "layanan"]));
    let priced = column(&[
        "price",
        "price (rp)",
        "price (idr)",
        "harga",
        "harga (rp)",
        "harga (idr)",
        "harga satuan",
        "harga satuan (rp)",
        "harga satuan (idr)",
    ]);
    // "jumlah" and "amount" are money in one sheet and a count in another.
    let amounts = [
        "amount",
        "amount (rp)",
        "amount (idr)",
        "jumlah",
        "jumlah (rp)",
        "jumlah (idr)",
    ];
    let summed = column(&amounts[..]);
    let price = priced.or_else(|| {
        column(&["amount (rp)", "amount (idr)", "jumlah (rp)", "jumlah (idr)"]).or(summed)
    });
    let total = column(&[
        "total",
        "total (rp)",
        "total (idr)",
        "total harga",
        "total harga (rp)",
        "total harga (idr)",
        "jumlah harga",
        "jumlah harga (rp)",
        "jumlah harga (idr)",
    ]);
    let dated = column(&["date", "tanggal", "tgl"]);
    let plain = product.is_none() || price.is_none();
    let mut currency = declared.rupiah;
    let mut entries = Vec::new();
    if let (Some(p), Some(a)) = (product, price) {
        currency |= header_has(&first[a], "rp") || header_has(&first[a], "idr");
        for row in records.iter().skip(1) {
            if row.len() != first.len() {
                return Err(bad());
            }
            entries.push((row[p].to_string(), row[a].trim().to_string()));
        }
    } else {
        for line in input.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (name, amount) = line.rsplit_once(char::is_whitespace).ok_or_else(bad)?;
            let (name, amount) = if let Some(prefix) = [" Rp", " Rp.", " IDR"]
                .iter()
                .find_map(|currency| name.strip_suffix(currency))
            {
                (prefix, format!("Rp{amount}"))
            } else {
                (name, amount.to_string())
            };
            entries.push((name.trim().to_string(), amount));
        }
    }
    if let (Some(product), false) = (product, plain) {
        tell_apart(&mut entries, &records, product);
    }
    if entries.is_empty()
        || entries.len() > 500
        || entries
            .iter()
            .any(|(name, _)| name.trim().is_empty() || name.chars().count() > 200)
    {
        return Err(bad());
    }
    let mut separator = None;
    let mut amounts = Vec::new();
    for (_, original) in &entries {
        let lower = original.to_lowercase();
        let number = if let Some(n) = after_currency(&lower) {
            currency = true;
            n.trim()
        } else {
            lower.trim()
        };
        if ["usd", "eur", "gbp", "jpy", "sgd"]
            .iter()
            .any(|code| number.starts_with(code))
            || number
                .chars()
                .any(|c| matches!(c, '$' | '€' | '£' | '¥' | '₹'))
        {
            return Err(Question::UncertainCurrency { text: raw.into() });
        }
        if plain && !number.chars().any(|c| c.is_ascii_digit()) {
            return Err(bad());
        }
        let unclear = || Question::UnclearAmount { text: raw.into() };
        let (amount, sep) = grouped_amount(number).ok_or_else(unclear)?;
        if let Some(sep) = sep {
            if separator.is_some_and(|s| s != sep)
                || declared.locale.is_some_and(|locale| {
                    (locale == Locale::English && sep != ',')
                        || (locale == Locale::Indonesian && sep != '.')
                })
            {
                return Err(unclear());
            }
            separator = Some(sep);
        }
        amounts.push(amount);
    }
    if !currency {
        return Err(
            if separator.is_some() && entries.len() == 1 && declared.locale.is_none() {
                Question::UnclearAmount { text: raw.into() }
            } else {
                Question::UncertainCurrency { text: raw.into() }
            },
        );
    }
    let count = |at: usize| {
        counts(
            &first[at],
            records.iter().skip(1).map(|row| row[at].as_str()),
        )
    };
    // Beside the price of one, the other columns that count the pieces.
    let counting: Vec<usize> = (0..first.len())
        .filter(|&at| !plain && ![product, price, summed, total].contains(&Some(at)) && count(at))
        .collect();
    let counted = !counting.is_empty();
    // Whether one of them times the price gives the column on every line.
    let multiplies = |sum: usize| {
        counting.iter().any(|&at| {
            records.iter().skip(1).zip(&amounts).all(|(row, &price)| {
                pieces(&row[at])
                    .zip(line_amount(&row[sum]))
                    .is_some_and(|((count, of), line)| {
                        u128::from(count) * u128::from(price) == u128::from(line.0) * u128::from(of)
                    })
            })
        })
    };
    let line_totals = priced
        .filter(|_| !plain && (counted || summed.is_some() || total.is_some()))
        .and_then(|_| {
            // "jumlah" or "amount" that may be a count is what the lines come to
            // only when the arithmetic says so.
            let money = total.or_else(|| summed.filter(|&at| !count(at) || multiplies(at)));
            let pieces = counted || summed.is_some_and(|at| Some(at) != money);
            let Some(stated) = money.and_then(|at| {
                records
                    .iter()
                    .skip(1)
                    .map(|row| line_amount(&row[at]).map(|amount| amount.0))
                    .collect::<Option<Vec<_>>>()
            }) else {
                return Some(Vec::new());
            };
            // Without a count, a column that repeats the price or keeps a
            // running total leaves the prices to be added.
            let running = amounts.iter().scan(0u64, |sum, &amount| {
                *sum = sum.saturating_add(amount);
                Some(*sum)
            });
            if pieces {
                Some(stated.into_iter().map(Rupiah).collect())
            } else if stated == amounts || stated.iter().copied().eq(running) {
                None
            } else {
                Some(Vec::new())
            }
        });
    let source = SourceVersion {
        source_id: source_id.into(),
        version: version.into(),
        digest: Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    };
    let rows = entries
        .into_iter()
        .zip(amounts)
        .enumerate()
        .map(|(position, ((name, _), amount))| PriceRow {
            row: RowRef {
                source: source.clone(),
                position: position as u32,
            },
            name,
            amount: Rupiah(amount),
        })
        .collect();
    let (several_months, several_months_either_way) = dated.map_or((false, false), |at| {
        let dates = records.iter().skip(1).filter_map(|row| row.get(at));
        several_months(dates.map(String::as_str))
    });
    Ok(PriceList {
        source,
        name: String::new(),
        rows,
        line_totals,
        several_months,
        several_months_either_way,
    })
}
