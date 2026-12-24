use super::*;
use sandy_core::ports::Artifact;
use sandy_core::work::menu::{Approved, Proposal};
use sandy_core::work::state::WorkState;
use std::collections::{BTreeMap, BTreeSet};

pub const SLOTS: u32 = 2;
pub const INTERACTIVE_TURNS: u32 = 3;

fn background_turn(recent: &[String], background: u32) -> bool {
    background < SLOTS - 1
        && recent.len() == INTERACTIVE_TURNS as usize
        && recent.iter().all(|lane| lane == "interactive")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Interactive,
    Background,
}
impl Lane {
    fn as_str(self) -> &'static str {
        match self {
            Self::Interactive => "interactive",
            Self::Background => "background",
        }
    }
}
pub struct MenuJob {
    pub source_id: String,
    pub title: String,
    pub language: String,
    pub lane: Lane,
}
pub(crate) struct Leased {
    pub work_id: String,
    pub attempt_id: String,
    pub generation: u64,
    pub deadline: UnixMillis,
    pub revision: String,
    pub title: String,
    pub language: String,
    pub source_id: String,
    pub digest: String,
    pub instructions: Vec<Approved>,
    pub saved: Option<(Proposal, Artifact)>,
}
type GuardRow = (String, String, String, String, i64, i64, String, String);
type SavedRow = (String, i64, Option<String>, Option<String>, Option<i64>);
pub(crate) struct Acceptance<'a> {
    pub checks: Vec<Check>,
    pub passed: bool,
    pub source: Option<&'a str>,
    pub artifact: &'a Artifact,
    pub files: &'a crate::files::artifacts::Files,
    pub change: &'a str,
    pub new_result: &'a str,
}
fn err<T>(r: rusqlite::Result<T>) -> Result<T, RefusalCode> {
    r.map_err(|_| RefusalCode::StorageUnavailable)
}
fn authorize(tx: &Connection, store: &Store, session: &Session) -> Result<(), RefusalCode> {
    queue::active(tx, store)?;
    let authority = ReadTx(tx)
        .authority()
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    submit_message::authorize(session, &authority)
}
fn changes(tx: &Transaction<'_>, channel: &str, change: &str) -> Result<(), RefusalCode> {
    changes_from(tx, channel, change, &mut 0)
}
fn changes_from(
    tx: &Transaction<'_>,
    channel: &str,
    change: &str,
    index: &mut usize,
) -> Result<(), RefusalCode> {
    let channels: BTreeSet<_> = [channel, "general"].into_iter().collect();
    for channel in channels.iter() {
        write(
            tx,
            "INSERT INTO changes(change_id,channel_id) VALUES(?1,?2)",
            params![format!("{change}_c{index}"), channel],
        )?;
        *index += 1;
    }
    Ok(())
}
fn observed(tx: &Transaction<'_>, source: &str, digest: Option<&str>) -> Result<(), RefusalCode> {
    err(tx.execute("INSERT INTO source_state(source_id,digest) VALUES(?1,?2) ON CONFLICT(source_id) DO UPDATE SET digest=excluded.digest WHERE source_state.digest IS NOT excluded.digest", params![source,digest]))?;
    Ok(())
}
fn guard(
    tx: &Transaction<'_>,
    session: &Session,
    id: &str,
    generation: u64,
    now: UnixMillis,
) -> Result<(String, String, String, String), RefusalCode> {
    let row: Option<GuardRow> = err(tx.query_row("SELECT a.work_id,w.channel_id,w.message_id,a.direction_revision,a.generation,a.lease_expires,a.state,w.state FROM attempts a JOIN work w ON w.id=a.work_id WHERE a.id=?1", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?))).optional())?;
    let (work, channel, message, revision, generation_value, expires, state, work_state) =
        row.ok_or(RefusalCode::Unavailable)?;
    if !session.grants.contains(&channel) {
        return Err(RefusalCode::Unavailable);
    }
    let current: String = err(tx.query_row(
        "SELECT revision FROM work WHERE id=?1",
        [&work],
        |r| r.get(0),
    ))?;
    let lease = sandy_core::use_cases::accept_result::Lease {
        leased: state == "leased",
        generation: generation_value as u64,
        expires: UnixMillis(expires as u64),
        direction_revision: &revision,
    };
    if !sandy_core::use_cases::accept_result::may_report(
        &lease,
        generation,
        WorkState::parse(&work_state).unwrap_or(WorkState::NeedsReview),
        &current,
        now,
    ) {
        return Err(RefusalCode::Conflict);
    }
    Ok((work, channel, message, revision))
}
impl Store {
    pub(crate) fn add_menu_job(
        &self,
        session: &Session,
        work: &str,
        job: &MenuJob,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        let row: Option<(String, String)> = err(tx
            .query_row(
                "SELECT channel_id,state FROM work WHERE id=?1",
                [work],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let (channel, state) = row.ok_or(RefusalCode::Unavailable)?;
        if !session.grants.contains(&channel) {
            return Err(RefusalCode::Unavailable);
        }
        let exists: bool = err(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM work_jobs WHERE work_id=?1)",
            [work],
            |r| r.get(0),
        ))?;
        if exists || !matches!(state.as_str(), "pending" | "changed") {
            return Err(RefusalCode::Conflict);
        }
        write(
            &tx,
            "INSERT INTO work_jobs(work_id,operation,title,language,lane) VALUES(?1,'menu_pdf',?2,?3,?4)",
            params![work, job.title, job.language, job.lane.as_str()],
        )?;
        write(
            &tx,
            "INSERT INTO work_inputs VALUES(?1,'source',?2,'basis')",
            params![work, job.source_id],
        )?;
        err(tx.commit())?;
        Ok(())
    }
    pub(crate) fn watched_sources(&self, session: &Session) -> Result<Vec<String>, RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        let mut stmt=err(tx.prepare("SELECT DISTINCT i.reference,w.channel_id FROM work_inputs i JOIN work_jobs j ON j.work_id=i.work_id JOIN work w ON w.id=j.work_id WHERE i.kind='source' ORDER BY i.reference"))?;
        let rows = err(err(
            stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        )?
        .collect::<rusqlite::Result<Vec<_>>>())?;
        Ok(rows
            .into_iter()
            .filter(|(_, c)| session.grants.contains(c))
            .map(|(s, _)| s)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect())
    }
    pub(crate) fn next_lease(
        &self,
        session: &Session,
        seen: &BTreeMap<String, Option<String>>,
        now: UnixMillis,
        attempt_id: &str,
        change: &str,
    ) -> Result<Option<Leased>, RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        let expired = {
            let mut stmt = err(tx.prepare("SELECT a.id,a.work_id,w.channel_id FROM attempts a JOIN work w ON w.id=a.work_id WHERE a.state='leased' AND a.lease_expires<=?1"))?;
            let rows = err(stmt.query_map([now.0 as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            }))?;
            err(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        let mut change_index = 0;
        for (attempt, work, channel) in expired {
            write(
                &tx,
                "UPDATE attempts SET state='expired' WHERE id=?1",
                [&attempt],
            )?;
            write(
                &tx,
                "UPDATE work_jobs SET failures=failures+1 WHERE work_id=?1",
                [&work],
            )?;
            write(
                &tx,
                "UPDATE work SET state=CASE WHEN (SELECT failures FROM work_jobs WHERE work_id=?1)<?2 THEN 'interrupted' ELSE 'needs_review' END,reason='worker_failed' WHERE id=?1 AND state='running'",
                params![work, sandy_core::use_cases::accept_result::MAX_FAILURES],
            )?;
            changes_from(&tx, &channel, change, &mut change_index)?;
        }
        for (source, digest) in seen {
            observed(&tx, source, digest.as_deref())?;
        }
        let leased: u32 = err(tx.query_row(
            "SELECT count(*) FROM attempts WHERE state='leased'",
            [],
            |r| r.get(0),
        ))?;
        let background: u32 = err(tx.query_row(
            "SELECT count(*) FROM attempts WHERE state='leased' AND lane='background'",
            [],
            |r| r.get(0),
        ))?;
        if leased >= SLOTS {
            err(tx.commit())?;
            return Ok(None);
        }
        let mut stmt=err(tx.prepare("SELECT w.id,w.channel_id,w.message_id,w.revision,j.title,j.language,j.lane,i.reference FROM work w JOIN work_jobs j ON j.work_id=w.id JOIN work_inputs i ON i.work_id=w.id AND i.kind='source' AND i.purpose='basis' WHERE w.state IN ('pending','changed','interrupted') ORDER BY CASE j.lane WHEN 'interactive' THEN 0 ELSE 1 END,w.rowid"))?;
        let mut rows = err(err(stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
            ))
        }))?
        .collect::<rusqlite::Result<Vec<_>>>())?;
        drop(stmt);
        let recent = {
            let mut stmt =
                err(tx.prepare("SELECT lane FROM attempts ORDER BY lease_order DESC LIMIT ?1"))?;
            let rows = err(stmt.query_map([INTERACTIVE_TURNS], |r| r.get::<_, String>(0)))?;
            err(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        if background_turn(&recent, background) {
            rows.sort_by_key(|row| row.6 != "background");
        }
        for (work, channel, message, revision, title, language, lane, source) in rows {
            if lane == "background" && background >= SLOTS - 1 {
                continue;
            }
            if !session.grants.contains(&channel) {
                continue;
            }
            let Some(digest) = seen.get(&source) else {
                continue;
            };
            let Some(digest) = digest else {
                write(
                    &tx,
                    "UPDATE work SET state='needs_review',reason='input_hidden' WHERE id=?1",
                    [&work],
                )?;
                changes_from(&tx, &channel, change, &mut change_index)?;
                continue;
            };
            let frozen: Option<String>=err(tx.query_row("SELECT s.parts FROM queued_messages q JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE q.claimed_work_id=?1 AND q.state='claimed'",[&work],|r|r.get(0)).optional())?;
            let parts: Vec<MessagePart> = if let Some(body) = frozen {
                serde_json::from_str(&body).map_err(|_| RefusalCode::StorageUnavailable)?
            } else {
                let mut stmt = err(tx.prepare(
                    "SELECT body FROM message_parts WHERE message_id=?1 ORDER BY ordinal",
                ))?;
                let bodies = err(err(stmt.query_map([&message], |r| r.get::<_, String>(0)))?
                    .collect::<rusqlite::Result<Vec<_>>>())?;
                bodies
                    .into_iter()
                    .map(|b| serde_json::from_str(&b).map_err(|_| RefusalCode::StorageUnavailable))
                    .collect::<Result<_, _>>()?
            };
            let text = parts
                .into_iter()
                .filter_map(|p| {
                    if let MessagePart::Text { text, .. } = p {
                        Some(text)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            let mut entries = vec![(message.clone(), text)];
            let mut stmt = err(
                tx.prepare("SELECT revision,body FROM directions WHERE work_id=?1 ORDER BY rowid")
            )?;
            let directions = err(err(stmt.query_map([&work], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }))?
            .collect::<rusqlite::Result<Vec<_>>>())?;
            drop(stmt);
            for (r, b) in directions {
                let v: serde_json::Value =
                    serde_json::from_str(&b).map_err(|_| RefusalCode::StorageUnavailable)?;
                if v["kind"] == "text_choice"
                    && let Some(t) = v["text"].as_str()
                {
                    entries.push((r, t.into()));
                }
            }
            let current_ref = entries
                .last()
                .map(|x| x.0.clone())
                .ok_or(RefusalCode::StorageUnavailable)?;
            let mut instructions = Vec::new();
            for (reference, text) in &entries {
                let asked: bool=err(tx.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE work_id=?1 AND instruction_ref=?2 AND state='asked')",params![work,reference],|r|r.get(0)))?;
                if asked && *reference != current_ref {
                    continue;
                }
                let first: Option<String>=err(tx.query_row("SELECT i.revision FROM attempts a JOIN attempt_inputs i ON i.attempt_id=a.id AND i.kind='source' WHERE a.work_id=?1 AND a.instruction_ref=?2 ORDER BY a.rowid LIMIT 1",params![work,reference],|r|r.get(0)).optional())?;
                instructions.push(Approved {
                    instruction: text.clone(),
                    same_source: first.as_ref().is_none_or(|d| d == digest),
                });
            }
            let reusable: Option<SavedRow>=err(tx.query_row("SELECT a.id,a.generation,a.proposal,a.artifact_digest,a.artifact_size FROM attempts a JOIN attempt_inputs i ON i.attempt_id=a.id AND i.kind='source' WHERE a.work_id=?1 AND a.state='released' AND a.direction_revision=?2 AND i.revision=?3",params![work,revision,digest],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional())?;
            err(tx.execute("UPDATE attempts SET state='superseded' WHERE work_id=?1 AND state='released' AND id!=?2",params![work,reusable.as_ref().map(|x|x.0.as_str()).unwrap_or("")]))?;
            let deadline = now.0.saturating_add(crate::run_work::LEASE_MS);
            let order: i64 = err(tx.query_row(
                "SELECT COALESCE(MAX(lease_order),0)+1 FROM attempts",
                [],
                |r| r.get(0),
            ))?;
            let (id, generation, saved) = if let Some((id, g, p, d, z)) = reusable {
                write(
                    &tx,
                    "UPDATE attempts SET state='leased',generation=generation+1,lease_order=?2,lease_expires=?3,lane=?4 WHERE id=?1",
                    params![id, order, deadline as i64, lane],
                )?;
                let saved = match (p, d, z) {
                    (Some(p), Some(d), Some(z)) => Some((
                        serde_json::from_str(&p).map_err(|_| RefusalCode::StorageUnavailable)?,
                        Artifact {
                            digest: d,
                            size: z as u64,
                        },
                    )),
                    _ => None,
                };
                (id, (g + 1) as u64, saved)
            } else {
                write(
                    &tx,
                    "INSERT INTO attempts(id,work_id,direction_revision,instruction_ref,lane,generation,lease_order,lease_expires,state) VALUES(?1,?2,?3,?4,?5,1,?6,?7,'leased')",
                    params![
                        attempt_id,
                        work,
                        revision,
                        current_ref,
                        lane,
                        order,
                        deadline as i64
                    ],
                )?;
                write(
                    &tx,
                    "INSERT INTO attempt_inputs VALUES(?1,'source',?2,'basis',?3)",
                    params![attempt_id, source, digest],
                )?;
                (attempt_id.to_string(), 1, None)
            };
            write(
                &tx,
                "UPDATE work SET state='running',reason=NULL WHERE id=?1",
                [&work],
            )?;
            changes_from(&tx, &channel, change, &mut change_index)?;
            let lease = Leased {
                work_id: work,
                attempt_id: id,
                generation,
                deadline: UnixMillis(deadline),
                revision,
                title,
                language,
                source_id: source,
                digest: digest.clone(),
                instructions,
                saved,
            };
            err(tx.commit())?;
            return Ok(Some(lease));
        }
        err(tx.commit())?;
        Ok(None)
    }
    pub(crate) fn save_candidate(
        &self,
        session: &Session,
        lease: &Leased,
        now: UnixMillis,
        proposal: &Proposal,
        artifact: &Artifact,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        guard(&tx, session, &lease.attempt_id, lease.generation, now)?;
        write(
            &tx,
            "UPDATE attempts SET proposal=?2,artifact_digest=?3,artifact_size=?4 WHERE id=?1",
            params![
                lease.attempt_id,
                serde_json::to_string(proposal).map_err(|_| RefusalCode::StorageUnavailable)?,
                artifact.digest,
                artifact.size as i64
            ],
        )?;
        err(tx.commit())?;
        Ok(())
    }
    pub(crate) fn ask(
        &self,
        session: &Session,
        lease: &Leased,
        now: UnixMillis,
        detail: &serde_json::Value,
        question: &str,
        change: &str,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        let (work, channel, _, _) = guard(&tx, session, &lease.attempt_id, lease.generation, now)?;
        write(
            &tx,
            "UPDATE attempts SET state='asked' WHERE id=?1",
            [&lease.attempt_id],
        )?;
        write(
            &tx,
            "UPDATE work SET state='waiting',reason=NULL WHERE id=?1",
            [&work],
        )?;
        let code = detail["code"].as_str().ok_or(RefusalCode::InvalidRequest)?;
        write(
            &tx,
            "INSERT INTO clarifications(id,work_id,body,detail) VALUES(?1,?2,?3,?4)",
            params![question, work, code, detail.to_string()],
        )?;
        changes(&tx, &channel, change)?;
        err(tx.commit())?;
        Ok(())
    }
    pub(crate) fn fail(
        &self,
        session: &Session,
        lease: &Leased,
        now: UnixMillis,
        change: &str,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        let (work, channel, _, _) = guard(&tx, session, &lease.attempt_id, lease.generation, now)?;
        write(
            &tx,
            "UPDATE attempts SET state='failed' WHERE id=?1",
            [&lease.attempt_id],
        )?;
        write(
            &tx,
            "UPDATE work_jobs SET failures=failures+1 WHERE work_id=?1",
            [&work],
        )?;
        write(
            &tx,
            "UPDATE work SET state=CASE WHEN (SELECT failures FROM work_jobs WHERE work_id=?1)<?2 THEN 'interrupted' ELSE 'needs_review' END,reason='worker_failed' WHERE id=?1",
            params![work, sandy_core::use_cases::accept_result::MAX_FAILURES],
        )?;
        changes(&tx, &channel, change)?;
        err(tx.commit())?;
        Ok(())
    }
    pub(crate) fn accept(
        &self,
        session: &Session,
        lease: &Leased,
        now: UnixMillis,
        acceptance: Acceptance<'_>,
    ) -> Result<bool, RefusalCode> {
        let Acceptance {
            checks,
            passed,
            source,
            artifact,
            files,
            change,
            new_result,
        } = acceptance;
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        observed(&tx, &lease.source_id, source)?;
        let (work, _channel, message, revision) =
            guard(&tx, session, &lease.attempt_id, lease.generation, now)?;
        let accepted = source == Some(lease.digest.as_str()) && passed;
        let latest: Option<String> = err(tx
            .query_row(
                "SELECT id FROM results WHERE work_id=?1 ORDER BY rowid DESC LIMIT 1",
                [&work],
                |r| r.get(0),
            )
            .optional())?;
        let result_id = latest.unwrap_or_else(|| new_result.to_string());
        let version: i64 = err(tx.query_row(
            "SELECT count(*)+1 FROM results WHERE id=?1",
            [&result_id],
            |r| r.get(0),
        ))?;
        let current: Option<String> = err(tx
            .query_row(
                "SELECT result_version FROM current_results WHERE work_id=?1",
                [&work],
                |r| r.get(0),
            )
            .optional())?;
        let result = PublishResult {
            result_id,
            version: version.to_string(),
            outcome_id: work.clone(),
            message_id: message,
            expected_current: current,
            direction_revision: revision,
            source_id: lease.source_id.clone(),
            source_version: lease.digest[..16].into(),
            source_digest: lease.digest.clone(),
            language: lease.language.clone(),
            media_type: "application/pdf".into(),
            purpose: sandy_core::work::menu::MENU_PURPOSE.into(),
            checks,
            verdict: if accepted {
                Verdict::Checked
            } else {
                Verdict::Incomplete
            },
            bytes: Vec::new(),
        };
        self.publish_in(
            &tx,
            session,
            &result,
            artifact,
            files,
            (change, Some(&lease.attempt_id)),
        )?;
        if accepted {
            write(
                &tx,
                "UPDATE attempts SET state='accepted' WHERE id=?1",
                [&lease.attempt_id],
            )?;
            write(
                &tx,
                "UPDATE work SET state='finished',reason=NULL WHERE id=?1",
                [&work],
            )?;
            write(
                &tx,
                "UPDATE work_jobs SET failures=0 WHERE work_id=?1",
                [&work],
            )?;
            err(tx.execute("DELETE FROM pending_work WHERE work_id=?1", [&work]))?;
        } else {
            write(
                &tx,
                "UPDATE attempts SET state='rejected' WHERE id=?1",
                [&lease.attempt_id],
            )?;
            write(
                &tx,
                "UPDATE work_jobs SET failures=failures+1 WHERE work_id=?1",
                [&work],
            )?;
            let reason = if source.is_none() {
                "input_hidden"
            } else if source != Some(lease.digest.as_str()) {
                "input_changed"
            } else {
                "checks_failed"
            };
            write(
                &tx,
                "UPDATE work SET state=CASE WHEN ?2='input_hidden' OR (SELECT failures FROM work_jobs WHERE work_id=?1)>=?3 THEN 'needs_review' ELSE 'changed' END,reason=?2 WHERE id=?1",
                params![
                    work,
                    reason,
                    sandy_core::use_cases::accept_result::MAX_FAILURES
                ],
            )?;
        }
        self.hook("before_publish_commit");
        err(tx.commit())?;
        self.hook("after_commit_before_reply");
        Ok(accepted)
    }
    pub(crate) fn lease_is_live(&self, id: &str, generation: u64, now: UnixMillis) -> bool {
        let Ok(mut db) = self.db.lock() else {
            return false;
        };
        let Ok(tx) = db.transaction_with_behavior(TransactionBehavior::Immediate) else {
            return false;
        };
        if queue::active(&tx, self).is_err() {
            return false;
        }
        let session = Session::owner();
        let channel: Option<String> = tx
            .query_row(
                "SELECT w.channel_id FROM attempts a JOIN work w ON w.id=a.work_id WHERE a.id=?1",
                [id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        let Some(channel) = channel else { return false };
        let mut session = session;
        session.grants.push(channel);
        guard(&tx, &session, id, generation, now).is_ok()
    }
}

impl Store {
    pub(crate) fn control_work(
        &self,
        session: &Session,
        request: &sandy_core::protocol_control::ControlWork,
        change: std::io::Result<String>,
        now: UnixMillis,
    ) -> Result<Receipt, RefusalCode> {
        use sandy_core::use_cases::control_work::{Outcome, control_work};
        let fingerprint = Sha256Fingerprint.fingerprint(
            &serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?,
        )?;
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        decisions::authorize_tx(&tx, session, &request.authority_generation, self)?;
        if let Some(receipt) = decisions::replay(&tx, session, &request.command_id, &fingerprint)? {
            return Ok(receipt);
        }
        if !decisions::grants_cover(&tx, session, std::slice::from_ref(&request.work_id))? {
            return Err(RefusalCode::Unavailable);
        }
        let (channel, revision, state): (String, String, String) = err(tx.query_row(
            "SELECT channel_id,revision,state FROM work WHERE id=?1",
            [&request.work_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ))?;
        if revision != request.expected_revision {
            return Err(RefusalCode::Conflict);
        }
        let state = WorkState::parse(&state).ok_or(RefusalCode::StorageUnavailable)?;
        let next = match control_work(state, request.control) {
            Outcome::Unchanged => state,
            Outcome::Paused => {
                err(tx.execute(
                    "UPDATE attempts SET state='released' WHERE work_id=?1 AND state='leased'",
                    [&request.work_id],
                ))?;
                WorkState::Paused
            }
            Outcome::Stopped => {
                err(tx.execute("UPDATE attempts SET state='stopped' WHERE work_id=?1 AND state IN ('leased','released')", [&request.work_id]))?;
                err(tx.execute(
                    "UPDATE pending_work SET state='held' WHERE work_id=?1",
                    [&request.work_id],
                ))?;
                WorkState::Stopped
            }
            Outcome::Resumed => {
                err(tx.execute(
                    "UPDATE work_jobs SET failures=0,lane='interactive' WHERE work_id=?1",
                    [&request.work_id],
                ))?;
                let waiting: bool = err(tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM clarifications WHERE work_id=?1 AND answered=0)",
                    [&request.work_id],
                    |r| r.get(0),
                ))?;
                let claimed: Option<(String,String)> = err(tx.query_row("SELECT q.message_id,s.parts FROM queued_messages q JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE q.claimed_work_id=?1 AND q.state='claimed'", [&request.work_id], |r| Ok((r.get(0)?,r.get(1)?))).optional())?;
                let missing = match claimed {
                    Some((message, parts)) => queue::missing(&tx, &message, &parts)?,
                    None => false,
                };
                let changed: bool = err(tx.query_row("SELECT EXISTS(SELECT 1 FROM pending_work WHERE work_id=?1 AND revision=?2 AND state='queued')", params![request.work_id,revision], |r| r.get(0)))?;
                if waiting {
                    WorkState::Waiting
                } else if missing {
                    WorkState::PendingInputs
                } else if changed {
                    WorkState::Changed
                } else {
                    WorkState::Pending
                }
            }
        };
        if next != state {
            err(tx.execute("UPDATE work SET state=?2,reason=CASE WHEN ?2 IN ('stopped','pending','pending_inputs','waiting','changed') THEN NULL ELSE reason END WHERE id=?1", params![request.work_id,next.as_str()]))?;
        }
        let current: Option<(String, String)> = err(tx
            .query_row(
                "SELECT result_id,result_version FROM current_results WHERE work_id=?1",
                [&request.work_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let mut item = serde_json::json!({"workId":request.work_id,"state":next.as_str()});
        if let Some((id, version)) = current {
            item["result"] = serde_json::json!({"resultId":id,"version":version});
        }
        let change = change.map_err(|_| RefusalCode::StorageUnavailable)?;
        changes(&tx, &channel, &change)?;
        let receipt = decisions::finish(
            &tx,
            session,
            &request.command_id,
            &fingerprint,
            &change,
            (vec![request.work_id.clone()], vec![], vec![item]),
            now,
        )?;
        err(tx.commit())?;
        Ok(receipt)
    }
}
