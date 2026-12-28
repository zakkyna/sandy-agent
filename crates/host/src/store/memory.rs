//! What another assistant knew of the person, as they read and changed it before
//! they let Sandy keep it.
use super::*;
use sandy_core::policy::address::invisible;
use sandy_core::protocol_chat::{MemorySource, MemoryView};

/// The most characters from one assistant. All of it goes to the brain with every
/// request.
const AT_MOST: usize = 8_000;

pub(super) fn named(source: MemorySource) -> &'static str {
    match source {
        MemorySource::Chatgpt => "chatgpt",
        MemorySource::Claude => "claude",
        MemorySource::Gemini => "gemini",
        MemorySource::Other => "other",
    }
}

impl Store {
    /// Takes the place of what came from the same assistant before. Empty `text`
    /// forgets it.
    pub fn remember(
        &self,
        source: MemorySource,
        text: &str,
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        // What the person cannot see, they did not read.
        let shown = |c: &char| matches!(c, '\n' | '\t') || !invisible(*c);
        let text: String = text.replace("\r\n", "\n").chars().filter(shown).collect();
        let text = text.trim();
        if text.chars().count() > AT_MOST {
            return Err(RefusalCode::InvalidRequest);
        }
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        write(
            &tx,
            "INSERT INTO memory(source,text,at) VALUES(?1,?2,?3)
             ON CONFLICT(source) DO UPDATE SET text=excluded.text, at=max(excluded.at,at+1)
             WHERE text<>excluded.text",
            params![named(source), text, now.0 as i64],
        )?;
        err(tx.commit())
    }

    pub fn memory(&self) -> Result<Vec<MemoryView>, RefusalCode> {
        let db = self.db()?;
        let all = [
            MemorySource::Chatgpt,
            MemorySource::Claude,
            MemorySource::Gemini,
            MemorySource::Other,
        ];
        let mut kept = Vec::new();
        for source in all {
            let sql = "SELECT text,at FROM memory WHERE source=?1 AND text<>''";
            let row = db.query_row(sql, [named(source)], |r| Ok((r.get(0)?, r.get(1)?)));
            if let Some((text, at)) = err(row.optional())? {
                kept.push(MemoryView { source, text, at });
            }
        }
        Ok(kept)
    }
}
