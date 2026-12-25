use sandy_core::work::menu::{
    PriceList, PriceRow, Question, RowRef, Rupiah, SourceVersion, grouped_amount,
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
                ',' => {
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

fn line_amount(cell: &str) -> Option<Rupiah> {
    let lower = cell.trim().to_lowercase();
    let number = lower
        .strip_prefix("rp")
        .or_else(|| lower.strip_prefix("idr"))
        .unwrap_or(&lower);
    grouped_amount(number.trim()).map(|(amount, _)| Rupiah(amount))
}

/// The month and year of a date such as 2026-12-02, 02/12/2026 or 2 Dec 2026.
/// Numbers are read day first, as they are written in Indonesia.
fn month(date: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = date
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect();
    let month = parts
        .iter()
        .find(|part| part.chars().all(char::is_alphabetic))
        .or_else(|| parts.get(1))?;
    let year = parts.iter().find(|part| part.len() == 4);
    Some((
        month.trim_start_matches('0').to_lowercase(),
        year.or_else(|| parts.get(2))
            .map_or_else(String::new, |year| year.to_string()),
    ))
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
    let records = csv_records(input).ok_or_else(bad)?;
    let first = records.first().ok_or_else(bad)?;
    let column = |names: &[&str]| first.iter().position(|h| header(h, names));
    let product = column(&[
        "product",
        "product name",
        "name",
        "item",
        "produk",
        "nama produk",
        "nama",
        "barang",
        "expense",
        "description",
        "pengeluaran",
        "keterangan",
    ]);
    let priced = column(&[
        "price",
        "price (rp)",
        "price (idr)",
        "harga",
        "harga (rp)",
        "harga (idr)",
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
    let counted = column(&["qty", "quantity", "kuantitas", "banyak", "jml"]).is_some();
    let total = column(&["total", "total (rp)", "total (idr)", "total harga"]);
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
                return Err(bad());
            }
            let (name, amount) = line.rsplit_once(char::is_whitespace).ok_or_else(bad)?;
            let (name, amount) = if let Some(prefix) = name
                .strip_suffix(" Rp")
                .or_else(|| name.strip_suffix(" IDR"))
            {
                (prefix, format!("Rp{amount}"))
            } else {
                (name, amount.to_string())
            };
            entries.push((name.trim().to_string(), amount));
        }
    }
    if entries.is_empty()
        || entries.len() > 500
        || entries
            .iter()
            .any(|(name, _)| name.trim().is_empty() || name.chars().count() > 200)
    {
        return Err(bad());
    }
    // Beside the price of one, another column holds the count or what a line comes to.
    let line_totals = priced
        .filter(|_| !plain && (counted || summed.is_some() || total.is_some()))
        .map(|_| {
            let money = total.or_else(|| {
                summed.filter(|&at| {
                    counted || ["(rp)", "(idr)"].iter().any(|c| header_has(&first[at], c))
                })
            });
            money
                .and_then(|at| {
                    records
                        .iter()
                        .skip(1)
                        .map(|row| line_amount(&row[at]))
                        .collect::<Option<Vec<_>>>()
                })
                .unwrap_or_default()
        });
    let mut separator = None;
    let mut amounts = Vec::new();
    for (_, original) in &entries {
        let lower = original.to_lowercase();
        let number = if let Some(n) = lower
            .strip_prefix("rp")
            .or_else(|| lower.strip_prefix("idr"))
        {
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
    Ok(PriceList {
        source,
        name: String::new(),
        rows,
        line_totals,
        several_months: column(&["date", "tanggal", "tgl"]).is_some_and(|at| {
            let months: BTreeSet<_> = records
                .iter()
                .skip(1)
                .filter_map(|row| month(row.get(at)?))
                .collect();
            months.len() > 1
        }),
    })
}
