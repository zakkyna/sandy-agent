//! Small mistakes of weak models in a call, mended where only one meaning is
//! possible.
//!
//! `repair` is a translation into Rust of `repairJson` from pi,
//! `packages/ai/src/utils/json-parse.ts` at commit
//! f925ebc1f8d8ed718a105937e4647ceff3642ac2 of
//! <https://github.com/badlogic/pi-mono>, MIT licence, in
//! THIRD-PARTY-NOTICES.md. The rest is Sandy's own. Unlike the original,
//! `\b` and `\f` count as no escape: what a model means by them is a
//! backslash, as in a regular expression, never a backspace or a form feed.
use serde_json::{Value, json};

/// The text with raw control characters inside its strings escaped and every
/// backslash that starts no escape doubled. A text that needs none of this
/// comes back as it is.
fn repair(json: &str) -> String {
    let mut repaired = String::with_capacity(json.len());
    let mut in_string = false;
    let mut chars = json.chars();
    while let Some(next) = chars.next() {
        if !in_string {
            repaired.push(next);
            in_string = next == '"';
            continue;
        }
        match next {
            '"' => {
                repaired.push(next);
                in_string = false;
            }
            '\\' => {
                let mut after = chars.clone();
                match after.next() {
                    Some('u')
                        if after
                            .clone()
                            .take(4)
                            .filter(char::is_ascii_hexdigit)
                            .count()
                            == 4 =>
                    {
                        repaired.push_str("\\u");
                        repaired.extend(after.by_ref().take(4));
                        chars = after;
                    }
                    Some(known @ ('"' | '\\' | '/' | 'n' | 'r' | 't')) => {
                        repaired.push('\\');
                        repaired.push(known);
                        chars = after;
                    }
                    _ => repaired.push_str("\\\\"),
                }
            }
            '\n' => repaired.push_str("\\n"),
            '\r' => repaired.push_str("\\r"),
            '\t' => repaired.push_str("\\t"),
            control if control < ' ' => {
                repaired.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => repaired.push(other),
        }
    }
    repaired
}

/// Whether a text or a bracket of it is still open at its end.
pub fn looks_cut(text: &str) -> bool {
    let (mut in_string, mut escaped, mut open) = (false, false, 0_i64);
    for next in text.chars() {
        match next {
            _ if escaped => escaped = false,
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            '{' | '[' if !in_string => open += 1,
            '}' | ']' if !in_string => open -= 1,
            _ => {}
        }
    }
    in_string || open > 0
}

fn parse(text: &str) -> Option<Value> {
    serde_json::from_str(&repair(text)).ok()
}

/// The object that the text of a call's arguments stands for, also when it was
/// packed into a text once more. None when it cannot be read.
pub fn arguments(text: &str) -> Option<Value> {
    // A call of a tool that needs nothing may come with nothing.
    if text.trim().is_empty() {
        return Some(json!({}));
    }
    let value = match parse(text)? {
        Value::String(packed) => parse(&packed)?,
        value => value,
    };
    value.is_object().then_some(value)
}

/// The tool among `known` that `asked` names, in this or another spelling. A
/// name that is only similar is none of them: it may mean the opposite.
pub fn name<'a>(asked: &str, known: &[&'a str]) -> Option<&'a str> {
    let plain = |name: &str| {
        name.chars()
            .filter(|c| !matches!(c, '_' | '-' | ' '))
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let asked = plain(asked.strip_prefix("functions.").unwrap_or(asked));
    known.iter().find(|name| plain(name) == asked).copied()
}
