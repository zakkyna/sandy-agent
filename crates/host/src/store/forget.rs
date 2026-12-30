//! Deleting one request for good.
use super::*;
use crate::agent::{made_name, split_name};
use crate::names::one_name;
use sandy_core::agent::RAN_WELL;
use sandy_core::protocol_control::ForgetRequest;
use std::time::Duration;

impl Store {
    /// Deletes a request, as [`remove`] does. The bytes on the disk go in `tidy`.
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
        let working = "SELECT EXISTS(SELECT 1 FROM work w JOIN messages m ON m.id=w.message_id WHERE m.channel_id=?1 AND w.state='running')";
        if err(tx.query_row(working, [channel], |r| r.get(0)))? {
            return Err(RefusalCode::Conflict);
        }
        err(remove(&tx, id, now))?;
        self.hook("forget_before_commit");
        self.untidy.store(true, Ordering::SeqCst);
        err(tx.commit())?;
        self.hook("forget_after_commit");
        if let Ok(mut last) = self.last_read.lock() {
            *last = None;
        }
        Ok(())
    }

    /// Whether deleted words may still stand on the disk. Whoever asks removes them,
    /// or says with [`Self::still_untidy`] that they are there.
    pub(crate) fn untidy(&self) -> bool {
        self.untidy.swap(false, Ordering::SeqCst)
    }
    pub(crate) fn still_untidy(&self) {
        self.untidy.store(true, Ordering::SeqCst);
    }

    /// Empties the log, whose old pages hold what was deleted. While something else
    /// reads the database it stays, and nobody waits for that.
    pub(crate) fn empty_log(&self) -> Result<(), RefusalCode> {
        let db = self.db()?;
        err(db.busy_timeout(Duration::ZERO))?;
        let emptied = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0));
        err(db.busy_timeout(BUSY))?;
        match emptied {
            Ok(false) => Ok(()),
            _ => Err(RefusalCode::StorageUnavailable),
        }
    }
}

/// Deletes a request with its answer, its files, its schedules and its ways, and what
/// newer jobs of the chat took from it, since those saw its words and could read its
/// files. One that is not over begins anew. One that is over keeps its answer, its
/// files, what it sent and which steps it took, but not what those steps held.
pub(crate) fn remove(db: &Connection, id: &str, now: UnixMillis) -> rusqlite::Result<()> {
    let list = |sql: &str, of: &str| -> rusqlite::Result<Vec<(String, String)>> {
        db.prepare(sql)?
            .query_map([of], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    };
    // The names of the files of the chat, and whether they go with the request.
    let named = "SELECT p.value->>'$.name',m.id=?1 FROM messages m,json_each(m.parts) p WHERE m.channel_id=(SELECT channel_id FROM messages WHERE id=?1) AND p.value->>'$.name' IS NOT NULL UNION SELECT f.name,w.message_id=?1 FROM files f JOIN work w ON w.id=f.work_id WHERE f.channel_id=(SELECT channel_id FROM messages WHERE id=?1)";
    // As the folder of a job has them, which takes no name that a disk refuses.
    let plain = |name: &str| one_name(&made_name(name));
    let named: Vec<(String, bool)> = db
        .prepare(named)?
        .query_map([id], |r| Ok((plain(&r.get::<_, String>(0)?), r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    // Whether a job took it from a file that stays. Jobs note files by their names
    // only, so what cannot be told apart counts as deleted.
    let stays = |file: &String| {
        let file = plain(file.rsplit('/').next().unwrap_or(file));
        let mut its = named.iter().filter(|(name, _)| same_file(name, &file));
        its.next().is_some_and(|(_, goes)| !goes) && its.all(|(_, goes)| !goes)
    };
    let newer = "SELECT w.id,w.state FROM messages gone JOIN messages m ON m.channel_id=gone.channel_id AND m.seq>gone.seq JOIN work w ON w.message_id=m.id WHERE gone.id=?1";
    for (job, state) in list(newer, id)? {
        let over = matches!(&*state, "finished" | "stopped");
        // A later preview may repeat the deleted words. Keep only the status.
        sends::cancel(db, &job, now)?;
        db.execute(
            "UPDATE simulated_sends SET shown=NULL WHERE work_id=?1",
            [&job],
        )?;
        setups::cancel(db, &job)?;
        // A no still holds, but not the words it was said of. A yes is asked for
        // again. What was sent is noted with the calls.
        db.execute(
            "DELETE FROM questions WHERE work_id=?1 AND answer IS NOT 'no'",
            [&job],
        )?;
        db.execute("UPDATE questions SET exact=id,shown=json_remove(json_replace(shown,'$.words','','$.address',''),'$.carries','$.file','$.sends') WHERE work_id=?1 AND (?2 OR kind IN ('search','change'))", params![job, over])?;
        if !over {
            questions::keep_sent(db, &job)?;
            db.execute(
                "DELETE FROM steps WHERE work_id=?1 AND NOT (speaker='sandy' AND keep IS ?2)",
                [&*job, journal::SENT],
            )?;
            // It proposes them again. One that the person turned on or kept is theirs.
            db.execute("DELETE FROM schedules WHERE turned_on=0 AND message_id=(SELECT message_id FROM work WHERE id=?1)", [&job])?;
            db.execute("DELETE FROM ways WHERE kept=0 AND message_id=(SELECT message_id FROM work WHERE id=?1)", [&job])?;
            db.execute(
                "DELETE FROM remembered WHERE message_id=(SELECT message_id FROM work WHERE id=?1)",
                [&job],
            )?;
            db.execute("UPDATE work SET state=IIF(state='needs_permission','pending',state),revision=revision+1 WHERE id=?1", [&job])?;
            continue;
        }
        let answer = "SELECT MAX(seq) FROM steps WHERE work_id=?1 AND speaker='brain' AND COALESCE(keep,'') NOT IN (?2,?3,?4) AND (SELECT state FROM work WHERE id=?1)='finished'";
        let marks = [&*job, journal::COMPARE, journal::LOOKED, journal::FOUND];
        let answer: Option<i64> = db.query_row(answer, marks, |r| r.get(0))?;
        // The reads of other files stay, so that their words can still be found.
        let reads = format!(
            "SELECT step,ordinal,files,unread,{} FROM calls WHERE work_id=?1 AND tool='read_file'",
            questions::ASKED_FOR
        );
        type Read = (i64, i64, String, String, i64);
        let reads: Vec<Read> = db
            .prepare(&reads)?
            .query_map([&job], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<Result<_, _>>()?;
        let mut kept = Vec::new();
        for (step, ordinal, files, unread, asked) in reads {
            let names = |list: &str| serde_json::from_str::<Vec<String>>(list).unwrap_or_default();
            let files = [names(&files), names(&unread)].concat();
            if files.len() as i64 == asked && files.iter().all(stays) {
                kept.push([step, ordinal]);
            }
        }
        let kept = serde_json::json!(kept).to_string();
        db.execute("DELETE FROM pictures WHERE work_id=?1 AND json_array(step,call) NOT IN (SELECT value FROM json_each(?2))", [&job, &kept])?;
        let compared =
            "SELECT id,changed->>'$.against' FROM files WHERE work_id=?1 AND changed IS NOT NULL";
        for (file, against) in list(compared, &job)? {
            if !stays(&against) {
                db.execute("UPDATE files SET changed=NULL WHERE id=?1", [&file])?;
            }
        }
        db.execute("UPDATE calls SET arguments=IIF(files='[]' AND unread<>'[]','{\"path\":\"attached/\"}','{}'),outcome=CASE WHEN outcome IS NULL THEN NULL WHEN substr(outcome,1,length(?2))=?2 THEN ?2 ELSE '' END WHERE work_id=?1 AND json_array(step,ordinal) NOT IN (SELECT value FROM json_each(?3))", [&*job, RAN_WELL, &kept])?;
        db.execute("DELETE FROM steps WHERE work_id=?1 AND seq IS NOT ?2 AND NOT (speaker='sandy' AND keep IN (?3,?4,?5)) AND NOT EXISTS(SELECT 1 FROM calls WHERE work_id=?1 AND step=seq)", params![job, answer, journal::SENT, journal::LEFT_OUT, journal::NO_CLOSING])?;
        // What a brain keeps for itself repeats its words.
        db.execute("UPDATE steps SET say=IIF(seq IS ?2,say,''),keep=IIF(keep IN (?3,?4,?5,?6),keep,NULL) WHERE work_id=?1 AND speaker='brain'", params![job, answer, journal::COMPARE, journal::LOOKED, journal::FOUND, journal::AS_IT_IS])?;
    }
    // Drop waiting copies whenever the original is forgotten, also on restore.
    // Only the original goes on the permanent list. A run still waiting in one
    // backup can already have an answer in another.
    db.execute(
        "DELETE FROM messages WHERE id IN (
             SELECT m.id FROM messages gone
             JOIN messages m ON m.channel_id=gone.channel_id AND m.actor=gone.actor AND m.seq>gone.seq
             JOIN work w ON w.message_id=m.id
             LEFT JOIN schedules s ON s.id=m.clock->>'schedule'
             WHERE gone.id=?1 AND COALESCE(s.message_id,m.clock->>'origin')=gone.id
             AND w.state NOT IN ('finished','stopped')
         )",
        [id],
    )?;
    db.execute("INSERT OR IGNORE INTO forgotten(id,client_message_id,at) SELECT id,client_message_id,?2 FROM messages WHERE id=?1", params![id, now.0 as i64])?;
    db.execute("DELETE FROM schedules WHERE message_id=?1", [id])?;
    db.execute("DELETE FROM ways WHERE message_id=?1", [id])?;
    db.execute("DELETE FROM remembered WHERE message_id=?1", [id])?;
    db.execute(
        "INSERT OR IGNORE INTO simulation_warnings(channel_id)
         SELECT s.channel_id FROM simulated_sends s JOIN work w ON w.id=s.work_id
         WHERE w.message_id=?1 AND s.status='uncertain'",
        [id],
    )?;
    db.execute("DELETE FROM messages WHERE id=?1", [id])?;
    Ok(())
}

/// Whether `file`, as a job noted it, can be the file `name`: the second one of a
/// name has a number behind it.
fn same_file(name: &str, file: &str) -> bool {
    let ((stem, ending), (noted, noted_ending)) = (split_name(name), split_name(file));
    let numbered = |rest: &str| rest.is_empty() || rest.starts_with(" (");
    ending == noted_ending && noted.strip_prefix(stem).is_some_and(numbered)
}
