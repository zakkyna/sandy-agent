#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rupiah(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub rows: Vec<PriceRow>,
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Change {
    row: RowRef,
    amount: Rupiah,
    before: Rupiah,
}

fn folded(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

const NAME_SEPARATORS: [(&str, char); 9] = [
    (" the same price as ", '\u{e000}'),
    (" menjadi ", '\u{e001}'),
    (" dengan ", '\u{e002}'),
    (" and ", '\u{e003}'),
    (" dan ", '\u{e004}'),
    (" to ", '\u{e005}'),
    (" at ", '\u{e006}'),
    (" jadi ", '\u{e007}'),
    (" by ", '\u{e008}'),
];

fn decode_name(s: &str) -> String {
    NAME_SEPARATORS
        .iter()
        .take(9)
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

fn parse_number(s: &str, text: &str) -> Result<u64, Question> {
    let s = s
        .trim()
        .strip_prefix("rp")
        .or_else(|| s.trim().strip_prefix("idr"))
        .unwrap_or(s.trim())
        .trim();
    grouped_amount(s)
        .map(|(amount, _)| amount)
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

pub fn ground_instruction(instruction: &str, context: &MenuContext) -> Result<Direction, Question> {
    let text = instruction.to_string();
    let mut s = folded(instruction);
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
    let list = context.approved.as_ref().unwrap_or(&context.original);
    if [
        "make the menu pdf",
        "make the menu",
        "buatkan pdf menu",
        "buat pdf menu",
        "keep the list unchanged",
        "keep the menu unchanged",
        "jangan ubah",
        "don't change",
    ]
    .contains(&s.as_str())
    {
        return Ok(Direction {
            text,
            source: list.source.clone(),
            changes: Vec::new(),
            relative: Vec::new(),
        });
    }
    if s.contains("don't ")
        || s.contains("do not ")
        || s.contains("jangan ")
        || s.contains("what if")
        || s.contains("bagaimana kalau")
    {
        return Err(Question::UnclearOperation { text });
    }
    if let Some(name) = s
        .strip_prefix("only for ")
        .or_else(|| s.strip_prefix("hanya untuk "))
    {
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
        });
    }
    if s.chars().any(|c| ('\u{e000}'..='\u{e008}').contains(&c))
        || list.rows.iter().any(|r| {
            r.name
                .chars()
                .any(|c| ('\u{e000}'..='\u{e008}').contains(&c))
        })
    {
        return Err(Question::UnclearTarget { text });
    }
    let mut names: Vec<_> = list.rows.iter().map(|row| folded(&row.name)).collect();
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    for name in names {
        let encoded = NAME_SEPARATORS
            .iter()
            .fold(name.clone(), |value, (word, marker)| {
                value.replace(word, &marker.to_string())
            });
        if encoded != name {
            s = s.replace(&name, &encoded);
        }
    }
    let mut changes = Vec::new();
    let mut relative = true;
    let mut unclear_amount = false;
    let clauses: Vec<_> = s.split(" and ").flat_map(|p| p.split(" dan ")).collect();
    for clause in &clauses {
        let (part, selector) = split_selector(clause, list, &text)?;
        if selector.is_some() && clauses.len() > 1 {
            return Err(Question::UnclearBase {
                named: String::new(),
                text,
            });
        }
        let (op, rest) = if let Some(v) = part.strip_prefix("change ") {
            ("set", v)
        } else if let Some(v) = part.strip_prefix("set ") {
            ("set", v)
        } else if let Some(v) = part.strip_prefix("ubah ") {
            ("set", v)
        } else if let Some(v) = part.strip_prefix("raise ") {
            ("up", v)
        } else if let Some(v) = part.strip_prefix("increase ") {
            ("up", v)
        } else if let Some(v) = part.strip_prefix("naikkan ") {
            ("up", v)
        } else if let Some(v) = part.strip_prefix("lower ") {
            ("down", v)
        } else if let Some(v) = part.strip_prefix("decrease ") {
            ("down", v)
        } else if let Some(v) = part.strip_prefix("turunkan ") {
            ("down", v)
        } else if let Some(v) = part.strip_prefix("make ") {
            ("match", v)
        } else if let Some(v) = part.strip_prefix("samakan ") {
            ("match_id", v)
        } else {
            return Err(Question::UnclearOperation { text });
        };
        let rest = rest
            .strip_prefix("the price of ")
            .or_else(|| rest.strip_prefix("price of "))
            .or_else(|| rest.strip_prefix("harga "))
            .unwrap_or(rest);
        let delimiters: &[&str] = match op {
            "set" => &[" to ", " at ", " jadi ", " menjadi "],
            "match" => &[" the same price as "],
            "match_id" => &[" dengan "],
            _ => &[" by "],
        };
        let split = delimiters.iter().find_map(|d| rest.split_once(d));
        let (name, value) = if let Some(pair) = split {
            pair
        } else if op == "up" || op == "down" {
            rest.rsplit_once(' ')
                .ok_or_else(|| Question::UnclearAmount { text: text.clone() })?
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

#[cfg(test)]
mod tests {
    use super::*;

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
}

pub const MENU_PURPOSE: &str = "menu prices match the source and instruction";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposedChange {
    pub position: u32,
    pub amount: Rupiah,
}

#[derive(Clone, Debug, PartialEq, Eq)]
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
}

impl ExpectedMenu {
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
        })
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
    pub evidence: String,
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

pub fn verify_result(
    expected: &ExpectedMenu,
    observed: &ObservedMenu,
    proposal: &Proposal,
) -> Verification {
    let expected_names: Vec<_> = expected
        .result
        .rows
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    let observed_names: Vec<_> = observed.rows.iter().map(|r| r.name.as_str()).collect();
    let mut sorted_expected = expected_names.clone();
    let mut sorted_observed = observed_names.clone();
    sorted_expected.sort_unstable();
    sorted_observed.sort_unstable();
    let checks = [
        (
            "source_unchanged",
            expected.source.source == observed.source && proposal.source == expected.source.source,
        ),
        ("instruction_grounded", !expected.instruction.is_empty()),
        (
            "proposal_matches_instruction",
            proposal.changes == expected.changes && proposal.operation == expected.instruction,
        ),
        ("page_count", observed.page_count == 1),
        (
            "page_size",
            (observed.page_size.0 - 595.276).abs() < 1.0
                && (observed.page_size.1 - 841.89).abs() < 1.0,
        ),
        (
            "title",
            expected
                .title
                .as_ref()
                .zip(observed.title.as_ref())
                .is_some_and(|(expected, observed)| expected == &observed.text && observed.visible),
        ),
        ("row_order", observed_names == expected_names),
        ("names", sorted_expected == sorted_observed),
        ("row_count", expected_names.len() == observed_names.len()),
        (
            "amounts",
            observed.rows.len() == expected.result.rows.len()
                && observed
                    .rows
                    .iter()
                    .zip(&expected.result.rows)
                    .all(|(a, b)| a.amount == format_rupiah(b.amount)),
        ),
        (
            "unchanged_rows",
            observed
                .rows
                .iter()
                .zip(&expected.source.rows)
                .zip(&expected.result.rows)
                .all(|((a, b), c)| b.amount != c.amount || a.amount == format_rupiah(b.amount)),
        ),
        (
            "visible_rows",
            !observed.rows.is_empty() && observed.rows.iter().all(|r| r.visible),
        ),
        (
            "output_digest",
            !observed.output_digest.is_empty() && observed.output_digest == proposal.output_digest,
        ),
    ]
    .into_iter()
    .map(|(name, pass)| Check {
        name,
        state: if observed.page_count == 0
            && name != "source_unchanged"
            && name != "instruction_grounded"
            && name != "proposal_matches_instruction"
            || name == "output_digest" && observed.output_digest.is_empty()
            || name == "title" && expected.title.is_none()
        {
            CheckState::Missing
        } else if pass {
            CheckState::Pass
        } else {
            CheckState::Fail
        },
        evidence: format!(
            "source {} output {}: {}",
            observed.source.digest,
            observed.output_digest,
            if pass { "matched" } else { "did not match" }
        ),
    })
    .collect::<Vec<_>>();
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
