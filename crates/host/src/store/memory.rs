//! What Sandy remembers of the person: what another assistant knew, as they read
//! and changed it, and what Sandy noted from their requests.
use super::journal::Job;
use super::*;
use sandy_core::policy::address::invisible;
use sandy_core::protocol_chat::{MemorySource, MemoryView};

/// The most characters from one assistant, and of all that Sandy noted. All of it goes to the brain with every
/// request.
pub(crate) const AT_MOST: usize = 8_000;
/// The most characters of one note.
const NOTE: usize = 300;
/// It stays forgotten when its request goes too.
const FORGET: &str =
    "UPDATE remembered SET text='',message_id=NULL,at=max(?2,at+1) WHERE id=?1 AND text<>''";

pub(super) fn named(source: MemorySource) -> &'static str {
    match source {
        MemorySource::Chatgpt => "chatgpt",
        MemorySource::Claude => "claude",
        MemorySource::Gemini => "gemini",
        MemorySource::Other => "other",
        MemorySource::ChatgptApp => "chatgpt_app",
        MemorySource::ClaudeApp => "claude_app",
        MemorySource::GeminiApp => "gemini_app",
        MemorySource::Chat => "chat",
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
        let text = shown(text);
        if source == MemorySource::Chat || text.chars().count() > AT_MOST {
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
            MemorySource::ChatgptApp,
            MemorySource::ClaudeApp,
            MemorySource::GeminiApp,
        ];
        let mut kept = Vec::new();
        for source in all {
            let sql = "SELECT text,at FROM memory WHERE source=?1 AND text<>''";
            let row = db.query_row(sql, [named(source)], |r| Ok((r.get(0)?, r.get(1)?)));
            if let Some((text, at)) = err(row.optional())? {
                kept.push(MemoryView {
                    source,
                    text,
                    at,
                    id: None,
                    message_id: None,
                });
            }
        }
        let sql = "SELECT id,message_id,text,at FROM remembered WHERE text<>'' ORDER BY at,rowid";
        let mut noted = err(db.prepare(sql))?;
        let noted = err(noted.query_map([], |r| {
            Ok(MemoryView {
                source: MemorySource::Chat,
                id: r.get(0)?,
                message_id: r.get(1)?,
                text: r.get(2)?,
                at: r.get(3)?,
            })
        }))?;
        for one in noted {
            kept.push(err(one)?);
        }
        Ok(kept)
    }

    /// Notes a fact from the request of this job, in place of `replaces`, which
    /// goes when `text` is empty. None when the worker has lost the job, or the
    /// person already took this very note back.
    pub(crate) fn note(
        &self,
        job: &Job,
        text: &str,
        replaces: Option<&str>,
        now: UnixMillis,
    ) -> Result<Option<()>, RefusalCode> {
        let text = shown(text);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.chars().count() > NOTE || (text.is_empty() && replaces.is_none()) {
            return Err(RefusalCode::InvalidRequest);
        }
        let id = serde_json::json!([job.id, text]).to_string();
        let id = &migrate::digest(&id)[..12];
        self.change(job, |tx| {
            let known = "SELECT EXISTS(SELECT 1 FROM remembered WHERE id=?1 AND text<>'')";
            if let Some(old) = replaces
                && !err(tx.query_row(known, [old], |r| r.get::<_, bool>(0)))?
            {
                // The same call again, after the program was cut off.
                let done: bool = err(tx.query_row(known, [id], |r| r.get(0)))?;
                return done.then_some(Some(())).ok_or(RefusalCode::Unavailable);
            }
            if text.is_empty() {
                err(tx.execute(FORGET, params![replaces, now.0 as i64]))?;
                return Ok(Some(()));
            }
            let (all, same): (i64, bool) = err(tx.query_row(
                "SELECT COALESCE(SUM(length(text)),0),COALESCE(MAX(lower(text)=lower(?2)),0) FROM remembered WHERE id IS NOT ?1",
                params![replaces, text],
                |r| Ok((r.get(0)?, r.get(1)?)),
            ))?;
            if !same && all as usize + text.chars().count() > AT_MOST {
                return Err(RefusalCode::Conflict);
            }
            let kept = same || err(tx.execute(
                "INSERT INTO remembered(id,message_id,text,at) SELECT ?2,message_id,?3,?4 FROM work WHERE id=?1 ON CONFLICT(id) DO NOTHING",
                params![job.id, id, text, now.0 as i64],
            ))? > 0;
            if kept && replaces.is_some() {
                err(tx.execute(FORGET, params![replaces, now.0 as i64]))?;
            }
            Ok(kept.then_some(()))
        })
        .map(Option::flatten)
    }

    /// The person takes back what Sandy noted.
    pub fn forget_note(&self, id: &str, now: UnixMillis) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        write(&tx, FORGET, params![id, now.0 as i64])?;
        err(tx.commit())
    }
}

/// What the person cannot see, they did not read.
fn shown(text: &str) -> String {
    let shown = |c: &char| matches!(c, '\n' | '\t') || !invisible(*c);
    let text: String = text.replace("\r\n", "\n").chars().filter(shown).collect();
    text.trim().into()
}
