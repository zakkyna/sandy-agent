mod migrate;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use sandy_core::ports::{Fingerprint, Session, StoreTx, UnixMillis};
use sandy_core::protocol::{MessagePart, MessageRef, Receipt, RefusalCode, SubmitMessage, View};
use sandy_core::use_cases::{
    attach_work::{self, Interpretation},
    get_receipt,
    submit_message::{self, Decision},
};
use sha2::{Digest, Sha256};
use std::io;
use std::path::Path;
use std::sync::Mutex;

pub struct Store {
    db: Mutex<Connection>,
    ownership_generation: i64,
    workspace_id: String,
    hook: Box<dyn Fn(&str) + Send + Sync>,
}
struct ReadTx<'a>(&'a Connection);

impl StoreTx for ReadTx<'_> {
    type Error = String;
    fn authority(&self) -> Result<String, String> {
        self.0
            .query_row(
                "SELECT authority_generation FROM workspace WHERE activation='active'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())
    }
    fn receipt(
        &self,
        authority: &str,
        actor: &str,
        command_id: &str,
    ) -> Result<Option<(String, Receipt)>, String> {
        let row: Option<(String,String)> = self.0.query_row("SELECT fingerprint,body FROM receipts WHERE authority_generation=?1 AND actor=?2 AND command_id=?3", params![authority,actor,command_id], |r| Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;
        row.map(|(fingerprint, body)| {
            serde_json::from_str(&body)
                .map(|receipt| (fingerprint, receipt))
                .map_err(|e| e.to_string())
        })
        .transpose()
    }
    fn message(
        &self,
        actor: &str,
        client_message_id: &str,
    ) -> Result<Option<(String, MessageRef)>, String> {
        self.0.query_row("SELECT fingerprint,id,channel_id,client_message_id FROM messages WHERE actor=?1 AND client_message_id=?2", params![actor,client_message_id], |r| Ok((r.get(0)?,MessageRef { message_id:r.get(1)?, channel_id:r.get(2)?, client_message_id:r.get(3)? }))).optional().map_err(|e|e.to_string())
    }
    fn target_available(&self, channel: &str, reply_to: Option<&str>) -> Result<bool, String> {
        self.0.query_row("SELECT EXISTS(SELECT 1 FROM channels WHERE id=?1) AND (?2 IS NULL OR EXISTS(SELECT 1 FROM messages WHERE id=?2 AND channel_id=?1))",params![channel,reply_to],|r|r.get(0)).map_err(|e|e.to_string())
    }
}

struct Sha256Fingerprint;
impl Fingerprint for Sha256Fingerprint {
    fn fingerprint(&self, value: &serde_json::Value) -> Result<String, RefusalCode> {
        let bytes = serde_json::to_vec(value).map_err(|_| RefusalCode::InvalidRequest)?;
        Ok(Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect())
    }
}

fn affected(count: usize) -> Result<(), RefusalCode> {
    if count == 1 {
        Ok(())
    } else {
        Err(RefusalCode::StorageUnavailable)
    }
}
fn write(
    tx: &Transaction<'_>,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<(), RefusalCode> {
    affected(
        tx.execute(sql, params)
            .map_err(|_| RefusalCode::StorageUnavailable)?,
    )
}

impl Store {
    pub fn set_test_max_page_count(&self, pages: u32) -> io::Result<()> {
        let db = self
            .db
            .lock()
            .map_err(|_| io::Error::other("store lock poisoned"))?;
        db.pragma_update(None, "max_page_count", pages)
            .map_err(io::Error::other)
    }
    pub fn open(
        path: &Path,
        now: UnixMillis,
        new_ids: io::Result<(String, String)>,
        hook: Box<dyn Fn(&str) + Send + Sync>,
    ) -> io::Result<Self> {
        let inspection =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(io::Error::other)?;
        migrate::validate(&inspection)?;
        drop(inspection);
        let mut db = Connection::open(path).map_err(io::Error::other)?;
        db.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(io::Error::other)?;
        db.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;",
        )
        .map_err(io::Error::other)?;
        #[cfg(target_os = "macos")]
        db.execute_batch("PRAGMA fullfsync=ON; PRAGMA checkpoint_fullfsync=ON;")
            .map_err(io::Error::other)?;
        let foreign_keys: i64 = db
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .map_err(io::Error::other)?;
        let journal: String = db
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .map_err(io::Error::other)?;
        let synchronous: i64 = db
            .query_row("PRAGMA synchronous", [], |row| row.get(0))
            .map_err(io::Error::other)?;
        if foreign_keys != 1 || journal != "wal" || synchronous != 2 {
            return Err(io::Error::other(
                "required SQLite durability settings unavailable",
            ));
        }
        migrate::migrate(&mut db, now.0, new_ids)?;
        let (workspace_id, ownership_generation) = db
            .query_row(
                "SELECT id,ownership_generation FROM workspace WHERE activation='active'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(io::Error::other)?;
        Ok(Self {
            db: Mutex::new(db),
            ownership_generation,
            workspace_id,
            hook,
        })
    }
    pub fn overview(&self, session: &Session, view_ref: String) -> Result<View, RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        if view_ref != "general" || !session.grants.contains(&view_ref) {
            return Err(RefusalCode::Unavailable);
        }
        let revision: String = db.query_row(
            "SELECT COALESCE((SELECT change_id FROM changes WHERE channel_id=?1 ORDER BY sequence DESC LIMIT 1),'0')",
            [&view_ref], |r| r.get(0),
        ).map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut work_stmt = db
            .prepare(
                "SELECT id,message_id,state,revision FROM work WHERE channel_id=?1 ORDER BY rowid",
            )
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let work = work_stmt.query_map([&view_ref], |r| Ok(serde_json::json!({"workId":r.get::<_,String>(0)?,"messageId":r.get::<_,String>(1)?,"state":r.get::<_,String>(2)?,"revision":r.get::<_,String>(3)?}))).map_err(|_| RefusalCode::StorageUnavailable)?.collect::<Result<Vec<_>,_>>().map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut question_stmt = db.prepare("SELECT c.id,c.work_id,w.message_id,c.body FROM clarifications c JOIN work w ON w.id=c.work_id WHERE w.channel_id=?1 AND c.answered=0 ORDER BY c.rowid").map_err(|_| RefusalCode::StorageUnavailable)?;
        let questions = question_stmt.query_map([&view_ref], |r| Ok(serde_json::json!({"questionId":r.get::<_,String>(0)?,"workId":r.get::<_,String>(1)?,"messageId":r.get::<_,String>(2)?,"body":r.get::<_,String>(3)?}))).map_err(|_| RefusalCode::StorageUnavailable)?.collect::<Result<Vec<_>,_>>().map_err(|_| RefusalCode::StorageUnavailable)?;
        Ok(View {
            view_ref,
            revision,
            results: vec![],
            questions,
            work,
        })
    }
    pub fn attach_work(
        &self,
        message_id: &str,
        interpretation: Interpretation,
        change: String,
        ids: Vec<(String, String)>,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let row: Option<(String, bool)> = tx
            .query_row(
                "SELECT channel_id,interpreted FROM messages WHERE id=?1",
                [message_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let outcomes = attach_work::attach_work(row.as_ref().map(|r| r.1), interpretation)?;
        let channel = &row.ok_or(RefusalCode::Unavailable)?.0;
        write(
            &tx,
            "UPDATE messages SET interpreted=1 WHERE id=?1 AND interpreted=0 AND EXISTS(SELECT 1 FROM workspace WHERE id=?3 AND ownership_generation=?2 AND activation='active')",
            params![message_id, self.ownership_generation, self.workspace_id],
        )?;
        for ((work_id, question_id), question) in ids.iter().zip(outcomes.iter()) {
            let state = if question.is_some() {
                "waiting"
            } else {
                "pending"
            };
            write(
                &tx,
                "INSERT INTO work(id,message_id,channel_id,state,revision) SELECT ?1,?2,?3,?4,?5 WHERE EXISTS(SELECT 1 FROM workspace WHERE id=?7 AND ownership_generation=?6 AND activation='active')",
                params![
                    work_id,
                    message_id,
                    channel,
                    state,
                    change,
                    self.ownership_generation,
                    self.workspace_id
                ],
            )?;
            if let Some(body) = question {
                write(
                    &tx,
                    "INSERT INTO clarifications(id,work_id,body) SELECT ?1,?2,?3 WHERE EXISTS(SELECT 1 FROM workspace WHERE id=?5 AND ownership_generation=?4 AND activation='active')",
                    params![
                        question_id,
                        work_id,
                        body,
                        self.ownership_generation,
                        self.workspace_id
                    ],
                )?;
            }
        }
        write(
            &tx,
            "INSERT INTO changes(change_id,channel_id) SELECT ?1,?2 WHERE EXISTS(SELECT 1 FROM workspace WHERE id=?4 AND ownership_generation=?3 AND activation='active')",
            params![
                change,
                channel,
                self.ownership_generation,
                self.workspace_id
            ],
        )?;
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)
    }
    pub fn receipt(&self, session: &Session, id: &str) -> Result<Receipt, RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        get_receipt::get_receipt(&ReadTx(&db), session, id)
    }
    pub fn submit(
        &self,
        session: &Session,
        request: &SubmitMessage,
        ids: io::Result<(String, String)>,
        now: UnixMillis,
    ) -> Result<Receipt, RefusalCode> {
        let body = serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?;
        let fingerprint = Sha256Fingerprint.fingerprint(&body)?;
        let mut message_body = body.clone();
        message_body
            .as_object_mut()
            .ok_or(RefusalCode::InvalidRequest)?
            .remove("commandId");
        let message_fingerprint = Sha256Fingerprint.fingerprint(&message_body)?;
        let body_json = serde_json::to_string(&body).map_err(|_| RefusalCode::InvalidRequest)?;
        let parts: Vec<String> = request
            .parts
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<_, _>>()
            .map_err(|_| RefusalCode::InvalidRequest)?;
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let decision = submit_message::submit_message(
            &ReadTx(&tx),
            session,
            request,
            &fingerprint,
            &message_fingerprint,
        )?;
        let existing = match decision {
            Decision::Replay(receipt) => return Ok(receipt),
            Decision::Accept(existing) => existing,
        };
        let (message_id, change_id) = ids.map_err(|_| RefusalCode::StorageUnavailable)?;
        let message = if let Some(message) = existing {
            message
        } else {
            write(
                &tx,
                "INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,body,reply_to,created) SELECT ?1,id,?2,?3,?4,?5,?6,?7,?8 FROM workspace WHERE id=?10 AND ownership_generation=?9 AND activation='active'",
                params![
                    message_id,
                    request.channel_id,
                    session.actor,
                    request.client_message_id,
                    message_fingerprint,
                    body_json,
                    request.reply_to,
                    now.0 as i64,
                    self.ownership_generation,
                    self.workspace_id
                ],
            )?;
            for (ordinal, (part, body)) in request.parts.iter().zip(parts.iter()).enumerate() {
                let state = if matches!(part, MessagePart::Attachment { .. }) {
                    Some("attached_not_transferred")
                } else {
                    None
                };
                write(
                    &tx,
                    "INSERT INTO message_parts(message_id,ordinal,body,attachment_state) SELECT ?1,?2,?3,?4 WHERE EXISTS(SELECT 1 FROM workspace WHERE id=?6 AND ownership_generation=?5 AND activation='active')",
                    params![
                        message_id,
                        ordinal as i64,
                        body,
                        state,
                        self.ownership_generation,
                        self.workspace_id
                    ],
                )?;
            }
            MessageRef {
                message_id,
                channel_id: request.channel_id.clone(),
                client_message_id: request.client_message_id.clone(),
            }
        };
        write(
            &tx,
            "INSERT INTO changes(change_id,channel_id) SELECT ?1,?2 WHERE EXISTS(SELECT 1 FROM workspace WHERE id=?4 AND ownership_generation=?3 AND activation='active')",
            params![
                change_id,
                request.channel_id,
                self.ownership_generation,
                self.workspace_id
            ],
        )?;
        let receipt = Receipt {
            command_id: request.command_id.clone(),
            change: change_id,
            message,
            work: vec![],
            interpretation: "pending".into(),
        };
        let receipt_body =
            serde_json::to_string(&receipt).map_err(|_| RefusalCode::StorageUnavailable)?;
        write(
            &tx,
            "INSERT INTO receipts(authority_generation,actor,command_id,fingerprint,body,created) SELECT ?1,?2,?3,?4,?5,?6 WHERE EXISTS(SELECT 1 FROM workspace WHERE id=?8 AND ownership_generation=?7 AND activation='active')",
            params![
                request.authority_generation,
                session.actor,
                request.command_id,
                fingerprint,
                receipt_body,
                now.0 as i64,
                self.ownership_generation,
                self.workspace_id
            ],
        )?;
        (self.hook)("before_commit");
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)?;
        (self.hook)("after_commit_before_reply");
        Ok(receipt)
    }
    pub fn read_message(
        &self,
        session: &Session,
        id: &str,
    ) -> Result<Vec<MessagePart>, RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        let channel: String = db
            .query_row("SELECT channel_id FROM messages WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|_| RefusalCode::StorageUnavailable)?
            .ok_or(RefusalCode::Unavailable)?;
        if !session.grants.contains(&channel) {
            return Err(RefusalCode::Unavailable);
        }
        let mut stmt = db
            .prepare("SELECT body FROM message_parts WHERE message_id=?1 ORDER BY ordinal")
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let parts = stmt
            .query_map([id], |r| r.get::<_, String>(0))
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        parts
            .map(|part| {
                serde_json::from_str(&part.map_err(|_| RefusalCode::StorageUnavailable)?)
                    .map_err(|_| RefusalCode::StorageUnavailable)
            })
            .collect()
    }
}
