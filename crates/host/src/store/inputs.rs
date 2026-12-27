use super::*;
use sandy_core::protocol::PutInput;

/// Whether a file the message names has not arrived: from the same person, with
/// the same item, version and content.
pub(super) fn missing(db: &Connection, message: &str) -> Result<bool, RefusalCode> {
    err(db.query_row("SELECT EXISTS(SELECT 1 FROM messages m, json_each(m.parts) p WHERE m.id=?1 AND json_extract(p.value,'$.kind')='attachment' AND NOT EXISTS(SELECT 1 FROM inputs i WHERE i.actor=m.actor AND i.item_id=json_extract(p.value,'$.itemId') AND i.version=json_extract(p.value,'$.version') AND 'sha256:'||i.digest=json_extract(p.value,'$.digest')))", [message], |r| r.get(0)))
}

impl Store {
    /// Checks that this session may upload, and returns the size and digest of
    /// the file already stored under this item and version.
    pub(crate) fn input(
        &self,
        session: &Session,
        request: &PutInput,
    ) -> Result<Option<(u64, String)>, RefusalCode> {
        self.authorize(session, &request.authority_generation)?;
        err(self
            .db()?
            .query_row(
                "SELECT size,digest FROM inputs WHERE actor=?1 AND item_id=?2 AND version=?3",
                params![session.actor, request.item_id, request.version],
                |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?)),
            )
            .optional())
    }
    /// Records a stored file and lets the jobs that waited for it go on.
    pub(crate) fn record_input(
        &self,
        actor: &str,
        request: &PutInput,
        digest: &str,
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        write(
            &tx,
            "INSERT OR REPLACE INTO inputs(actor,item_id,version,size,digest,created) VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                actor,
                request.item_id,
                request.version,
                request.size as i64,
                digest,
                now.0 as i64
            ],
        )?;
        let waiting: Vec<(String, String)> = {
            let mut statement =
                err(tx.prepare("SELECT id,message_id FROM work WHERE state='pending_inputs'"))?;
            err(err(statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?))))?.collect())?
        };
        for (work, message) in waiting {
            if !missing(&tx, &message)? {
                write(&tx, "UPDATE work SET state='pending' WHERE id=?1", [work])?;
            }
        }
        self.hook("before_input_commit");
        err(tx.commit())
    }
}
