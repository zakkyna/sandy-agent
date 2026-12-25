pub(crate) mod attempts;
mod decisions;
mod inputs;
pub(crate) mod interpret;
mod migrate;
mod queue;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use sandy_core::ports::{Fingerprint, Session, StoreTx, UnixMillis};
use sandy_core::protocol::{
    MessagePart, MessageRef, Receipt, RefusalCode, SubmissionTiming, SubmitMessage, View,
};
use sandy_core::use_cases::{
    attach_work::{self, Interpretation},
    get_receipt,
    submit_message::{self, Decision},
};
use sha2::{Digest, Sha256};
use std::io;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct Store {
    db: Mutex<Connection>,
    ownership_generation: i64,
    workspace_id: String,
    hook: Box<dyn Fn(&str) + Send + Sync>,
    /// How many looks at the files have been committed.
    looks: AtomicU64,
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

/// Work's revision without its count of wording questions. A question can follow
/// a hidden change, and only a Resume has to tell one question from the next.
fn without_asks(revision: &str) -> &str {
    revision.split_once('?').map_or(revision, |(rest, _)| rest)
}

/// A device compares revisions to see whether its view changed. Taken from the
/// finished view, one cannot tell it about anything hidden. Scope references are
/// left out because the clock alone renews them.
pub(crate) fn shown_revision(view: &View) -> Result<String, RefusalCode> {
    let parts = [
        &view.results,
        &view.questions,
        &view.decisions,
        &view.work,
        &view.queue,
        &view.messages,
        &view.replies,
    ];
    if parts.iter().all(|part| part.is_empty()) {
        return Ok("0".into());
    }
    let mut shown = parts.map(Clone::clone);
    for item in shown.iter_mut().flatten() {
        if let Some(item) = item.as_object_mut() {
            item.remove("scopeRef");
        }
    }
    Sha256Fingerprint.fingerprint(&serde_json::json!(shown))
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
        migrate::migrate(&mut db, now.0, new_ids, hook.as_ref())?;
        {
            let tx = db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(io::Error::other)?;
            let channels = {
                let mut stmt = tx.prepare("SELECT DISTINCT channel_id FROM work WHERE state='running' OR id IN (SELECT work_id FROM attempts WHERE state='leased')").map_err(io::Error::other)?;
                let rows = stmt
                    .query_map([], |r| r.get::<_, String>(0))
                    .map_err(io::Error::other)?;
                rows.collect::<rusqlite::Result<std::collections::BTreeSet<_>>>()
                    .map_err(io::Error::other)?
            };
            tx.execute(
                "UPDATE attempts SET state='released' WHERE state='leased'",
                [],
            )
            .map_err(io::Error::other)?;
            tx.execute(
                "UPDATE work SET state='interrupted' WHERE state='running'",
                [],
            )
            .map_err(io::Error::other)?;
            if !channels.is_empty() {
                for channel in channels
                    .into_iter()
                    .collect::<std::collections::BTreeSet<_>>()
                {
                    tx.execute("INSERT INTO changes(change_id,channel_id) VALUES('restart_' || lower(hex(randomblob(16))),?1)", [&channel]).map_err(io::Error::other)?;
                }
            }
            tx.commit().map_err(io::Error::other)?;
        }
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
            looks: Default::default(),
        })
    }
    pub fn overview(
        &self,
        session: &Session,
        view_ref: String,
        now: UnixMillis,
    ) -> Result<View, RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        if session.actor != "owner" && session.grants.iter().any(|grant| grant == "summary") {
            if session.authority_generation != authority {
                return Err(RefusalCode::Expired);
            }
            if session.device_generation != "1" {
                return Err(RefusalCode::Unavailable);
            }
            if view_ref != "general" || !session.grants.contains(&view_ref) {
                return Err(RefusalCode::Unavailable);
            }
            let mut statement = db
                .prepare("SELECT id,message_id,state,token,channel_id FROM work ORDER BY id")
                .map_err(|_| RefusalCode::StorageUnavailable)?;
            let rows = statement
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                })
                .map_err(|_| RefusalCode::StorageUnavailable)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| RefusalCode::StorageUnavailable)?;
            let mut work: Vec<_> = rows.into_iter().filter(|(_,_,_,_,channel)| session.grants.contains(channel)).map(|(id,message,state,revision,_)| serde_json::json!({"workId":id,"messageId":message,"state":sandy_core::work::state::WorkState::parse(&state).unwrap_or(sandy_core::work::state::WorkState::NeedsReview).as_str(),"revision":revision})).collect();
            without_hidden_state(&db, session, &mut work)?;
            let questions = decisions::restricted_questions(&db, session, "asked")?;
            let decisions = decisions::restricted_questions(&db, session, "settled")?;
            return Ok(View {
                view_ref,
                revision: String::new(),
                results: vec![],
                questions,
                decisions,
                work,
                queue: vec![],
                messages: vec![],
                replies: vec![],
            });
        }
        decisions::permitted(session, &authority)?;
        if view_ref != "general" || !session.grants.contains(&view_ref) {
            return Err(RefusalCode::Unavailable);
        }
        let mut work_stmt = db
            .prepare("SELECT id,message_id,state,token,channel_id,reason FROM work ORDER BY rowid")
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        // General brings together the work of every channel this device may use.
        let mut work: Vec<serde_json::Value> = work_stmt.query_map([], |r| { let state: String = r.get(2)?; let mut item=serde_json::json!({"workId":r.get::<_,String>(0)?,"messageId":r.get::<_,String>(1)?,"state":sandy_core::work::state::WorkState::parse(&state).unwrap_or(sandy_core::work::state::WorkState::NeedsReview).as_str(),"revision":r.get::<_,String>(3)?}); if let Some(reason)=r.get::<_,Option<String>>(5)? { item["reason"]=serde_json::json!(reason); } Ok((item,r.get::<_,String>(4)?)) }).map_err(|_| RefusalCode::StorageUnavailable)?.collect::<Result<Vec<_>,_>>().map_err(|_| RefusalCode::StorageUnavailable)?.into_iter().filter(|(_,channel)| session.grants.contains(channel)).map(|(item,_)| item).collect();
        without_hidden_state(&db, session, &mut work)?;
        let mut question_stmt = db.prepare("SELECT c.id,c.work_id,w.message_id,c.body,c.detail,w.channel_id FROM clarifications c JOIN work w ON w.id=c.work_id WHERE c.answered=0 ORDER BY c.rowid").map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut questions: Vec<serde_json::Value> = question_stmt.query_map([], |r| Ok((serde_json::json!({"questionId":r.get::<_,String>(0)?,"workId":r.get::<_,String>(1)?,"messageId":r.get::<_,String>(2)?,"body":r.get::<_,String>(3)?}),r.get::<_,Option<String>>(4)?,r.get::<_,String>(5)?))).map_err(|_| RefusalCode::StorageUnavailable)?.collect::<Result<Vec<_>,_>>().map_err(|_| RefusalCode::StorageUnavailable)?.into_iter().filter(|(_,_,channel)| session.grants.contains(channel)).map(|(mut item,detail,_)| { if let Some(detail)=detail { item["detail"]=serde_json::from_str(&detail).map_err(|_| RefusalCode::StorageUnavailable)?; } Ok(item) }).collect::<Result<Vec<_>,RefusalCode>>()?;
        questions.extend(decisions::questions(&db, session, now, "asked")?);
        let decisions = decisions::questions(&db, session, now, "settled")?;
        decisions::direction_scopes(&db, session, now, &mut work)?;
        let mut result_stmt = db.prepare("SELECT r.id,r.version,r.work_id FROM results r JOIN work w ON w.id=r.work_id LEFT JOIN current_results c ON c.work_id=r.work_id LEFT JOIN results current ON current.id=c.result_id AND current.version=c.result_version WHERE w.channel_id=?1 AND ((r.id=c.result_id AND r.version=c.result_version) OR (r.status IN ('draft','incomplete') AND (current.rowid IS NULL OR r.rowid>current.rowid))) ORDER BY r.rowid").map_err(|_| RefusalCode::StorageUnavailable)?;
        let listed = result_stmt.query_map([&view_ref], |r| Ok((serde_json::json!({"resultId":r.get::<_,String>(0)?,"version":r.get::<_,String>(1)?}),r.get::<_,String>(2)?))).map_err(|_| RefusalCode::StorageUnavailable)?.collect::<Result<Vec<_>,_>>().map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut results = Vec::new();
        for (item, work) in listed {
            if attempts::reads_dependencies(&db, session, &work)? {
                results.push(item);
            }
        }
        let queue = queue::overview_queue(&db, &view_ref)?;
        let mut stmt = db.prepare("SELECT m.id,COALESCE((SELECT s.parts FROM queued_messages q JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE q.message_id=m.id),json_extract(m.body,'$.parts')) FROM messages m WHERE m.channel_id=?1 ORDER BY m.rowid").map_err(|_| RefusalCode::StorageUnavailable)?;
        let messages = stmt.query_map([&view_ref], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(|_| RefusalCode::StorageUnavailable)?.map(|row| { let (id,body)=row.map_err(|_| RefusalCode::StorageUnavailable)?; let missing=queue::missing(&db,&id,&body)?; let inputs=queue::input_states(&db,&id,&body)?; let parts: serde_json::Value=serde_json::from_str(&body).map_err(|_| RefusalCode::StorageUnavailable)?; Ok(serde_json::json!({"messageId":id,"parts":parts,"inputState":if missing {"pending"} else {"available"},"inputs":inputs})) }).collect::<Result<Vec<_>,RefusalCode>>()?;
        let replies = interpret::replies(&db, &view_ref)?;
        Ok(View {
            queue,
            messages,
            replies,
            view_ref,
            revision: String::new(),
            results,
            questions,
            decisions,
            work,
        })
    }
    pub fn verify_test_input(
        &self,
        message_id: &str,
        item_id: &str,
        change: String,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let active: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM workspace WHERE id=?1 AND ownership_generation=?2 AND activation='active')", params![self.workspace_id,self.ownership_generation], |r| r.get(0)).map_err(|_| RefusalCode::StorageUnavailable)?;
        if !active {
            return Err(RefusalCode::Unavailable);
        }
        let mut stmt = tx.prepare("SELECT json(body) FROM message_parts WHERE message_id=?1 AND json_extract(body,'$.itemId')=?2 UNION SELECT json(p.value) FROM queued_messages q JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision, json_each(s.parts) p WHERE q.message_id=?1 AND json_extract(p.value,'$.itemId')=?2").map_err(|_| RefusalCode::StorageUnavailable)?;
        let candidates = stmt
            .query_map(params![message_id, item_id], |r| r.get::<_, String>(0))
            .map_err(|_| RefusalCode::StorageUnavailable)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        drop(stmt);
        if candidates.len() != 1 {
            return Err(RefusalCode::Conflict);
        }
        tx.execute(
            "INSERT OR IGNORE INTO verified_inputs(message_id,body) VALUES(?1,?2)",
            params![message_id, candidates[0]],
        )
        .map_err(|_| RefusalCode::StorageUnavailable)?;
        tx.execute("UPDATE message_parts SET attachment_state='available' WHERE message_id=?1 AND json(body)=?2", params![message_id,candidates[0]]).map_err(|_| RefusalCode::StorageUnavailable)?;
        inputs::release_claimed(&tx, message_id)?;
        write(
            &tx,
            "INSERT INTO changes(change_id,channel_id) SELECT ?1,channel_id FROM messages WHERE id=?2",
            params![change, message_id],
        )?;
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)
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
        self.attach_work_in(&tx, message_id, interpretation, &change, &ids)?;
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)
    }
    fn attach_work_in(
        &self,
        tx: &Transaction<'_>,
        message_id: &str,
        interpretation: Interpretation,
        change: &str,
        ids: &[(String, String)],
    ) -> Result<Vec<String>, RefusalCode> {
        let row: Option<(String, bool)> = tx
            .query_row(
                "SELECT channel_id,interpreted FROM messages WHERE id=?1",
                [message_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let queued: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM queued_messages WHERE message_id=?1 AND state != 'claimed')", [message_id], |r| r.get(0)).map_err(|_| RefusalCode::StorageUnavailable)?;
        if queued {
            return Err(RefusalCode::Conflict);
        }
        let current_parts: Option<String> = tx.query_row("SELECT s.parts FROM queued_messages q JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE q.message_id=?1 AND q.state='claimed'", [message_id], |r| r.get(0)).optional().map_err(|_| RefusalCode::StorageUnavailable)?;
        let missing = if let Some(parts) = current_parts {
            queue::missing(tx, message_id, &parts)?
        } else {
            tx.query_row("SELECT EXISTS(SELECT 1 FROM message_parts WHERE message_id=?1 AND attachment_state='attached_not_transferred')", [message_id], |r| r.get(0)).map_err(|_| RefusalCode::StorageUnavailable)?
        };
        if missing {
            return Err(RefusalCode::Unavailable);
        }
        let outcomes = attach_work::attach_work(row.as_ref().map(|r| r.1), interpretation)?;
        let channel = &row.ok_or(RefusalCode::Unavailable)?.0;
        write(
            tx,
            "UPDATE messages SET interpreted=1 WHERE id=?1 AND interpreted=0 AND EXISTS(SELECT 1 FROM workspace WHERE id=?3 AND ownership_generation=?2 AND activation='active')",
            params![message_id, self.ownership_generation, self.workspace_id],
        )?;
        // A follow-up that already started was given a work item. The first outcome keeps it.
        let started: Option<(String, String)> = tx
            .query_row(
                "SELECT w.id,w.state FROM queued_messages q JOIN work w ON w.id=q.claimed_work_id WHERE q.message_id=?1 AND q.state='claimed'",
                [message_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        if started
            .as_ref()
            .is_some_and(|(_, state)| state != "pending")
        {
            return Err(RefusalCode::Conflict);
        }
        let mut started = started.map(|(id, _)| id);
        if outcomes.is_empty()
            && let Some(work_id) = &started
        {
            write(
                tx,
                "UPDATE work SET state='finished' WHERE id=?1",
                [work_id],
            )?;
        }
        let mut works = Vec::new();
        for ((work_id, question_id), question) in ids.iter().zip(outcomes.iter()) {
            let state = if question.is_some() {
                "waiting"
            } else {
                "pending"
            };
            let kept = started.take();
            let work_id = kept.as_ref().unwrap_or(work_id);
            if kept.is_some() {
                write(
                    tx,
                    "UPDATE work SET state=?2 WHERE id=?1",
                    params![work_id, state],
                )?;
            } else {
                write(
                    tx,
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
            }
            works.push(work_id.clone());
            if let Some(body) = question {
                write(
                    tx,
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
            tx,
            "INSERT INTO changes(change_id,channel_id) SELECT ?1,?2 WHERE EXISTS(SELECT 1 FROM workspace WHERE id=?4 AND ownership_generation=?3 AND activation='active')",
            params![
                change,
                channel,
                self.ownership_generation,
                self.workspace_id
            ],
        )?;
        Ok(works)
    }
    pub fn receipt(&self, session: &Session, id: &str) -> Result<Receipt, RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        match get_receipt::get_receipt(&ReadTx(&db), session, id) {
            Err(RefusalCode::Unavailable) => decisions::receipt(&db, session, id),
            result => result,
        }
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
        // Every stored copy of a part has the same spelling, so equal parts compare equal.
        let parts: Vec<String> = body["parts"]
            .as_array()
            .ok_or(RefusalCode::InvalidRequest)?
            .iter()
            .map(ToString::to_string)
            .collect();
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
            Decision::Replay(receipt) => return Ok(*receipt),
            Decision::Accept(existing) => existing,
        };
        if existing.is_some() && matches!(request.timing, Some(SubmissionTiming::QueueNext { .. }))
        {
            return Err(RefusalCode::Conflict);
        }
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
        let mut queue = Vec::new();
        if let Some(SubmissionTiming::QueueNext {
            target_work_id,
            target_revision,
        }) = &request.timing
        {
            let target: Option<(String, String, String)> = tx
                .query_row(
                    "SELECT token,revision,state FROM work WHERE id=?1 AND channel_id=?2",
                    params![target_work_id, request.channel_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(|_| RefusalCode::StorageUnavailable)?;
            let (direction, state) = match target {
                None => return Err(RefusalCode::Unavailable),
                Some((token, _, _)) if without_asks(&token) != without_asks(target_revision) => {
                    return Err(RefusalCode::Conflict);
                }
                Some((_, direction, state))
                    if matches!(state.as_str(), "stopped" | "waiting" | "needs_permission") =>
                {
                    (direction, "held")
                }
                Some((_, direction, _)) => (direction, "waiting"),
            };
            let queue_id = format!("queue_{}", message.message_id);
            write(
                &tx,
                "INSERT INTO queued_messages(id,message_id,work_id,target_revision,revision,state,position) VALUES(?1,?2,?3,?4,?5,?6,(SELECT COALESCE(MAX(position),0)+1 FROM queued_messages WHERE work_id=?3))",
                params![
                    queue_id,
                    message.message_id,
                    target_work_id,
                    direction,
                    change_id,
                    state
                ],
            )?;
            write(
                &tx,
                "INSERT INTO queue_snapshots VALUES(?1,?2,?3)",
                params![queue_id, change_id, body["parts"].to_string()],
            )?;
            queue.push(serde_json::json!({"queueEntryId":queue_id,"revision":change_id,"parts":request.parts}));
        }
        inputs::link(&tx, &message.message_id, &body["parts"].to_string())?;
        let receipt = Receipt {
            command_id: request.command_id.clone(),
            change: change_id,
            message: Some(message),
            work: vec![],
            interpretation: "pending".into(),
            applied: None,
            held: None,
            draft: Some(request.draft.clone()),
            queue,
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
        let frozen: Option<String> = db.query_row("SELECT s.parts FROM queued_messages q JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE q.message_id=?1 AND q.state='claimed'", [id], |r| r.get(0)).optional().map_err(|_| RefusalCode::StorageUnavailable)?;
        if let Some(frozen) = frozen {
            return serde_json::from_str(&frozen).map_err(|_| RefusalCode::StorageUnavailable);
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

#[derive(Clone, Debug)]
pub struct PublishResult {
    pub result_id: String,
    pub version: String,
    pub outcome_id: String,
    pub message_id: String,
    pub expected_current: Option<String>,
    pub direction_revision: String,
    pub source_id: String,
    pub source_version: String,
    pub source_digest: String,
    pub language: String,
    pub media_type: String,
    pub purpose: String,
    pub checks: Vec<Check>,
    pub verdict: Verdict,
    pub bytes: Vec<u8>,
}
#[derive(Clone, Debug)]
pub struct Check {
    pub name: String,
    pub outcome: CheckOutcome,
    pub evidence: sandy_core::work::checks::Evidence,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    Pass,
    Fail,
    Missing,
}
#[derive(Clone, Copy, Debug)]
pub enum Verdict {
    Checked,
    Incomplete,
    Draft,
}
/// The name the person's file had when it was attached to this message.
fn attached_name(
    db: &Connection,
    message: &str,
    digest: &str,
) -> Result<Option<String>, RefusalCode> {
    db.query_row("SELECT json_extract(p.value,'$.name') FROM json_each(COALESCE((SELECT s.parts FROM queued_messages q JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE q.message_id=?1 AND q.state='claimed'),(SELECT json_extract(body,'$.parts') FROM messages WHERE id=?1))) p WHERE json_extract(p.value,'$.kind')='attachment' AND json_extract(p.value,'$.digest')='sha256:'||?2", params![message,digest], |r| r.get(0))
        .optional()
        .map_err(|_| RefusalCode::StorageUnavailable)?
        .map_or_else(
            // A request without a file is about one sent earlier in its chat.
            || {
                db.query_row("SELECT json_extract(p.value,'$.name') FROM messages own JOIN messages m ON m.channel_id=own.channel_id AND m.rowid<own.rowid, json_each(json_extract(m.body,'$.parts')) p WHERE own.id=?1 AND json_extract(p.value,'$.kind')='attachment' AND json_extract(p.value,'$.digest')='sha256:'||?2 ORDER BY m.rowid DESC LIMIT 1", params![message,digest], |r| r.get(0))
                    .optional()
                    .map_err(|_| RefusalCode::StorageUnavailable)
            },
            |name| Ok(Some(name)),
        )
}
/// The accepted versions this one replaced, newest first.
fn older_versions(db: &Connection, id: &str, version: &str) -> Result<Vec<String>, RefusalCode> {
    let mut stmt = db.prepare("SELECT version FROM results WHERE id=?1 AND status='historical' AND rowid<(SELECT rowid FROM results WHERE id=?1 AND version=?2) ORDER BY rowid DESC LIMIT 20").map_err(|_| RefusalCode::StorageUnavailable)?;
    stmt.query_map(params![id, version], |r| r.get(0))
        .map_err(|_| RefusalCode::StorageUnavailable)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| RefusalCode::StorageUnavailable)
}
fn without_hidden_state(
    db: &Connection,
    session: &Session,
    work: &mut [serde_json::Value],
) -> Result<(), RefusalCode> {
    for item in work {
        let id = item["workId"].as_str().unwrap_or_default();
        if attempts::reads_dependencies(db, session, id)? {
            continue;
        }
        let state = item["state"]
            .as_str()
            .and_then(sandy_core::work::state::WorkState::parse)
            .ok_or(RefusalCode::StorageUnavailable)?;
        let (state, reason) = attempts::state_without_dependencies(state);
        item["state"] = state.as_str().into();
        item["revision"] = without_asks(item["revision"].as_str().unwrap_or_default()).into();
        if let Some(fields) = item.as_object_mut() {
            fields.remove("reason");
        }
        if let Some(reason) = reason {
            item["reason"] = reason.as_str().into();
        }
    }
    Ok(())
}
impl Store {
    pub(crate) fn looks(&self) -> u64 {
        self.looks.load(Ordering::SeqCst)
    }
    pub fn hook(&self, name: &str) {
        (self.hook)(name);
    }
    pub fn authorize_publish(
        &self,
        session: &Session,
        result: &PublishResult,
    ) -> Result<(), RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        let row: Option<(String, String)> = db
            .query_row(
                "SELECT channel_id,message_id FROM work WHERE id=?1",
                [&result.outcome_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        match row {
            Some((channel, message))
                if session.grants.contains(&channel) && message == result.message_id =>
            {
                Ok(())
            }
            _ => Err(RefusalCode::Unavailable),
        }
    }
    pub fn publish(
        &self,
        session: &Session,
        result: &PublishResult,
        artifact: &sandy_core::ports::Artifact,
        files: &crate::files::artifacts::Files,
        change: String,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        self.publish_in(&tx, session, result, artifact, files, (&change, None))?;
        self.hook("before_publish_commit");
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)?;
        Ok(())
    }
    fn publish_in(
        &self,
        tx: &Transaction<'_>,
        session: &Session,
        result: &PublishResult,
        artifact: &sandy_core::ports::Artifact,
        files: &crate::files::artifacts::Files,
        publication: (&str, Option<(&str, Option<&str>)>),
    ) -> Result<(), RefusalCode> {
        let (change, saved) = publication;
        let attempt = saved.map(|(attempt, _)| attempt);
        let facts = saved.and_then(|(_, facts)| facts);
        use sandy_core::ports::Artifacts;
        let authority = ReadTx(tx)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        let work: Option<(String, String, String)> = tx
            .query_row(
                "SELECT channel_id,message_id,revision FROM work WHERE id=?1",
                [&result.outcome_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let (channel, message, revision) = work.ok_or(RefusalCode::Unavailable)?;
        if !session.grants.contains(&channel) || message != result.message_id {
            return Err(RefusalCode::Unavailable);
        }
        if revision != result.direction_revision {
            return Err(RefusalCode::Conflict);
        }
        if attempt.is_none() {
            let blocked: bool = tx.query_row("SELECT state='stopped' OR EXISTS(SELECT 1 FROM attempts WHERE work_id=?1 AND state='leased') FROM work WHERE id=?1", [&result.outcome_id], |r| r.get(0)).map_err(|_| RefusalCode::StorageUnavailable)?;
            if blocked {
                return Err(RefusalCode::Conflict);
            }
        }
        let current: Option<(String, String)> = tx
            .query_row(
                "SELECT result_id,result_version FROM current_results WHERE work_id=?1",
                [&result.outcome_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        if current.as_ref().map(|(_, version)| version) != result.expected_current.as_ref()
            || current
                .as_ref()
                .is_some_and(|(id, _)| id != &result.result_id)
        {
            return Err(RefusalCode::Conflict);
        }
        if !matches!(result.verdict, Verdict::Incomplete | Verdict::Draft)
            && (result.purpose.trim().is_empty()
                || result.checks.is_empty()
                || result
                    .checks
                    .iter()
                    .any(|check| check.outcome != CheckOutcome::Pass))
        {
            return Err(RefusalCode::InvalidRequest);
        }
        if files.open(artifact).is_err() {
            return Err(RefusalCode::Unavailable);
        }
        let active: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM workspace WHERE id=?1 AND ownership_generation=?2 AND activation='active')", params![self.workspace_id,self.ownership_generation], |r| r.get(0)).map_err(|_| RefusalCode::StorageUnavailable)?;
        if !active {
            return Err(RefusalCode::Unavailable);
        }
        tx.execute(
            "INSERT OR IGNORE INTO sources(id,version,digest) VALUES(?1,?2,?3)",
            params![
                result.source_id,
                result.source_version,
                result.source_digest
            ],
        )
        .map_err(|_| RefusalCode::StorageUnavailable)?;
        let source: String = tx
            .query_row(
                "SELECT digest FROM sources WHERE id=?1 AND version=?2",
                params![result.source_id, result.source_version],
                |r| r.get(0),
            )
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        if source != result.source_digest {
            return Err(RefusalCode::Conflict);
        }
        tx.execute(
            "INSERT OR IGNORE INTO directions(work_id,revision,body) VALUES(?1,?2,'{}')",
            params![result.outcome_id, result.direction_revision],
        )
        .map_err(|_| RefusalCode::StorageUnavailable)?;
        let status = match result.verdict {
            Verdict::Checked => "checked",
            Verdict::Incomplete => "incomplete",
            Verdict::Draft => "draft",
        };
        tx.execute("INSERT INTO results(id,version,message_id,work_id,source_id,source_version,direction_revision,language,artifact_ref,media_type,purpose,size,digest,status,attempt_id,facts) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?9,?13,?14,?15)", params![result.result_id,result.version,result.message_id,result.outcome_id,result.source_id,result.source_version,result.direction_revision,result.language,artifact.digest,result.media_type,result.purpose,artifact.size as i64,status,attempt,facts]).map_err(|_| RefusalCode::Conflict)?;
        for (i, check) in result.checks.iter().enumerate() {
            let outcome = match check.outcome {
                CheckOutcome::Pass => "pass",
                CheckOutcome::Fail => "fail",
                CheckOutcome::Missing => "missing",
            };
            let body =
                serde_json::json!({"name":check.name,"outcome":outcome,"evidence":check.evidence})
                    .to_string();
            tx.execute(
                "INSERT INTO checks(id,result_id,result_version,body) VALUES(?1,?2,?3,?4)",
                params![
                    format!("{}:{}:{}", result.result_id, result.version, i),
                    result.result_id,
                    result.version,
                    body
                ],
            )
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        }
        if matches!(result.verdict, Verdict::Checked) {
            tx.execute("UPDATE results SET status='historical' WHERE (id,version) IN (SELECT result_id,result_version FROM current_results WHERE work_id=?1)", [&result.outcome_id]).map_err(|_| RefusalCode::StorageUnavailable)?;
            tx.execute("INSERT INTO current_results(work_id,result_id,result_version) VALUES(?1,?2,?3) ON CONFLICT(work_id) DO UPDATE SET result_id=excluded.result_id,result_version=excluded.result_version,standing='valid'", params![result.outcome_id,result.result_id,result.version]).map_err(|_| RefusalCode::StorageUnavailable)?;
        }
        write(
            tx,
            "INSERT INTO changes(change_id,channel_id) VALUES(?1,?2)",
            params![change, channel],
        )
    }
    pub fn result(
        &self,
        session: &Session,
        id: &str,
        version: &str,
    ) -> Result<(serde_json::Value, sandy_core::ports::Artifact), RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority).map_err(|_| RefusalCode::Unavailable)?;
        type ResultRow = (
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            i64,
            String,
            String,
            Option<String>,
            Option<String>,
        );
        let row: Option<ResultRow> = db.query_row("SELECT r.work_id,r.message_id,r.status,r.language,r.source_id,r.source_version,s.digest,r.direction_revision,r.media_type,r.digest,r.size,r.purpose,w.channel_id,c.standing,r.facts FROM results r JOIN work w ON w.id=r.work_id JOIN sources s ON s.id=r.source_id AND s.version=r.source_version LEFT JOIN current_results c ON c.work_id=r.work_id AND c.result_id=r.id AND c.result_version=r.version WHERE r.id=?1 AND r.version=?2", params![id,version], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?,r.get(9)?,r.get(10)?,r.get(11)?,r.get(12)?,r.get(13)?,r.get(14)?))).optional().map_err(|_| RefusalCode::StorageUnavailable)?;
        let (
            outcome,
            message,
            status,
            language,
            source,
            source_version,
            source_digest,
            direction,
            media,
            digest,
            size,
            purpose,
            channel,
            standing,
            facts,
        ) = row.ok_or(RefusalCode::Unavailable)?;
        // Any version may carry something learned from an input, so reading one
        // needs them all.
        if !session.grants.contains(&channel)
            || status == "unavailable"
            || size < 0
            || !attempts::reads_dependencies(&db, session, &outcome)?
        {
            return Err(RefusalCode::Unavailable);
        }
        let (status, current) = match standing.as_deref() {
            Some("valid") => (status, true),
            Some("redo") => ("historical".into(), false),
            Some("review") | Some(_) => ("incomplete".into(), false),
            None => (status, false),
        };
        let mut stmt = db
            .prepare(
                "SELECT body FROM checks WHERE result_id=?1 AND result_version=?2 ORDER BY rowid",
            )
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut checks = stmt
            .query_map(params![id, version], |r| r.get::<_, String>(0))
            .map_err(|_| RefusalCode::StorageUnavailable)?
            .map(|r| {
                r.map_err(|_| RefusalCode::StorageUnavailable)
                    .and_then(|s| {
                        serde_json::from_str::<serde_json::Value>(&s)
                            .map_err(|_| RefusalCode::StorageUnavailable)
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        for check in &mut checks {
            if check["evidence"].is_string() {
                let found = check["evidence"].as_str().unwrap_or_default().to_owned();
                check["evidence"] =
                    serde_json::json!({"found":sandy_core::work::checks::limited(&found)});
            }
        }
        if status == "checked" || status == "historical" {
            checks
                .push(serde_json::json!({"name":"purpose","outcome":"stated","evidence":{"found":sandy_core::work::checks::limited(&purpose)}}));
        }
        let artifact = sandy_core::ports::Artifact {
            digest: digest.clone(),
            size: size as u64,
        };
        let state = if standing.as_deref() == Some("redo") {
            "outdated"
        } else if status == "incomplete" || status == "draft" {
            "incomplete"
        } else {
            "checked"
        };
        let name = attached_name(&db, &message, &source_digest)?;
        let older = older_versions(&db, id, version)?;
        // The card belongs to the sentence that asked for this version.
        let message: String = db
            .query_row(
                "SELECT json_extract(body,'$.messageId') FROM directions WHERE work_id=?1 AND rowid<=(SELECT rowid FROM directions WHERE work_id=?1 AND revision=?2) AND json_extract(body,'$.messageId') IS NOT NULL ORDER BY rowid DESC LIMIT 1",
                params![outcome, direction],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| RefusalCode::StorageUnavailable)?
            .unwrap_or(message);
        let mut card = serde_json::json!({"resultId":id,"version":version,"outcomeId":outcome,"messageId":message,"status":status,"state":state,"language":language,"source":{"sourceId":source,"version":source_version,"digest":source_digest},"directionRevision":direction,"artifact":{"mediaType":media,"size":size,"digest":digest},"checks":checks,"current":current,"olderVersions":older});
        if let Some(name) = name {
            card["source"]["name"] = name.into();
        }
        if let Some(facts) = facts {
            let mut facts: serde_json::Value =
                serde_json::from_str(&facts).map_err(|_| RefusalCode::StorageUnavailable)?;
            for field in ["title", "items", "page", "changes", "scripted"] {
                card[field] = facts[field].take();
            }
            card["source"]["othersMatch"] = facts["othersMatch"].take();
            for field in ["total", "pages", "cut"] {
                if let Some(value) = facts.get(field) {
                    card[field] = value.clone();
                }
            }
        }
        Ok((card, artifact))
    }
    pub fn collect_orphans(
        &self,
        dirs: &[&Path],
        now: UnixMillis,
        grace: std::time::Duration,
    ) -> Result<usize, RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let mut count = 0;
        for dir in dirs {
            for entry in std::fs::read_dir(dir).map_err(|_| RefusalCode::StorageUnavailable)? {
                let entry = entry.map_err(|_| RefusalCode::StorageUnavailable)?;
                let meta = std::fs::symlink_metadata(entry.path())
                    .map_err(|_| RefusalCode::StorageUnavailable)?;
                if !meta.is_file() {
                    continue;
                }
                let modified = meta
                    .modified()
                    .map_err(|_| RefusalCode::StorageUnavailable)?
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|_| RefusalCode::StorageUnavailable)?
                    .as_millis();
                if modified.saturating_add(grace.as_millis()) > now.0 as u128 {
                    continue;
                }
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                let referenced: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM results WHERE digest=?1) OR EXISTS(SELECT 1 FROM inputs WHERE digest=?1) OR EXISTS(SELECT 1 FROM artifact_holds WHERE digest=?1) OR EXISTS(SELECT 1 FROM attempts WHERE artifact_digest=?1 AND state IN ('leased','released'))", [name], |r| r.get(0)).map_err(|_| RefusalCode::StorageUnavailable)?;
                if referenced {
                    continue;
                }
                std::fs::remove_file(entry.path()).map_err(|_| RefusalCode::StorageUnavailable)?;
                count += 1;
            }
        }
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)?;
        Ok(count)
    }
}
