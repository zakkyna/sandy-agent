//! Finds earlier requests by a word of theirs, without a brain.
use super::chat::{answer_of, files_of};
use super::*;
use sandy_core::protocol_chat::{By, Found, GivenFile, Hit};

/// About 120 characters of `text` around `word`, cut at spaces.
pub(crate) fn snippet(text: &str, word: &str) -> String {
    let found = text.to_lowercase().find(word).unwrap_or(0);
    // A letter can take more room in lower case, so its place is counted.
    let mut passed = 0;
    let at = text
        .char_indices()
        .find(|(_, c)| {
            passed += c.to_lowercase().map(char::len_utf8).sum::<usize>();
            passed > found
        })
        .map_or(0, |(i, _)| i);
    let from = text[..at].char_indices().rev().nth(39).map_or(0, |(i, _)| {
        i + text[i..at].find(char::is_whitespace).unwrap_or(0)
    });
    let to = text[from..]
        .char_indices()
        .nth(120)
        .map_or(text.len(), |(n, _)| {
            from + text[from..from + n].rfind(char::is_whitespace).unwrap_or(n)
        });
    let words: Vec<&str> = text[from..to].split_whitespace().collect();
    let cut = |here: bool| if here { "…" } else { "" };
    let (before, after) = (cut(from > 0), cut(!text[to..].trim().is_empty()));
    format!("{before}{}{after}", words.join(" "))
}

/// An answer without the marks that shape it, as it is read in the chat.
fn plain(answer: &str) -> String {
    let mut lines = Vec::new();
    for line in answer.lines().map(str::trim) {
        // What parts the head of a table from its rows, or one part from the next.
        if line.contains("--") && line.chars().all(|c| "|-: ".contains(c)) {
            continue;
        }
        let line = line.trim_start_matches(['#', '>']).trim_start();
        let mut line = line.replace("**", "").replace('`', "");
        if line.starts_with('|') {
            let cells = line.trim_matches('|').split('|').map(str::trim);
            line = cells.collect::<Vec<_>>().join(", ") + ";";
        }
        // Of a link only its words.
        while let Some(end) = line.find("](http") {
            let close = line[end..].find(')').map_or(line.len(), |n| end + n + 1);
            line.replace_range(end..close, "");
            if let Some(start) = line[..end].rfind('[') {
                line.remove(start);
            }
        }
        lines.push(line);
    }
    lines.join("\n").trim_end_matches(';').into()
}

impl Store {
    pub(crate) fn answer(&self, work: &str) -> Result<Option<String>, RefusalCode> {
        answer_of(&*self.db()?, work)
    }

    /// The requests with every word, or else those with the most of them, newest
    /// first. Without words those with a file.
    pub(crate) fn find(
        &self,
        session: &Session,
        channel: &str,
        words: &str,
        before: Option<&str>,
        limit: usize,
    ) -> Result<Found, RefusalCode> {
        let db = self.db()?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        if !session.grants.iter().any(|grant| grant == channel) {
            return Err(RefusalCode::Unavailable);
        }
        let before: i64 = match before {
            None => i64::MAX,
            Some(id) => err(db
                .query_row(
                    "SELECT seq FROM messages WHERE id=?1 AND channel_id=?2",
                    [id, channel],
                    |r| r.get(0),
                )
                .optional())?
            .ok_or(RefusalCode::Unavailable)?,
        };
        let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
        let mut statement = err(db.prepare("SELECT m.seq,m.id,m.created,m.parts,w.id,w.state='finished' FROM messages m LEFT JOIN work w ON w.message_id=m.id WHERE m.channel_id=?1 ORDER BY m.seq DESC"))?;
        let mut rows = err(statement.query([channel]))?;
        let mut read = err(db.prepare("SELECT outcome FROM calls WHERE work_id=?1 AND tool='read_file' AND refused=0 AND outcome IS NOT NULL ORDER BY step,ordinal"))?;
        let mut size = err(db.prepare(
            "SELECT size FROM inputs WHERE actor=?1 AND item_id=?2 AND version=?3 AND 'sha256:'||digest=?4",
        ))?;
        // The best so far, of all requests, so that each page has the same measure.
        let mut most = 0;
        let mut hits = Vec::new();
        while let Some(row) = err(rows.next())? {
            let seq: i64 = err(row.get(0))?;
            let parts: Vec<MessagePart> = serde_json::from_str(&err(row.get::<_, String>(3))?)
                .map_err(|_| RefusalCode::StorageUnavailable)?;
            let work: Option<String> = err(row.get(4))?;
            // Each text with who it is from, and the file it is the name of.
            let mut texts: Vec<(By, Option<String>, String)> = Vec::new();
            let mut given = Vec::new();
            for part in parts {
                match part {
                    MessagePart::Text { text, .. } => texts.push((By::You, None, text)),
                    MessagePart::Attachment {
                        item_id,
                        name,
                        version,
                        digest,
                        ..
                    } => {
                        texts.push((By::File, Some(name.clone()), name.clone()));
                        let size: Option<i64> = err(size
                            .query_row([&session.actor, &item_id, &version, &digest], |r| r.get(0))
                            .optional())?;
                        if let Some(size) = size {
                            given.push(GivenFile {
                                item_id,
                                name,
                                version,
                                digest,
                                size: size as u64,
                            });
                        }
                    }
                    _ => {}
                }
            }
            let mut files = Vec::new();
            if let Some(work) = &work {
                if err(row.get(5))? {
                    let answer = answer_of(&db, work)?;
                    texts.extend(answer.map(|text| (By::Sandy, None, text)));
                    files = files_of(&db, work)?;
                }
                for file in &files {
                    let folder = file.folder.iter().map(|folder| format!("{folder}/"));
                    let path = folder.chain([file.name.clone()]).collect();
                    texts.push((By::File, Some(file.name.clone()), path));
                }
                for text in err(read.query_map([work], |r| r.get(0)))? {
                    texts.push((By::File, None, err(text)?));
                }
            }
            let mut first = None;
            let mut has = vec![false; words.len()];
            for (by, name, text) in &texts {
                let lower = text.to_lowercase();
                for (word, has) in words.iter().zip(&mut has) {
                    if lower.contains(word) {
                        *has = true;
                        first.get_or_insert_with(|| {
                            let part = match by {
                                By::Sandy => snippet(&plain(text), word),
                                _ => snippet(text, word),
                            };
                            (*by, name.clone(), part)
                        });
                    }
                }
            }
            let has = has.into_iter().filter(|has| *has).count();
            if has < most || (has == 0 && (!words.is_empty() || files.len() + given.len() == 0)) {
                continue;
            }
            if has > most {
                most = has;
                hits.clear();
            }
            // One more than fits tells that there are more.
            if seq >= before || hits.len() > limit {
                continue;
            }
            let (by, name, snippet) = first.unwrap_or_else(|| {
                let words = texts.iter().find(|(by, ..)| *by == By::You);
                let words = words.map_or(String::new(), |(.., text)| snippet(text, ""));
                (By::You, None, words)
            });
            hits.push(Hit {
                message_id: err(row.get(1))?,
                at: UnixMillis(err(row.get::<_, i64>(2))? as u64),
                by,
                name,
                snippet,
                given,
                files,
            });
        }
        let more = hits.len() > limit;
        hits.truncate(limit);
        Ok(Found {
            hits,
            more,
            all: most == words.len(),
        })
    }
}
