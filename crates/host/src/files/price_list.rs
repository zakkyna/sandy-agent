use sandy_core::work::menu::{PriceList, PriceRow, Question, RowRef, Rupiah, SourceVersion};
use sha2::{Digest, Sha256};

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
    let product = first.iter().position(|h| {
        header(
            h,
            &[
                "product",
                "product name",
                "name",
                "item",
                "produk",
                "nama produk",
                "nama",
                "barang",
            ],
        )
    });
    let price = first.iter().position(|h| {
        header(
            h,
            &[
                "price",
                "price (rp)",
                "price (idr)",
                "harga",
                "harga (rp)",
                "harga (idr)",
            ],
        )
    });
    let plain = product.is_none() || price.is_none();
    let mut currency = declared.rupiah;
    let mut entries = Vec::new();
    if let (Some(p), Some(a)) = (product, price) {
        currency |=
            first[a].to_lowercase().contains("rp") || first[a].to_lowercase().contains("idr");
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
        if number.is_empty()
            || number
                .chars()
                .any(|c| !c.is_ascii_digit() && c != '.' && c != ',')
        {
            return Err(Question::UnclearAmount { text: raw.into() });
        }
        let sep = if number.contains('.') {
            Some('.')
        } else if number.contains(',') {
            Some(',')
        } else {
            None
        };
        if let Some(sep) = sep {
            let parts: Vec<_> = number.split(sep).collect();
            if parts[0].is_empty()
                || parts[0].len() > 3
                || parts
                    .iter()
                    .skip(1)
                    .any(|p| p.len() != 3 || !p.bytes().all(|b| b.is_ascii_digit()))
                || separator.is_some_and(|s| s != sep)
            {
                return Err(Question::UnclearAmount { text: raw.into() });
            }
            if declared.locale.is_some_and(|locale| {
                (locale == Locale::English && sep != ',')
                    || (locale == Locale::Indonesian && sep != '.')
            }) {
                return Err(Question::UnclearAmount { text: raw.into() });
            }
            separator = Some(sep);
        }
        amounts.push(
            number
                .replace(['.', ','], "")
                .parse::<u64>()
                .map_err(|_| Question::UnclearAmount { text: raw.into() })?,
        );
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
    Ok(PriceList { source, rows })
}
