use sandy_core::work::{menu::SourceVersion, quotes::QuoteText};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnreadableQuote {
    TooLarge,
    NotText,
    HiddenCharacters,
    Empty,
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
    if text.chars().any(|c| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')) { return Err(UnreadableQuote::HiddenCharacters); }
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
