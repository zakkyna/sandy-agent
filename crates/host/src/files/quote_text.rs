use sandy_core::work::{menu::SourceVersion, quotes::QuoteText};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnreadableQuote {
    TooLarge,
    NotText,
    HiddenCharacters,
    Empty,
}

// Unicode's default ignorable code points: a reader sees nothing where they stand.
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fff8}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

pub fn read_quote(
    bytes: &[u8],
    source_id: &str,
    version: &str,
) -> Result<QuoteText, UnreadableQuote> {
    if bytes.len() > 65_536 {
        return Err(UnreadableQuote::TooLarge);
    }
    let raw = std::str::from_utf8(bytes).map_err(|_| UnreadableQuote::NotText)?;
    if raw
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(UnreadableQuote::NotText);
    }
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut previous = None;
    for c in text.chars() {
        // U+FE0F after a symbol only chooses the emoji form; after a letter it hides.
        let emoji_form = c == '\u{fe0f}'
            && previous.is_some_and(|p: char| !p.is_ascii() && !p.is_alphanumeric());
        if invisible(c) && !emoji_form {
            return Err(UnreadableQuote::HiddenCharacters);
        }
        previous = Some(c);
    }
    if text.trim().is_empty() {
        return Err(UnreadableQuote::Empty);
    }
    Ok(QuoteText {
        source: SourceVersion {
            source_id: source_id.into(),
            version: version.into(),
            digest: Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        },
        text: text.into(),
    })
}
