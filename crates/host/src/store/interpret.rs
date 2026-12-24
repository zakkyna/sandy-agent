use super::*;
use crate::store::attempts::MenuJob;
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
            let mut stmt = db.prepare("SELECT m.id,m.channel_id,m.actor,COALESCE(s.parts,json_extract(m.body,'$.parts')),json_extract(m.body,'$.outputLanguage') FROM messages m LEFT JOIN queued_messages q ON q.message_id=m.id LEFT JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision LEFT JOIN work w ON w.id=q.claimed_work_id WHERE m.interpreted=0 AND (q.id IS NULL OR (q.state='claimed' AND w.state='pending')) ORDER BY m.rowid").map_err(|_| RefusalCode::StorageUnavailable)?;
            stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })
            .map_err(|_| RefusalCode::StorageUnavailable)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| RefusalCode::StorageUnavailable)?
        };
        let mut unread = Vec::new();
        for (message, channel, actor, body, output_language) in rows {
            if !session.grants.contains(&channel) || queue::missing(&db, &message, &body)? {
                continue;
            }
            let parts: Vec<MessagePart> =
                serde_json::from_str(&body).map_err(|_| RefusalCode::StorageUnavailable)?;
            let mut text = Vec::new();
            let mut files = Vec::new();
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
                    MessagePart::Reference { .. } => {}
                }
            }
            unread.push(Unread {
                message,
                text: text.join(" "),
                output_language,
                files,
            });
        }
        Ok(unread)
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
        job: &MenuJob,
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
            self.add_menu_job_in(&tx, session, &work, job)?;
        }
        self.hook("before_reading_commit");
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)
    }
}
