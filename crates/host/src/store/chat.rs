//! The chat as the person sees it.
use super::*;
use crate::agent::{
    GIVE_WORK, KEEP_WAY, LOOK_BACK, REMEMBER, SCHEDULE, SHOW_PROJECT, USE_SKILL, WAIT,
};
use crate::names::one_name;
use crate::store::journal::{COMPARE, FOUND, LEFT_OUT, LOOKED, NO_CLOSING, SINCE};
use crate::store::questions::{add, open_questions, sent, sources, web_view};
use sandy_core::agent::{RAN_WELL, Trouble, Web};
use sandy_core::policy::clock::late;
use sandy_core::policy::gate::Kind;
use sandy_core::ports::Artifact;
use sandy_core::protocol_chat::{
    ChatReply, ClockView, Did, Doing, FinishedStep, HandedFile, Source, Turn, WorkView,
};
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
        "billing_unknown" => Trouble::BillingUnknown,
        "blocked" => Trouble::Blocked,
        "charged" => Trouble::Charged,
        "offline" => Trouble::Offline,
        "too_long" => Trouble::TooLong,
        "broken" => Trouble::Broken,
        _ => return None,
    })
}

pub(super) fn files_of(db: &Connection, work: &str) -> Result<Vec<HandedFile>, RefusalCode> {
    let mut statement = err(db.prepare(
        "SELECT id,name,version,media_type,size,pages,folder,changed FROM files WHERE work_id=?1 ORDER BY ordinal",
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
            changed: r
                .get::<_, Option<String>>(7)?
                .and_then(|changed| serde_json::from_str(&changed).ok()),
        })
    }))?
    .collect())
}

/// The last words of the brain that were for the person.
pub(super) fn answer_of(db: &Connection, work: &str) -> Result<Option<String>, RefusalCode> {
    err(db.query_row("SELECT say FROM steps WHERE work_id=?1 AND speaker='brain' AND COALESCE(keep,'') NOT IN (?2,?3,?4) ORDER BY seq DESC LIMIT 1", [work, COMPARE, LOOKED, FOUND], |r| r.get(0)).optional())
}

/// The journal deliberately marks a private run as non-replayable. The
/// separate setup record tells the person whether anything was enabled.
fn activity(name: &str) -> Option<Kind> {
    match Kind::parse(name)? {
        Kind::Install => Some(Kind::Run),
        other => Some(other),
    }
}

/// The tools that touch nothing of the person's, as JSON. What is to be seen of
/// them has a place of its own.
fn own_tools() -> String {
    serde_json::json!([
        SCHEDULE,
        KEEP_WAY,
        sends::TOOL,
        WAIT,
        REMEMBER,
        LOOK_BACK,
        USE_SKILL,
        SHOW_PROJECT
    ])
    .to_string()
}

/// The skills the answer was made with.
fn used(db: &Connection, work: &str) -> Result<Vec<String>, RefusalCode> {
    let sql = "SELECT DISTINCT json_extract(arguments,'$.name') FROM calls WHERE work_id=?1 AND tool=?2 AND refused=0 AND json_type(arguments,'$.name')='text' ORDER BY step,ordinal";
    let mut used = err(db.prepare(sql))?;
    let used = err(used.query_map([work, USE_SKILL], |r| r.get(0)))?;
    err(used.collect())
}

/// What ran, from the journal: one entry for each kind, without the internet,
/// which [`web_view`] tells of. Of the made files it
/// names those of the answer, `handed`: others were moved or removed on the way,
/// and the journal does not name every file of a large job.
fn did(db: &Connection, work: &str, handed: &[HandedFile]) -> Result<Vec<Did>, RefusalCode> {
    let mut statement = err(db.prepare(
        // A read of nothing but drafts is not a read of the person's files. A
        // file of theirs that could not be read was looked at all the same. A
        // proposal has a card of its own.
        "SELECT kind,files,unread,tool=?3 FROM calls WHERE work_id=?1 AND refused=0 AND tool NOT IN (SELECT value FROM json_each(?2)) AND NOT (tool IN ('read_file','compare_files') AND files='[]' AND instr(replace(arguments,'\"./','\"'),'\"attached/')=0 AND instr(replace(arguments,'\"./','\"'),'\"results/')=0) ORDER BY step,ordinal",
    ))?;
    let calls: Vec<(String, String, String, bool)> = err(err(statement
        .query_map([work, &own_tools(), GIVE_WORK], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        }))?
    .collect())?;
    let (others, calls): (Vec<_>, Vec<_>) = calls.into_iter().partition(|call| call.3);
    let handed: Vec<String> = handed
        .iter()
        .map(|file| match &file.folder {
            Some(folder) => format!("{folder}/{}", file.name),
            None => file.name.clone(),
        })
        .collect();
    let mut written = Vec::new();
    let mut done = Vec::new();
    for kind in Kind::ALL.into_iter().filter(|kind| *kind != Kind::Internet) {
        let mut entry = Did {
            kind,
            times: 0,
            files: Vec::new(),
            unread: Vec::new(),
            others: false,
        };
        let add = |to: &mut Vec<String>, names: &str| {
            for name in serde_json::from_str::<Vec<String>>(names).unwrap_or_default() {
                if !to.contains(&name) {
                    to.push(name);
                }
            }
        };
        for (_, files, unread, _) in calls.iter().filter(|(of, ..)| activity(of) == Some(kind)) {
            entry.times += 1;
            add(&mut entry.files, files);
            add(&mut entry.unread, unread);
        }
        // What another call read was opened after all.
        entry.unread.retain(|name| {
            !entry
                .files
                .iter()
                .any(|read| one_name(read) == one_name(name))
        });
        let named: Vec<_> = entry.files.iter().map(|file| one_name(file)).collect();
        let named = |file: &String| named.contains(&one_name(file));
        match kind {
            Kind::Write => {
                entry.files = handed.iter().filter(|file| named(file)).cloned().collect();
                written = entry.files.clone();
            }
            Kind::Run => {
                entry.files = handed
                    .iter()
                    .filter(|file| named(file) || !written.contains(file))
                    .cloned()
                    .collect();
            }
            _ => {}
        }
        if entry.times > 0 {
            done.push(entry);
        }
    }
    if !others.is_empty() {
        done.push(Did {
            kind: Kind::Run,
            times: others.len() as u32,
            files: Vec::new(),
            unread: Vec::new(),
            others: true,
        });
    }
    Ok(done)
}

/// What the clock wrote down when it sent a message.
fn clock_view(clock: &str) -> Result<ClockView, RefusalCode> {
    #[derive(serde::Deserialize)]
    struct Sent {
        planned: String,
        sent: String,
        missed: Option<u32>,
        origin: Option<String>,
    }
    let read = || {
        let Sent {
            planned,
            sent,
            missed,
            origin,
        } = serde_json::from_str(clock).ok()?;
        let late = late(planned.parse().ok()?, sent.parse().ok()?);
        Some(ClockView {
            planned,
            origin,
            missed,
            late: late.then_some(sent),
        })
    };
    read().ok_or(RefusalCode::StorageUnavailable)
}
fn names(files: &str) -> Vec<String> {
    serde_json::from_str(files).unwrap_or_default()
}
fn web_of(web: Option<String>) -> Web {
    web.and_then(|web| serde_json::from_str(&web).ok())
        .unwrap_or_default()
}
fn doing(kind: Kind, files: &[String], web: Web) -> Doing {
    Doing {
        kind,
        count: (files.len() > 1).then_some(files.len() as u32),
        file: files.first().cloned(),
        words: web.words.or_else(|| web.question.clone()),
        // The last one that was dialled is the one whose page it is.
        site: web.hosts.into_iter().next_back(),
        research: web.question.is_some(),
        by: web.by,
        service: web.service,
        role: web.role,
    }
}

/// How many questions of a job are looked into now, when more than one.
fn side_by_side(db: &Connection, work: &str) -> Result<Option<u32>, RefusalCode> {
    let count: u32 = err(db.query_row(
        "SELECT COUNT(*) FROM calls WHERE work_id=?1 AND begun IS NOT NULL AND ended IS NULL AND json_extract(web,'$.question') IS NOT NULL",
        [work],
        |r| r.get(0),
    ))?;
    Ok((count > 1).then_some(count))
}

/// The calls of a job that ran to an end. Those that were refused before they
/// began are none: nothing was done. A proposal has its card.
fn finished(db: &Connection, work: &str) -> Result<Vec<FinishedStep>, RefusalCode> {
    let mut statement = err(db.prepare("SELECT s.seq,COALESCE(s.thought,0),c.kind,c.files,c.unread,c.web,c.begun,c.ended,c.refused OR (c.kind='run' AND substr(c.outcome,1,length(?2))<>?2) FROM steps s LEFT JOIN calls c ON c.work_id=s.work_id AND c.step=s.seq AND c.begun IS NOT NULL AND c.ended IS NOT NULL AND c.tool NOT IN (SELECT value FROM json_each(?3)) WHERE s.work_id=?1 ORDER BY s.seq,c.ordinal"))?;
    let mut rows = err(statement.query([work, RAN_WELL, &own_tools()]))?;
    // Each with all its files.
    let mut steps: Vec<(FinishedStep, Vec<String>)> = Vec::new();
    let (mut seq, mut millis, mut until) = (0, 0, 0);
    while let Some(row) = err(rows.next())? {
        // The time of a step without such a call goes to the next one.
        let of: i64 = err(row.get(0))?;
        if of != seq {
            seq = of;
            millis += err(row.get::<_, i64>(1))?;
        }
        let kind: Option<String> = err(row.get(2))?;
        let Some(kind) = kind.as_deref().and_then(activity) else {
            continue;
        };
        let (begun, ended): (i64, i64) = (err(row.get(6))?, err(row.get(7))?);
        millis += (ended - begun.max(until)).max(0);
        until = until.max(ended);
        let web = web_of(err(row.get(5))?);
        let failed = err(row.get::<_, bool>(8))? || web.failed;
        let files = names(&err(row.get::<_, String>(3))?);
        let unread = names(&err(row.get::<_, String>(4))?);
        // Of the files of one call, some may have opened.
        let mut parts = Vec::new();
        if unread.is_empty() || !files.is_empty() {
            parts.push((files, failed));
        }
        if !unread.is_empty() {
            parts.push((unread, true));
        }
        for (files, failed) in parts {
            let web = web.clone();
            let millis = std::mem::take(&mut millis) as u64;
            match steps.last_mut() {
                // Every question that was looked into is told of.
                Some((last, all))
                    if last.what.kind == kind
                        && last.failed == failed
                        && (last.what.role, &last.what.by) == (web.role, &web.by)
                        && !last.what.research
                        && web.question.is_none() =>
                {
                    for file in files {
                        add(all, file);
                    }
                    let (words, site) = (last.what.words.take(), last.what.site.take());
                    last.what = doing(kind, all, web);
                    last.what.words = words.or(last.what.words.take());
                    last.what.site = site.or(last.what.site.take());
                    last.millis += millis;
                }
                _ => {
                    let what = doing(kind, &files, web);
                    let step = FinishedStep {
                        what,
                        millis,
                        failed,
                    };
                    steps.push((step, files));
                }
            }
        }
    }
    Ok(steps.into_iter().map(|(step, _)| step).collect())
}

/// The turns of a chat as they were last read. While an answer is written they
/// are asked for five times a second, and nothing in the store moves.
pub(super) struct LastRead {
    channel: String,
    /// How often the store was changed by this program, and a number that moves
    /// when another one changes it.
    at: (u64, i64),
    turns: Vec<Turn>,
}

impl Store {
    /// With the authority that a request about them has to name.
    pub(crate) fn turns(
        &self,
        session: &Session,
        channel: &str,
    ) -> Result<(String, Vec<Turn>), RefusalCode> {
        let db = self.db()?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        if !session.grants.iter().any(|grant| grant == channel) {
            return Err(RefusalCode::Unavailable);
        }
        let others = err(db.query_row("PRAGMA data_version", [], |r| r.get(0)))?;
        let at = (db.total_changes(), others);
        let mut last = self
            .last_read
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        if let Some(last) = &*last
            && last.channel == channel
            && last.at == at
        {
            return Ok((authority, last.turns.clone()));
        }
        type Row = (
            String,
            String,
            Option<String>,
            Option<String>,
            Option<i64>,
            Option<String>,
            Option<i64>,
            Option<i64>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let mut statement = err(db.prepare("SELECT m.id,m.parts,w.id,w.state,w.revision,CASE WHEN w.billing_unknown=1 AND w.trouble='no_credit' THEN 'billing_unknown' ELSE w.trouble END,w.go_on_at,w.taken,w.stopped_writing,m.clock,CASE WHEN w.state='pending' THEN w.waits_for END FROM messages m LEFT JOIN work w ON w.message_id=m.id WHERE m.channel_id=?1 ORDER BY m.seq"))?;
        let rows: Vec<Row> = err(err(statement.query_map([channel], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
                r.get(10)?,
            ))
        }))?
        .collect())?;
        let mut turns = Vec::new();
        // What the requests before found or read on the internet.
        let mut earlier: Vec<Source> = Vec::new();
        for (
            message_id,
            parts,
            work_id,
            state,
            revision,
            code,
            go_on_at,
            taken,
            stopped_writing,
            clock,
            waits_for,
        ) in rows
        {
            let mut turn = Turn {
                message_id,
                clock: clock.as_deref().map(clock_view).transpose()?,
                parts: serde_json::from_str(&parts).map_err(|_| RefusalCode::StorageUnavailable)?,
                work: None,
                reply: None,
            };
            if let (Some(work_id), Some(state), Some(revision)) = (work_id, state, revision) {
                let state = WorkState::parse(&state).ok_or(RefusalCode::StorageUnavailable)?;
                let sent = sent(&db, &work_id)?;
                let doing = if state == WorkState::Running {
                    err(db.query_row("SELECT kind,files,web FROM calls WHERE work_id=?1 AND kind<>'send' AND begun IS NOT NULL AND ended IS NULL ORDER BY step DESC,ordinal LIMIT 1", [&work_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))).optional())?
                        .and_then(|(kind, files, web)| {
                            Some(doing(activity(&kind)?, &names(&files), web_of(web)))
                        })
                        .map(|mut doing| {
                            if doing.research {
                                doing.count = side_by_side(&db, &work_id)?;
                            }
                            Ok(doing)
                        })
                        .transpose()?
                } else {
                    None
                };
                let since = if state == WorkState::Running {
                    err(db.query_row(SINCE, [&work_id], |r| r.get::<_, Option<i64>>(0)))?
                        .map(|at| UnixMillis(at as u64))
                } else {
                    None
                };
                if state == WorkState::Finished {
                    let text = answer_of(&db, &work_id)?;
                    let left_out: Option<String> = err(db.query_row("SELECT say FROM steps WHERE work_id=?1 AND speaker='sandy' AND keep=?2", [work_id.as_str(), LEFT_OUT], |r| r.get(0)).optional())?;
                    let words_missing = err(db.query_row("SELECT EXISTS(SELECT 1 FROM steps WHERE work_id=?1 AND speaker='sandy' AND keep=?2)", [work_id.as_str(), NO_CLOSING], |r| r.get(0)))?;
                    let files = files_of(&db, &work_id)?;
                    let text: String = text.unwrap_or_default();
                    turn.reply = Some(ChatReply {
                        review: review::outcome(&db, &work_id)?,
                        web: web_view(&db, &work_id, &sent, &earlier, &text)?,
                        text,
                        did: did(&db, &work_id, &files)?,
                        files,
                        skills: used(&db, &work_id)?,
                        left_out: left_out
                            .iter()
                            .flat_map(|names| names.lines())
                            .map(String::from)
                            .collect(),
                        words_missing,
                    });
                }
                earlier.extend(sent.iter().flat_map(sources).map(|source| Source {
                    opened: false,
                    ..source
                }));
                let questions = if state == WorkState::NeedsPermission {
                    open_questions(&db, &work_id)?
                } else {
                    Vec::new()
                };
                let steps = if state == WorkState::Finished {
                    Vec::new()
                } else {
                    finished(&db, &work_id)?
                };
                turn.work = Some(WorkView {
                    guest: guest::is_guest(&db, &work_id)?,
                    waits_for,
                    work_id,
                    // Not from the first time: waiting for a yes, a connection or
                    // tomorrow is no work.
                    began: taken.map(|at| UnixMillis(at as u64)),
                    steps,
                    state,
                    revision: revision.to_string(),
                    doing,
                    // The workspace adds what is written now, which no store has.
                    writing: stopped_writing,
                    since,
                    trouble: code.and_then(|code| trouble(&code, go_on_at)),
                    go_on_at: go_on_at.map(|at| UnixMillis(at as u64)),
                    questions,
                });
            }
            turns.push(turn);
        }
        *last = Some(LastRead {
            channel: channel.into(),
            at,
            turns: turns.clone(),
        });
        Ok((authority, turns))
    }
    /// Where the bytes of a handed file lie.
    pub(crate) fn file(
        &self,
        session: &Session,
        id: &str,
        version: Option<&str>,
    ) -> Result<Artifact, RefusalCode> {
        let db = self.db()?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        if let Some(version) = version {
            let row: Option<(String, i64)> = err(db.query_row("SELECT i.digest,i.size FROM inputs i WHERE i.actor=?1 AND i.item_id=?2 AND i.version=?3 AND EXISTS(SELECT 1 FROM messages m, json_each(m.parts) p WHERE m.actor=i.actor AND m.channel_id IN (SELECT value FROM json_each(?4)) AND json_extract(p.value,'$.kind')='attachment' AND json_extract(p.value,'$.itemId')=i.item_id AND json_extract(p.value,'$.version')=i.version AND json_extract(p.value,'$.digest')='sha256:'||i.digest)", params![session.actor,id,version,serde_json::to_string(&session.grants).map_err(|_| RefusalCode::StorageUnavailable)?], |r| Ok((r.get(0)?,r.get(1)?))).optional())?;
            let (digest, size) = row.ok_or(RefusalCode::Unavailable)?;
            return Ok(Artifact {
                digest,
                size: size as u64,
            });
        }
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
