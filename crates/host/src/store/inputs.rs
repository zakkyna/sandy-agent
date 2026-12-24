use super::*;
use sandy_core::protocol::PutInput;

/// Marks the attachments of a message that have arrived from the same person,
/// with the same item, version and content. True when one was new.
pub(super) fn link(tx: &Connection, message: &str, parts: &str) -> Result<bool, RefusalCode> {
    let linked = tx.execute("INSERT OR IGNORE INTO verified_inputs(message_id,body) SELECT m.id,json(p.value) FROM messages m, json_each(?2) p WHERE m.id=?1 AND json_extract(p.value,'$.kind')='attachment' AND EXISTS(SELECT 1 FROM inputs i WHERE i.actor=m.actor AND i.item_id=json_extract(p.value,'$.itemId') AND i.version=json_extract(p.value,'$.version') AND 'sha256:'||i.digest=json_extract(p.value,'$.digest'))", params![message, parts]).map_err(|_| RefusalCode::StorageUnavailable)?;
    tx.execute("UPDATE message_parts SET attachment_state='available' WHERE message_id=?1 AND attachment_state='attached_not_transferred' AND json(body) IN (SELECT body FROM verified_inputs WHERE message_id=?1)", [message]).map_err(|_| RefusalCode::StorageUnavailable)?;
    Ok(linked > 0)
}

/// Lets a started follow-up run once every file of it is here.
pub(super) fn release_claimed(tx: &Connection, message: &str) -> Result<(), RefusalCode> {
    let parts: Option<String> = tx.query_row("SELECT s.parts FROM queued_messages q JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE q.message_id=?1 AND q.state='claimed'", [message], |r| r.get(0)).optional().map_err(|_| RefusalCode::StorageUnavailable)?;
    if let Some(parts) = parts
        && !queue::missing(tx, message, &parts)?
    {
        tx.execute("UPDATE work SET state='pending' WHERE id=(SELECT claimed_work_id FROM queued_messages WHERE message_id=?1 AND state='claimed') AND state='pending_inputs'", [message]).map_err(|_| RefusalCode::StorageUnavailable)?;
    }
    Ok(())
}

impl Store {
    /// Checks that this session may upload, and returns the size and digest of
    /// the file already stored under this item and version.
    pub(crate) fn input(
        &self,
        session: &Session,
        request: &PutInput,
    ) -> Result<Option<(u64, String)>, RefusalCode> {
        let db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let authority = ReadTx(&db)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        if request.authority_generation != authority {
            return Err(RefusalCode::Expired);
        }
        queue::active(&db, self)?;
        db.query_row(
            "SELECT size,digest FROM inputs WHERE actor=?1 AND item_id=?2 AND version=?3",
            params![session.actor, request.item_id, request.version],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?)),
        )
        .optional()
        .map_err(|_| RefusalCode::StorageUnavailable)
    }
    /// Records a stored file and links the messages that were waiting for it.
    pub(crate) fn record_input(
        &self,
        actor: &str,
        request: &PutInput,
        digest: &str,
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
        queue::active(&tx, self)?;
        write(
            &tx,
            "INSERT INTO inputs(actor,item_id,version,name,size,digest,created) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                actor,
                request.item_id,
                request.version,
                request.name,
                request.size as i64,
                digest,
                now.0 as i64
            ],
        )?;
        let waiting = {
            let mut stmt = tx.prepare("SELECT id,channel_id,json_extract(body,'$.parts') FROM messages WHERE actor=?1 AND interpreted=0 UNION ALL SELECT m.id,m.channel_id,s.parts FROM messages m JOIN queued_messages q ON q.message_id=m.id JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE m.actor=?1 AND m.interpreted=0").map_err(|_| RefusalCode::StorageUnavailable)?;
            stmt.query_map([actor], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(|_| RefusalCode::StorageUnavailable)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| RefusalCode::StorageUnavailable)?
        };
        let mut touched = std::collections::BTreeSet::new();
        for (message, channel, parts) in waiting {
            if link(&tx, &message, &parts)? {
                release_claimed(&tx, &message)?;
                touched.insert(channel);
            }
        }
        attempts::changes_in(&tx, &touched, change)?;
        self.hook("before_input_commit");
        tx.commit().map_err(|_| RefusalCode::StorageUnavailable)
    }
}
