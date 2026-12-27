//! Deleting one request for good.
use super::*;
use sandy_core::protocol_control::ForgetRequest;

impl Store {
    /// Deletes a request with its answer, its files and its schedules. Jobs of the
    /// chat that are not over begin anew, since their steps may repeat its words.
    /// The bytes on the disk go in [`Self::tidy`].
    pub(crate) fn forget(
        &self,
        session: &Session,
        request: &ForgetRequest,
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let (id, channel) = (&request.message_id, &request.channel_id);
        if !session.grants.contains(channel) {
            return Err(RefusalCode::Unavailable);
        }
        let found: Option<bool> = err(tx
            .query_row(
                "SELECT channel_id=?2 AND actor=?3 FROM messages WHERE id=?1",
                params![id, channel, session.actor],
                |r| r.get(0),
            )
            .optional())?;
        match found {
            // It is gone already.
            None => return Ok(()),
            Some(false) => return Err(RefusalCode::Unavailable),
            Some(true) => {}
        }
        let jobs: Vec<(String, String)> = {
            let mut open = err(tx.prepare("SELECT w.id,w.state FROM work w JOIN messages m ON m.id=w.message_id WHERE m.channel_id=?1 AND w.state NOT IN ('finished','stopped')"))?;
            err(err(open.query_map([channel], |r| Ok((r.get(0)?, r.get(1)?))))?.collect())?
        };
        if jobs.iter().any(|(_, state)| state == "running") {
            return Err(RefusalCode::Conflict);
        }
        for (job, _) in &jobs {
            err(questions::keep_sent(&tx, job))?;
            err(tx.execute(
                "DELETE FROM steps WHERE work_id=?1 AND NOT (speaker='sandy' AND keep IS ?2)",
                params![job, journal::SENT],
            ))?;
            err(tx.execute(
                "DELETE FROM questions WHERE work_id=?1 AND answer IS NULL",
                [job],
            ))?;
            err(tx.execute("UPDATE work SET state=IIF(state='needs_permission','pending',state),revision=revision+1 WHERE id=?1", [job]))?;
        }
        err(tx.execute("DELETE FROM schedules WHERE message_id=?1", [id]))?;
        err(tx.execute("DELETE FROM messages WHERE id=?1", [id]))?;
        write(
            &tx,
            "INSERT INTO forgotten(id,at) VALUES(?1,?2)",
            params![id, now.0 as i64],
        )?;
        self.hook("forget_before_commit");
        self.untidy.store(true, Ordering::SeqCst);
        err(tx.commit())?;
        self.hook("forget_after_commit");
        if let Ok(mut last) = self.last_read.lock() {
            *last = None;
        }
        Ok(())
    }

    /// Whether deleted words may still stand on the disk.
    pub(crate) fn untidy(&self) -> bool {
        self.untidy.load(Ordering::SeqCst)
    }

    /// Empties the log, whose old pages hold what was deleted. While something else
    /// reads the database it stays, and this is tried again.
    pub(crate) fn empty_log(&self) -> Result<(), RefusalCode> {
        let sql = "PRAGMA wal_checkpoint(TRUNCATE)";
        let busy: bool = err(self.db()?.query_row(sql, [], |r| r.get(0)))?;
        self.untidy.store(busy, Ordering::SeqCst);
        Ok(())
    }
}
