use super::*;
use sandy_core::protocol::{EditQueued, PROTOCOL, QueueChange, Reply};
use serde_json::json;

/// Message, channel, client id, the work it follows, revision and state.
type Row = (String, String, String, Option<String>, String, String);
fn row(tx: &Connection, id: &str) -> Result<Option<Row>, RefusalCode> {
    err(tx.query_row("SELECT q.message_id,m.channel_id,m.client_message_id,q.work_id,q.revision,q.state FROM queued_messages q JOIN messages m ON m.id=q.message_id WHERE q.id=?1", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional())
}
/// Puts a message behind the work it follows.
pub(super) fn add(
    tx: &Transaction<'_>,
    message: &str,
    channel: &str,
    target: &str,
    target_revision: &str,
    revision: &str,
) -> Result<String, RefusalCode> {
    let (current, state): (i64, String) = err(tx.query_row("SELECT w.revision,w.state FROM work w JOIN messages m ON m.id=w.message_id WHERE w.id=?1 AND m.channel_id=?2", [target, channel], |r| Ok((r.get(0)?, r.get(1)?))).optional())?.ok_or(RefusalCode::Unavailable)?;
    if current.to_string() != target_revision {
        return Err(RefusalCode::Conflict);
    }
    let state = if matches!(state.as_str(), "stopped" | "needs_permission") {
        "held"
    } else {
        "waiting"
    };
    let id = format!("queue_{message}");
    write(
        tx,
        "INSERT INTO queued_messages(id,message_id,work_id,revision,state,position) VALUES(?1,?2,?3,?4,?5,(SELECT COALESCE(MAX(position),0)+1 FROM queued_messages WHERE work_id=?3))",
        params![id, message, target, revision, state],
    )?;
    Ok(id)
}
/// Turns a waiting message into its job.
fn claim(
    tx: &Transaction<'_>,
    entry: &str,
    message: &str,
    work_id: &str,
) -> Result<(), RefusalCode> {
    write(
        tx,
        "UPDATE queued_messages SET state='claimed' WHERE id=?1 AND state IN ('waiting','held')",
        [entry],
    )?;
    add_work(tx, work_id, message)
}
impl Store {
    /// Starts the next follow-up of a finished job. Follow-ups of one job run
    /// one after another. Returns whether it started one.
    pub(crate) fn start_follow_up(&self, work_id: &str) -> Result<bool, RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let next: Option<(String, String)> = err(tx.query_row("SELECT q.id,q.message_id FROM queued_messages q LEFT JOIN work w ON w.id=q.work_id WHERE q.state='waiting' AND (q.work_id IS NULL OR w.state='finished') AND NOT EXISTS(SELECT 1 FROM queued_messages e WHERE e.work_id IS q.work_id AND e.state IN ('waiting','held') AND (e.position,e.rowid)<(q.position,q.rowid)) AND NOT EXISTS(SELECT 1 FROM queued_messages c JOIN work own ON own.message_id=c.message_id WHERE c.work_id IS q.work_id AND c.state='claimed' AND own.state NOT IN ('finished','stopped')) ORDER BY q.rowid LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional())?;
        let Some((entry, message)) = next else {
            return Ok(false);
        };
        claim(&tx, &entry, &message, work_id)?;
        err(tx.commit())?;
        Ok(true)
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
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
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
        let (message, channel, client, target, revision, state) =
            row(&tx, &request.queue_entry_id)?.ok_or(RefusalCode::Unavailable)?;
        if !session.grants.contains(&channel) {
            return Err(RefusalCode::Unavailable);
        }
        if state == "claimed" {
            return Ok(Reply::Started {
                protocol: PROTOCOL,
                code: RefusalCode::Conflict,
                started: true,
                work: json!({"workId":work_of(&tx, &message)?.map(|work| work["workId"].clone())}),
            });
        }
        if revision != request.expected_revision || state == "removed" {
            return Err(RefusalCode::Conflict);
        }
        let (change, work_id) = ids.map_err(|_| RefusalCode::StorageUnavailable)?;
        match &request.change {
            QueueChange::MoveBefore { queue_entry_id } => {
                if queue_entry_id == &request.queue_entry_id {
                    return Err(RefusalCode::Conflict);
                }
                let pos: Option<i64>=tx.query_row("SELECT position FROM queued_messages WHERE id=?1 AND work_id IS ?2 AND state IN ('waiting','held')",params![queue_entry_id,target],|r|r.get(0)).optional().map_err(|_|RefusalCode::StorageUnavailable)?;
                let pos = pos.ok_or(RefusalCode::Conflict)?;
                tx.execute("UPDATE queued_messages SET position=position+1 WHERE work_id IS ?1 AND position>=?2",params![target,pos]).map_err(|_|RefusalCode::StorageUnavailable)?;
                write(
                    &tx,
                    "UPDATE queued_messages SET position=?2 WHERE id=?1",
                    params![request.queue_entry_id, pos],
                )?;
            }
            QueueChange::MoveToEnd => {
                write(
                    &tx,
                    "UPDATE queued_messages SET position=(SELECT COALESCE(MAX(position),0)+1 FROM queued_messages WHERE work_id IS ?2) WHERE id=?1",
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
                claim(&tx, &request.queue_entry_id, &message, &work_id)?;
            }
            QueueChange::ReplaceParts { parts } => {
                let parts =
                    serde_json::to_string(parts).map_err(|_| RefusalCode::InvalidRequest)?;
                write(
                    &tx,
                    "UPDATE messages SET parts=?2 WHERE id=?1",
                    params![message, parts],
                )?;
            }
        }
        write(
            &tx,
            "UPDATE queued_messages SET revision=?2 WHERE id=?1 AND revision=?3",
            params![request.queue_entry_id, change, revision],
        )?;
        let work = if matches!(request.change, QueueChange::SendNow) {
            work_of(&tx, &message)?
                .map(|work| json!({"workId":work["workId"]}))
                .into_iter()
                .collect()
        } else {
            vec![]
        };
        let receipt = Receipt {
            command_id: request.command_id.clone(),
            change: change.clone(),
            message: Some(MessageRef {
                message_id: message,
                channel_id: channel,
                client_message_id: client,
            }),
            work,
            interpretation: "pending".into(),
            applied: None,
            held: None,
            draft: None,
            queue: vec![json!({"queueEntryId":request.queue_entry_id,"revision":change})],
        };
        keep_receipt(&tx, &authority, &session.actor, &fingerprint, &receipt, now)?;
        err(tx.commit())?;
        Ok(Reply::Accepted {
            protocol: PROTOCOL,
            receipt,
        })
    }
}
