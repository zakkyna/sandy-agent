//! The chat as the person sees it.
use super::*;
use crate::store::journal::LEFT_OUT;
use sandy_core::agent::Trouble;
use sandy_core::policy::gate::Kind;
use sandy_core::ports::Artifact;
use sandy_core::protocol_chat::{ChatReply, Did, Doing, HandedFile, Turn, WorkView};
use sandy_core::work::state::WorkState;

fn trouble(code: &str, go_on_at: Option<i64>) -> Option<Trouble> {
    Some(match code {
        "needs_brain" => Trouble::NeedsBrain,
        "signed_out" => Trouble::SignedOut,
        "limit" => Trouble::Limit {
            until: go_on_at.map(|at| UnixMillis(at as u64)),
        },
        "minute_limit" => Trouble::MinuteLimit {
            until: go_on_at.map(|at| UnixMillis(at as u64)),
        },
        "busy" => Trouble::Busy {
            until: go_on_at.map(|at| UnixMillis(at as u64)),
        },
        "no_model" => Trouble::NoModel {
            until: go_on_at.map(|at| UnixMillis(at as u64)),
        },
        "no_credit" => Trouble::NoCredit,
        "blocked" => Trouble::Blocked,
        "charged" => Trouble::Charged,
        "offline" => Trouble::Offline,
        "too_long" => Trouble::TooLong,
        "broken" => Trouble::Broken,
        _ => return None,
    })
}

fn files_of(db: &Connection, work: &str) -> Result<Vec<HandedFile>, RefusalCode> {
    let mut statement = err(db.prepare(
        "SELECT id,name,version,media_type,size,pages,folder FROM files WHERE work_id=?1 ORDER BY ordinal",
    ))?;
    err(err(statement.query_map([work], |r| {
        Ok(HandedFile {
            file_id: r.get(0)?,
            name: r.get(1)?,
            version: r.get(2)?,
            media_type: r.get(3)?,
            size: r.get::<_, i64>(4)? as u64,
            pages: r.get(5)?,
            folder: Some(r.get::<_, String>(6)?).filter(|folder| !folder.is_empty()),
        })
    }))?
    .collect())
}

/// What ran, from the journal: one entry for each kind.
fn did(db: &Connection, work: &str) -> Result<Vec<Did>, RefusalCode> {
    let mut statement = err(db.prepare(
        "SELECT kind,files FROM calls WHERE work_id=?1 AND refused=0 ORDER BY step,ordinal",
    ))?;
    let calls: Vec<(String, String)> =
        err(err(statement.query_map([work], |r| Ok((r.get(0)?, r.get(1)?))))?.collect())?;
    let mut done = Vec::new();
    for kind in Kind::ALL {
        let mut entry = Did {
            kind,
            times: 0,
            files: Vec::new(),
        };
        for (_, files) in calls.iter().filter(|(of, _)| of == kind.as_str()) {
            entry.times += 1;
            for file in serde_json::from_str::<Vec<String>>(files).unwrap_or_default() {
                if !entry.files.contains(&file) {
                    entry.files.push(file);
                }
            }
        }
        if entry.times > 0 {
            done.push(entry);
        }
    }
    Ok(done)
}

impl Store {
    pub(crate) fn turns(&self, session: &Session, channel: &str) -> Result<Vec<Turn>, RefusalCode> {
        let db = self.db()?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        if !session.grants.iter().any(|grant| grant == channel) {
            return Err(RefusalCode::Unavailable);
        }
        type Row = (
            String,
            String,
            Option<String>,
            Option<String>,
            Option<i64>,
            Option<String>,
            Option<i64>,
        );
        let mut statement = err(db.prepare("SELECT m.id,m.parts,w.id,w.state,w.revision,w.trouble,w.go_on_at FROM messages m LEFT JOIN work w ON w.message_id=m.id WHERE m.channel_id=?1 ORDER BY m.seq"))?;
        let rows: Vec<Row> = err(err(statement.query_map([channel], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        }))?
        .collect())?;
        let mut turns = Vec::new();
        for (message_id, parts, work_id, state, revision, code, go_on_at) in rows {
            let mut turn = Turn {
                message_id,
                parts: serde_json::from_str(&parts).map_err(|_| RefusalCode::StorageUnavailable)?,
                work: None,
                reply: None,
            };
            if let (Some(work_id), Some(state), Some(revision)) = (work_id, state, revision) {
                let state = WorkState::parse(&state).ok_or(RefusalCode::StorageUnavailable)?;
                let doing = if state == WorkState::Running {
                    err(db.query_row("SELECT kind,files FROM calls WHERE work_id=?1 AND begun IS NOT NULL AND ended IS NULL ORDER BY step DESC,ordinal LIMIT 1", [&work_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional())?
                        .and_then(|(kind, files)| {
                            Some(Doing {
                                kind: Kind::parse(&kind)?,
                                file: serde_json::from_str::<Vec<String>>(&files)
                                    .unwrap_or_default()
                                    .into_iter()
                                    .next(),
                            })
                        })
                } else {
                    None
                };
                if state == WorkState::Finished {
                    let text = err(db.query_row("SELECT say FROM steps WHERE work_id=?1 AND speaker='brain' ORDER BY seq DESC LIMIT 1", [&work_id], |r| r.get(0)).optional())?;
                    let left_out: Option<String> = err(db.query_row("SELECT say FROM steps WHERE work_id=?1 AND speaker='sandy' AND keep=?2", [work_id.as_str(), LEFT_OUT], |r| r.get(0)).optional())?;
                    turn.reply = Some(ChatReply {
                        text: text.unwrap_or_default(),
                        files: files_of(&db, &work_id)?,
                        did: did(&db, &work_id)?,
                        left_out: left_out
                            .iter()
                            .flat_map(|names| names.lines())
                            .map(String::from)
                            .collect(),
                    });
                }
                turn.work = Some(WorkView {
                    work_id,
                    state,
                    revision: revision.to_string(),
                    doing,
                    trouble: code.and_then(|code| trouble(&code, go_on_at)),
                });
            }
            turns.push(turn);
        }
        Ok(turns)
    }
    /// Where the bytes of a handed file lie.
    pub(crate) fn file(&self, session: &Session, id: &str) -> Result<Artifact, RefusalCode> {
        let db = self.db()?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        let (channel, digest, size): (String, String, i64) = err(db
            .query_row(
                "SELECT channel_id,digest,size FROM files WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional())?
        .ok_or(RefusalCode::Unavailable)?;
        if !session.grants.contains(&channel) {
            return Err(RefusalCode::Unavailable);
        }
        Ok(Artifact {
            digest,
            size: size as u64,
        })
    }
}
