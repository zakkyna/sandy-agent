use super::*;
use crate::store::attempts::{MenuJob, changes_in, reads_dependencies, recheck};
use sandy_core::ports::Operation;
use sandy_core::protocol::ReferenceTarget;
use sandy_core::work::card::Row;
use sandy_core::work::decisions::DecisionValue;
use serde_json::Value;

/// Sandy's answers to the messages of a channel, in the order it gave them.
pub(super) fn replies(db: &Connection, channel: &str) -> Result<Vec<Value>, RefusalCode> {
    let mut stmt = db.prepare("SELECT r.message_id,r.body FROM replies r JOIN messages m ON m.id=r.message_id WHERE m.channel_id=?1 ORDER BY r.rowid").map_err(|_| RefusalCode::StorageUnavailable)?;
    let rows = stmt
        .query_map([channel], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    rows.map(|row| {
        let (message, body) = row.map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut reply: Value =
            serde_json::from_str(&body).map_err(|_| RefusalCode::StorageUnavailable)?;
        reply["messageId"] = message.into();
        Ok(reply)
    })
    .collect()
}

/// A file that arrived for a message.
pub(crate) struct Attached {
    pub name: String,
    pub size: u64,
    pub digest: String,
}

/// A message that nothing has been made of yet.
pub(crate) struct Unread {
    pub message: String,
    pub text: String,
    pub output_language: Option<String>,
    pub files: Vec<Attached>,
    pub channel: String,
    pub reply_to: Option<String>,
    /// The result the message refers to.
    pub result: Option<String>,
    /// The work it was queued to follow.
    pub follows: Option<String>,
}

/// A list of a channel, as a sentence about it needs it.
pub(crate) struct StoredList {
    pub work: String,
    /// Moves with every direction and control.
    pub token: String,
    pub stopped: bool,
    pub asking: bool,
    pub messages: Vec<String>,
    pub source_id: String,
    /// Result id, version and title of the list the person has now.
    pub result: Option<(String, String, String)>,
    pub name: String,
    /// The list is added up, with a total under it.
    pub with_total: bool,
    /// The rows of that version, once nothing is left to do on the list.
    pub finished: Option<Vec<Row>>,
}

impl Store {
    pub(crate) fn channels(&self) -> Result<Vec<String>, RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut stmt = db
            .prepare("SELECT id FROM channels ORDER BY id")
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        stmt.query_map([], |r| r.get(0))
            .map_err(|_| RefusalCode::StorageUnavailable)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| RefusalCode::StorageUnavailable)
    }
    /// Messages ready to be read, oldest first: every file has arrived and they
    /// are not waiting behind other work.
    pub(crate) fn unread(&self, session: &Session) -> Result<Vec<Unread>, RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        let rows = {
            let mut stmt = db.prepare("SELECT m.id,m.channel_id,m.actor,COALESCE(s.parts,json_extract(m.body,'$.parts')),json_extract(m.body,'$.outputLanguage'),m.reply_to,q.work_id FROM messages m LEFT JOIN queued_messages q ON q.message_id=m.id LEFT JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision LEFT JOIN work w ON w.id=q.claimed_work_id WHERE m.interpreted=0 AND (q.id IS NULL OR (q.state='claimed' AND w.state='pending')) ORDER BY m.rowid").map_err(|_| RefusalCode::StorageUnavailable)?;
            stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                ))
            })
            .map_err(|_| RefusalCode::StorageUnavailable)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| RefusalCode::StorageUnavailable)?
        };
        let mut unread = Vec::new();
        for (message, channel, actor, body, output_language, reply_to, follows) in rows {
            if !session.grants.contains(&channel) || queue::missing(&db, &message, &body)? {
                continue;
            }
            let parts: Vec<MessagePart> =
                serde_json::from_str(&body).map_err(|_| RefusalCode::StorageUnavailable)?;
            let mut text = Vec::new();
            let mut files = Vec::new();
            let mut result = None;
            for part in parts {
                match part {
                    MessagePart::Text { text: run, .. } => text.push(run),
                    MessagePart::Attachment {
                        item_id, version, ..
                    } => files.extend(
                        db.query_row(
                            "SELECT name,size,digest FROM inputs WHERE actor=?1 AND item_id=?2 AND version=?3",
                            params![actor, item_id, version],
                            |r| {
                                Ok(Attached {
                                    name: r.get(0)?,
                                    size: r.get::<_, i64>(1)? as u64,
                                    digest: r.get(2)?,
                                })
                            },
                        )
                        .optional()
                        .map_err(|_| RefusalCode::StorageUnavailable)?,
                    ),
                    MessagePart::Reference { target, id, .. } => {
                        if target == ReferenceTarget::Result {
                            result.get_or_insert(id);
                        }
                    }
                }
            }
            unread.push(Unread {
                message,
                text: text.join(" "),
                output_language,
                files,
                channel,
                reply_to,
                result,
                follows,
            });
        }
        Ok(unread)
    }
    /// The files of the last message before this one, in its chat, that had any.
    pub(crate) fn last_files(&self, message: &str) -> Result<Vec<Attached>, RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut stmt = db.prepare("WITH sent AS (SELECT m.rowid AS at,i.name,i.size,i.digest,p.key FROM messages own JOIN messages m ON m.channel_id=own.channel_id AND m.actor=own.actor AND m.rowid<own.rowid, json_each(json_extract(m.body,'$.parts')) p JOIN inputs i ON i.actor=m.actor AND i.item_id=json_extract(p.value,'$.itemId') AND i.version=json_extract(p.value,'$.version') WHERE own.id=?1 AND json_extract(p.value,'$.kind')='attachment') SELECT name,size,digest FROM sent WHERE at=(SELECT max(at) FROM sent) ORDER BY key").map_err(|_| RefusalCode::StorageUnavailable)?;
        stmt.query_map([message], |r| {
            Ok(Attached {
                name: r.get(0)?,
                size: r.get::<_, i64>(1)? as u64,
                digest: r.get(2)?,
            })
        })
        .map_err(|_| RefusalCode::StorageUnavailable)?
        .collect::<rusqlite::Result<_>>()
        .map_err(|_| RefusalCode::StorageUnavailable)
    }
    /// The lists of a channel, the one whose file was sent last first.
    pub(crate) fn lists(
        &self,
        session: &Session,
        channel: &str,
    ) -> Result<Vec<StoredList>, RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        type Row = (
            String,
            String,
            String,
            String,
            String,
            bool,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            String,
        );
        let rows: Vec<Row> = {
            let mut stmt = db.prepare("SELECT w.id,w.token,w.state,w.message_id,i.reference,EXISTS(SELECT 1 FROM clarifications q WHERE q.work_id=w.id AND q.answered=0),r.id,r.version,json_extract(r.facts,'$.title'),json_extract(r.facts,'$.rows'),j.operation FROM work w JOIN work_jobs j ON j.work_id=w.id JOIN work_inputs i ON i.work_id=w.id AND i.kind='source' AND i.purpose='basis' LEFT JOIN current_results c ON c.work_id=w.id LEFT JOIN results r ON r.id=c.result_id AND r.version=c.result_version WHERE w.channel_id=?1 ORDER BY w.rowid DESC").map_err(|_| RefusalCode::StorageUnavailable)?;
            stmt.query_map([channel], |r| {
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
            })
            .map_err(|_| RefusalCode::StorageUnavailable)?
            .collect::<rusqlite::Result<_>>()
            .map_err(|_| RefusalCode::StorageUnavailable)?
        };
        let mut lists = Vec::new();
        for (work, token, state, message, source_id, asking, id, version, title, now, operation) in
            rows
        {
            let mut messages = vec![message.clone()];
            let mut stmt = db.prepare("SELECT json_extract(body,'$.messageId') FROM directions WHERE work_id=?1 AND json_extract(body,'$.messageId') IS NOT NULL").map_err(|_| RefusalCode::StorageUnavailable)?;
            for named in stmt
                .query_map([&work], |r| r.get(0))
                .map_err(|_| RefusalCode::StorageUnavailable)?
            {
                messages.push(named.map_err(|_| RefusalCode::StorageUnavailable)?);
            }
            let digest = source_id.rsplit('_').next().unwrap_or_default();
            let name = attached_name(&db, &message, digest)?.unwrap_or_default();
            let result = match (id, version) {
                (Some(id), Some(version)) if reads_dependencies(&db, session, &work)? => {
                    Some((id, version, title.unwrap_or_default()))
                }
                _ => None,
            };
            let finished = now
                .filter(|_| state == "finished" && result.is_some())
                .and_then(|now| serde_json::from_str(&now).ok());
            lists.push(StoredList {
                finished,
                with_total: Operation::parse(&operation) == Some(Operation::ListTotalPdf),
                stopped: state == "stopped",
                work,
                token,
                asking,
                messages,
                source_id,
                result,
                name,
            });
        }
        Ok(lists)
    }
    /// Marks the message read and gives its sentence to the list, unless the
    /// list moved since `token` was read. Returns whether it did.
    pub(crate) fn correct(
        &self,
        session: &Session,
        message: &Unread,
        (work, token): (&str, &str),
        change: &str,
    ) -> Result<bool, RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        decisions::permitted(
            session,
            &ReadTx(&tx)
                .authority()
                .map_err(|_| RefusalCode::StorageUnavailable)?,
        )?;
        self.attach_work_in(&tx, &message.message, Interpretation::None, change, &[])?;
        let now: String = tx
            .query_row("SELECT token FROM work WHERE id=?1", [work], |r| r.get(0))
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        if now != token {
            return Ok(false);
        }
        // A follow-up moving its own target on does not hold the ones behind it.
        let behind: Vec<String> = if message.follows.as_deref() == Some(work) {
            let mut stmt = tx.prepare("SELECT q.id FROM queued_messages q JOIN work w ON w.id=q.work_id WHERE q.work_id=?1 AND q.state='waiting' AND q.target_revision=w.revision").map_err(|_| RefusalCode::StorageUnavailable)?;
            stmt.query_map([work], |r| r.get(0))
                .map_err(|_| RefusalCode::StorageUnavailable)?
                .collect::<rusqlite::Result<_>>()
                .map_err(|_| RefusalCode::StorageUnavailable)?
        } else {
            Vec::new()
        };
        let direction = DecisionValue::TextChoice {
            text: message.text.clone(),
        };
        decisions::advance_work(&tx, work, change, &direction, Some(&message.message))?;
        for entry in behind {
            write(
                &tx,
                "UPDATE queued_messages SET state='waiting',target_revision=?2 WHERE id=?1",
                params![entry, change],
            )?;
        }
        let touched = recheck(&tx, None)?;
        changes_in(&tx, &touched, change)?;
        self.hook("before_reading_commit");
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)?;
        Ok(true)
    }
    /// Marks the message read and stores the one answer to it.
    pub(crate) fn say(
        &self,
        message: &str,
        body: &Value,
        change: &str,
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        self.attach_work_in(&tx, message, Interpretation::None, change, &[])?;
        write(
            &tx,
            "INSERT INTO replies(message_id,body,created) VALUES(?1,?2,?3)",
            params![message, body.to_string(), now.0 as i64],
        )?;
        self.hook("before_reading_commit");
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)
    }
    /// Marks the message read and creates its work and job in one step, so a
    /// stopped host never leaves work without a job.
    pub(crate) fn begin_list(
        &self,
        session: &Session,
        message: &str,
        (job, operation): (&MenuJob, Operation),
        ids: (String, String, String),
    ) -> Result<(), RefusalCode> {
        let (work, question, change) = ids;
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let works = self.attach_work_in(
            &tx,
            message,
            Interpretation::Outcomes(vec![None]),
            &change,
            &[(work, question)],
        )?;
        for work in works {
            self.add_job_in(&tx, session, &work, job, operation)?;
        }
        self.hook("before_reading_commit");
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)
    }
}
