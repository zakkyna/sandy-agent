use super::*;
use sandy_core::protocol::{EditQueued, PROTOCOL, QueueChange, Reply};
use serde_json::{Value, json};

type Row = (
    String,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
);
fn row(tx: &Connection, id: &str) -> Result<Option<Row>, RefusalCode> {
    tx.query_row("SELECT q.message_id,m.channel_id,m.client_message_id,q.work_id,q.revision,q.state,q.claimed_work_id FROM queued_messages q JOIN messages m ON m.id=q.message_id WHERE q.id=?1", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).optional().map_err(|_| RefusalCode::StorageUnavailable)
}
pub(super) fn active(tx: &Connection, store: &Store) -> Result<(), RefusalCode> {
    let ok: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM workspace WHERE id=?1 AND ownership_generation=?2 AND activation='active')", params![store.workspace_id,store.ownership_generation], |r| r.get(0)).map_err(|_| RefusalCode::StorageUnavailable)?;
    if ok {
        Ok(())
    } else {
        Err(RefusalCode::Unavailable)
    }
}
pub(super) fn overview_queue(db: &Connection, channel: &str) -> Result<Vec<Value>, RefusalCode> {
    let mut stmt = db.prepare("SELECT q.id,q.revision,q.state,q.message_id,q.work_id,q.target_revision,w.revision,w.state,s.parts,q.claimed_work_id FROM queued_messages q JOIN messages m ON m.id=q.message_id JOIN work w ON w.id=q.work_id JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE m.channel_id=?1 AND q.state!='removed' ORDER BY q.position,q.rowid").map_err(|_| RefusalCode::StorageUnavailable)?;
    let rows = stmt
        .query_map([channel], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
                r.get::<_, Option<String>>(9)?,
            ))
        })
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    rows.map(|r| { let (id,revision,state,message,target,target_revision,current_revision,target_state,parts,claimed)=r.map_err(|_| RefusalCode::StorageUnavailable)?; let parts: Value=serde_json::from_str(&parts).map_err(|_| RefusalCode::StorageUnavailable)?; let state = if state=="waiting" && (target_revision!=current_revision || matches!(target_state.as_str(),"stopped"|"waiting"|"needs_permission")) { "held" } else { &state }; Ok(json!({"queueEntryId":id,"revision":revision,"state":state,"messageId":message,"targetWorkId":target,"parts":parts,"workId":claimed})) }).collect()
}
pub(super) fn input_states(
    db: &Connection,
    message: &str,
    parts: &str,
) -> Result<Vec<Value>, RefusalCode> {
    let mut stmt = db.prepare("SELECT json_extract(p.value,'$.itemId'), EXISTS(SELECT 1 FROM verified_inputs vi WHERE vi.message_id=?1 AND vi.body=json(p.value)) FROM json_each(?2) p WHERE json_extract(p.value,'$.kind')='attachment' ORDER BY p.key").map_err(|_|RefusalCode::StorageUnavailable)?;
    stmt.query_map(params![message,parts], |r| Ok(json!({"itemId":r.get::<_,String>(0)?,"state":if r.get::<_,bool>(1)? {"available"} else {"pending"}}))).map_err(|_|RefusalCode::StorageUnavailable)?.collect::<Result<Vec<_>,_>>().map_err(|_|RefusalCode::StorageUnavailable)
}
pub(super) fn missing(tx: &Connection, message: &str, parts: &str) -> Result<bool, RefusalCode> {
    tx.query_row("SELECT EXISTS(SELECT 1 FROM json_each(?2) p WHERE json_extract(p.value,'$.kind')='attachment' AND NOT EXISTS(SELECT 1 FROM verified_inputs vi WHERE vi.message_id=?1 AND vi.body=json(p.value)))",params![message,parts],|r|r.get(0)).map_err(|_| RefusalCode::StorageUnavailable)
}
fn claim(
    tx: &Transaction<'_>,
    store: &Store,
    id: &str,
    work_id: &str,
    change: &str,
) -> Result<(), RefusalCode> {
    active(tx, store)?;
    let (message, channel, _, _, revision, state, _) =
        row(tx, id)?.ok_or(RefusalCode::Unavailable)?;
    if state != "waiting" && state != "held" {
        return Err(RefusalCode::Conflict);
    }
    let parts: String = tx
        .query_row(
            "SELECT parts FROM queue_snapshots WHERE queue_id=?1 AND revision=?2",
            params![id, revision],
            |r| r.get(0),
        )
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    let state = if missing(tx, &message, &parts)? {
        "pending_inputs"
    } else {
        "pending"
    };
    write(
        tx,
        "INSERT INTO work(id,message_id,channel_id,state,revision) VALUES(?1,?2,?3,?4,?5)",
        params![work_id, message, channel, state, change],
    )?;
    write(
        tx,
        "UPDATE queued_messages SET state='claimed',claimed_work_id=?2 WHERE id=?1 AND state IN ('waiting','held')",
        params![id, work_id],
    )?;
    Ok(())
}
impl Store {
    /// Starts the first follow-up of one finished work that has none waiting to
    /// be read. Looking and claiming are one step, so two readers cannot start
    /// two. Returns whether it started one.
    pub(crate) fn start_follow_up(
        &self,
        session: &Session,
        ids: impl FnOnce() -> Result<(String, String), RefusalCode>,
    ) -> Result<bool, RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let next: Option<(String, String)> = {
            let mut stmt = tx.prepare("SELECT q.id,w.channel_id FROM queued_messages q JOIN work w ON w.id=q.work_id WHERE q.state='waiting' AND w.state='finished' AND q.target_revision=w.revision AND NOT EXISTS(SELECT 1 FROM queued_messages e WHERE e.work_id=q.work_id AND e.state IN ('waiting','held') AND (e.position,e.rowid)<(q.position,q.rowid)) AND NOT EXISTS(SELECT 1 FROM queued_messages c JOIN work own ON own.id=c.claimed_work_id JOIN messages m ON m.id=c.message_id WHERE c.work_id=q.work_id AND c.state='claimed' AND m.interpreted=0 AND own.state!='stopped') ORDER BY q.rowid").map_err(|_| RefusalCode::StorageUnavailable)?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))
                .map_err(|_| RefusalCode::StorageUnavailable)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| RefusalCode::StorageUnavailable)?
                .into_iter()
                .find(|(_, channel)| session.grants.contains(channel))
        };
        let Some((entry, channel)) = next else {
            return Ok(false);
        };
        let (change, work) = ids()?;
        claim(&tx, self, &entry, &work, &change)?;
        write(
            &tx,
            "INSERT INTO changes(change_id,channel_id) VALUES(?1,?2)",
            params![change, channel],
        )?;
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)?;
        Ok(true)
    }
    pub fn claim_next_queued(
        &self,
        target: &str,
        ids: (String, String),
    ) -> Result<Option<String>, RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        active(&tx, self)?;
        let work: Option<(String, String, String)> = tx
            .query_row(
                "SELECT state,revision,channel_id FROM work WHERE id=?1",
                [target],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let (state, revision, channel) = work.ok_or(RefusalCode::Unavailable)?;
        tx.execute("UPDATE queued_messages SET state='held' WHERE work_id=?1 AND state='waiting' AND (target_revision!=?2 OR ?3 IN ('stopped','waiting','needs_permission'))",params![target,revision,state]).map_err(|_|RefusalCode::StorageUnavailable)?;
        if state != "finished" {
            tx.commit().map_err(|_| RefusalCode::StorageUnavailable)?;
            return Ok(None);
        }
        let next: Option<(String,String)>=tx.query_row("SELECT id,state FROM queued_messages WHERE work_id=?1 AND state IN ('waiting','held') ORDER BY position,rowid LIMIT 1",[target],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|_|RefusalCode::StorageUnavailable)?;
        let id = next.and_then(|(id, state)| if state == "waiting" { Some(id) } else { None });
        if let Some(id) = id {
            claim(&tx, self, &id, &ids.1, &ids.0)?;
            write(
                &tx,
                "INSERT INTO changes(change_id,channel_id) VALUES(?1,?2)",
                params![ids.0, channel],
            )?;
            tx.commit().map_err(|_| RefusalCode::StorageUnavailable)?;
            Ok(Some(id))
        } else {
            tx.commit().map_err(|_| RefusalCode::StorageUnavailable)?;
            Ok(None)
        }
    }
    pub fn edit_queued(
        &self,
        session: &Session,
        request: &EditQueued,
        ids: io::Result<(String, String)>,
        now: UnixMillis,
    ) -> Reply {
        match self.edit_inner(session, request, ids, now) {
            Ok(reply) => reply,
            Err(code) => Reply::refused(code),
        }
    }
    fn edit_inner(
        &self,
        session: &Session,
        request: &EditQueued,
        ids: io::Result<(String, String)>,
        now: UnixMillis,
    ) -> Result<Reply, RefusalCode> {
        let fingerprint = Sha256Fingerprint.fingerprint(
            &serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?,
        )?;
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let authority = ReadTx(&tx)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        if request.authority_generation != authority {
            return Err(RefusalCode::Expired);
        }
        if let Some((old, receipt)) = ReadTx(&tx)
            .receipt(&authority, &session.actor, &request.command_id)
            .map_err(|_| RefusalCode::StorageUnavailable)?
        {
            if !receipt
                .channel_id()
                .is_some_and(|channel| session.grants.iter().any(|grant| grant == channel))
            {
                return Err(RefusalCode::Unavailable);
            }
            return if old == fingerprint {
                Ok(Reply::Accepted {
                    protocol: PROTOCOL,
                    receipt,
                })
            } else {
                Err(RefusalCode::Conflict)
            };
        }
        let (message, channel, client, target, revision, state, claimed) =
            row(&tx, &request.queue_entry_id)?.ok_or(RefusalCode::Unavailable)?;
        if !session.grants.contains(&channel) {
            return Err(RefusalCode::Unavailable);
        }
        active(&tx, self)?;
        if state == "claimed" {
            return Ok(Reply::Started {
                protocol: PROTOCOL,
                code: RefusalCode::Conflict,
                started: true,
                work: json!({"workId":claimed}),
            });
        }
        if revision != request.expected_revision || state == "removed" {
            return Err(RefusalCode::Conflict);
        }
        let (change, work) = ids.map_err(|_| RefusalCode::StorageUnavailable)?;
        let parts: String = tx
            .query_row(
                "SELECT parts FROM queue_snapshots WHERE queue_id=?1 AND revision=?2",
                params![request.queue_entry_id, revision],
                |r| r.get(0),
            )
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let parts = match &request.change {
            QueueChange::ReplaceParts { parts } => serde_json::to_value(parts)
                .map_err(|_| RefusalCode::InvalidRequest)?
                .to_string(),
            _ => parts,
        };
        match &request.change {
            QueueChange::MoveBefore { queue_entry_id } => {
                if queue_entry_id == &request.queue_entry_id {
                    return Err(RefusalCode::Conflict);
                }
                let pos: Option<i64>=tx.query_row("SELECT position FROM queued_messages WHERE id=?1 AND work_id=?2 AND state IN ('waiting','held')",params![queue_entry_id,target],|r|r.get(0)).optional().map_err(|_|RefusalCode::StorageUnavailable)?;
                let pos = pos.ok_or(RefusalCode::Conflict)?;
                tx.execute("UPDATE queued_messages SET position=position+1 WHERE work_id=?1 AND position>=?2",params![target,pos]).map_err(|_|RefusalCode::StorageUnavailable)?;
                write(
                    &tx,
                    "UPDATE queued_messages SET position=?2 WHERE id=?1",
                    params![request.queue_entry_id, pos],
                )?;
            }
            QueueChange::MoveToEnd => {
                write(
                    &tx,
                    "UPDATE queued_messages SET position=(SELECT COALESCE(MAX(position),0)+1 FROM queued_messages WHERE work_id=?2) WHERE id=?1",
                    params![request.queue_entry_id, target],
                )?;
            }
            QueueChange::Remove => {
                write(
                    &tx,
                    "UPDATE queued_messages SET state='removed' WHERE id=?1",
                    [&request.queue_entry_id],
                )?;
            }
            QueueChange::SendNow => {
                claim(&tx, self, &request.queue_entry_id, &work, &change)?;
            }
            QueueChange::ReplaceParts { .. } => {
                inputs::link(&tx, &message, &parts)?;
            }
        }
        write(
            &tx,
            "INSERT INTO queue_snapshots(queue_id,revision,parts) VALUES(?1,?2,?3)",
            params![request.queue_entry_id, change, parts],
        )?;
        write(
            &tx,
            "UPDATE queued_messages SET revision=?2 WHERE id=?1 AND revision=?3",
            params![request.queue_entry_id, change, revision],
        )?;
        write(
            &tx,
            "INSERT INTO changes(change_id,channel_id) VALUES(?1,?2)",
            params![change, channel],
        )?;
        let frozen_parts: Value =
            serde_json::from_str(&parts).map_err(|_| RefusalCode::StorageUnavailable)?;
        let receipt = Receipt {
            command_id: request.command_id.clone(),
            change: change.clone(),
            message: Some(MessageRef {
                message_id: message,
                channel_id: channel,
                client_message_id: client,
            }),
            work: if matches!(request.change, QueueChange::SendNow) {
                vec![json!({"workId":work})]
            } else {
                vec![]
            },
            interpretation: "pending".into(),
            applied: None,
            held: None,
            draft: None,
            queue: vec![
                json!({"queueEntryId":request.queue_entry_id,"revision":change,"parts":frozen_parts}),
            ],
        };
        let body = serde_json::to_string(&receipt).map_err(|_| RefusalCode::StorageUnavailable)?;
        write(
            &tx,
            "INSERT INTO receipts(authority_generation,actor,command_id,fingerprint,body,created) VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                authority,
                session.actor,
                request.command_id,
                fingerprint,
                body,
                now.0 as i64
            ],
        )?;
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)?;
        Ok(Reply::Accepted {
            protocol: PROTOCOL,
            receipt,
        })
    }
}
