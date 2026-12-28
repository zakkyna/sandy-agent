//! What the person lets Sandy do by the clock.
use super::journal::Job;
use super::*;
use sandy_core::policy::clock::{Days, Moment, next};
use sandy_core::protocol::{DraftRef, PROTOCOL};

/// The free steps of a day are not enough for more.
const AT_MOST: i64 = 10;

#[derive(Clone, Debug)]
pub struct Schedule {
    pub id: String,
    pub channel: String,
    pub message_id: String,
    pub actor: String,
    pub text: String,
    pub language: Option<String>,
    pub at: String,
    pub days: String,
    pub turned_on: bool,
    pub next: Option<String>,
    pub left_out: Option<String>,
}

/// The schedules of `which`, oldest first.
fn read(db: &Connection, which: &str, value: &str) -> Result<Vec<(Schedule, Days)>, RefusalCode> {
    let mut statement = err(db.prepare(&format!("SELECT id,channel_id,actor,text,language,at,days,turned_on,next,left_out,message_id FROM schedules WHERE {which} ORDER BY rowid")))?;
    let rows = err(statement.query_map([value], |r| {
        Ok(Schedule {
            id: r.get(0)?,
            channel: r.get(1)?,
            actor: r.get(2)?,
            text: r.get(3)?,
            language: r.get(4)?,
            at: r.get(5)?,
            days: r.get(6)?,
            turned_on: r.get(7)?,
            next: r.get(8)?,
            left_out: r.get(9)?,
            message_id: r.get(10)?,
        })
    }))?;
    rows.map(|row| {
        let row = err(row)?;
        let days = row.days.parse();
        Ok((row, days.map_err(|_| RefusalCode::StorageUnavailable)?))
    })
    .collect()
}

impl Store {
    /// Keeps what Sandy proposes in a job. The same twice is one proposal. A time
    /// that never comes is refused. Only the worker that still holds the job can propose.
    pub(crate) fn offer(
        &self,
        job: &Job,
        (text, at, days): (&str, &str, &str),
        now: Moment,
    ) -> Result<Option<()>, RefusalCode> {
        let comes = days.parse().ok().and_then(|days| next(at, days, now));
        if comes.is_none()
            || !(1..=2000).contains(&text.chars().count())
            || text
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err(RefusalCode::InvalidRequest);
        }
        let work = &job.id;
        let id = format!(
            "sch_{}",
            migrate::digest(&format!("{work} {at} {days} {text}"))
        );
        self.change(job, |tx| {
            err(tx.execute("INSERT INTO schedules(id,channel_id,message_id,actor,language,text,at,days) SELECT ?2,m.channel_id,m.id,m.actor,m.output_language,?3,?4,?5 FROM work w JOIN messages m ON m.id=w.message_id WHERE w.id=?1 ON CONFLICT(id) DO NOTHING", params![work, id, text, at, days]))?;
            Ok(())
        })
    }
    pub fn turn_on(&self, id: &str, now: Moment) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let found = read(&tx, "id=?1", id)?.pop();
        let (schedule, days) = found.ok_or(RefusalCode::Unavailable)?;
        if schedule.turned_on {
            return Ok(());
        }
        let on: i64 = err(tx.query_row("SELECT SUM(turned_on) FROM schedules", [], |r| r.get(0)))?;
        let first = next(&schedule.at, days, now);
        let (true, Some(first)) = (on < AT_MOST, first) else {
            return Err(RefusalCode::Conflict);
        };
        write(
            &tx,
            "UPDATE schedules SET turned_on=1,next=?2 WHERE id=?1",
            params![id, first.to_string()],
        )?;
        err(tx.commit())
    }
    pub fn turn_off(&self, id: &str) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        write(
            &tx,
            "UPDATE schedules SET turned_on=0,next=NULL WHERE id=?1",
            [id],
        )?;
        err(tx.commit())
    }
    pub fn delete(&self, id: &str) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        // Older clocks recorded only the schedule. Keep the link to the request
        // in case the person deletes that too while a run is still waiting.
        err(tx.execute(
            "UPDATE messages SET clock=json_set(clock,'$.origin',(SELECT message_id FROM schedules WHERE id=?1))
             WHERE clock->>'schedule'=?1 AND clock->>'origin' IS NULL",
            [id],
        ))?;
        write(&tx, "DELETE FROM schedules WHERE id=?1", [id])?;
        err(tx.commit())
    }
    pub(crate) fn schedule(&self, id: &str) -> Result<Option<Schedule>, RefusalCode> {
        Ok(read(&*self.db()?, "id=?1", id)?
            .pop()
            .map(|(schedule, _)| schedule))
    }
    pub fn schedules(&self, channel: &str) -> Result<Vec<Schedule>, RefusalCode> {
        let found = read(&*self.db()?, "channel_id=?1", channel)?;
        Ok(found.into_iter().map(|(schedule, _)| schedule).collect())
    }
    /// Whether something is still to come by the clock.
    pub fn planned(&self) -> Result<bool, RefusalCode> {
        let any = "SELECT EXISTS(SELECT 1 FROM schedules WHERE turned_on=1)";
        err(self.db()?.query_row(any, [], |r| r.get(0)))
    }
    /// Sends the message of each schedule whose time has come. Of several times
    /// that were missed only the last counts. The next time is set together with
    /// the message, so that nothing can send it twice.
    pub fn due(&self, now: UnixMillis) -> Result<(), RefusalCode> {
        let local = crate::local(now);
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        // Nothing planned has no next time.
        for (schedule, days) in read(&tx, "turned_on=?1", "1")? {
            let Schedule { id, at, .. } = &schedule;
            let after = |time| next(at, days, time);
            if !matches!(days, Days::Date(..))
                && let (Some(current), Some(corrected)) = (schedule.next.as_deref(), after(local))
                && current > corrected.to_string().as_str()
            {
                write(
                    &tx,
                    "UPDATE schedules SET next=?2 WHERE id=?1",
                    params![id, corrected.to_string()],
                )?;
                continue;
            }
            let first = schedule.next.as_deref().and_then(|next| next.parse().ok());
            let mut planned: Moment = first.ok_or(RefusalCode::StorageUnavailable)?;
            if planned > local {
                continue;
            }
            let mut missed = 0u32;
            while let Some(later) = after(planned).filter(|later| *later <= local) {
                planned = later;
                missed += 1;
            }
            let before: bool = err(tx.query_row("SELECT EXISTS(SELECT 1 FROM messages m JOIN work w ON w.message_id=m.id WHERE m.clock->>'schedule'=?1 AND (w.state IN ('pending','running','interrupted','needs_permission','pending_inputs','paused') OR w.state='needs_review' AND (w.go_on_at IS NOT NULL OR w.trouble IN ('needs_brain','signed_out'))))", [id], |r| r.get(0)))?;
            write(
                &tx,
                "UPDATE schedules SET next=?2,turned_on=?2 IS NOT NULL,left_out=IIF(?3,?4,left_out) WHERE id=?1",
                params![
                    id,
                    after(local).map(|next| next.to_string()),
                    before,
                    planned.to_string()
                ],
            )?;
            if !before {
                self.send(&tx, schedule, planned, local, now, missed)?;
            }
        }
        self.hook("clock_before_commit");
        err(tx.commit())?;
        self.hook("clock_after_commit");
        Ok(())
    }
    fn send(
        &self,
        tx: &Transaction<'_>,
        schedule: Schedule,
        planned: Moment,
        local: Moment,
        now: UnixMillis,
        missed: u32,
    ) -> Result<(), RefusalCode> {
        let mut clock = serde_json::json!({
            "schedule": schedule.id, "origin": schedule.message_id,
            "planned": planned.to_string(), "sent": local.to_string()
        });
        if missed > 0 {
            clock["missed"] = missed.into();
        }
        let key = migrate::digest(&format!("{} {planned}", schedule.id));
        let request = SubmitMessage {
            protocol: PROTOCOL,
            operation: "SubmitMessage".into(),
            command_id: String::new(),
            authority_generation: String::new(),
            channel_id: schedule.channel,
            client_message_id: format!("clock_{key}"),
            draft: DraftRef {
                draft_id: String::new(),
                revision: String::new(),
            },
            parts: vec![MessagePart::Text {
                text: schedule.text,
                marks: Vec::new(),
            }],
            reply_to: None,
            output_language: schedule.language,
            intent: None,
            research: None,
            pace: None,
            review: None,
            guest: None,
        };
        // The clock of the computer was set back. The person may have deleted it.
        let sent: bool = err(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM messages WHERE actor=?1 AND client_message_id=?2) OR EXISTS(SELECT 1 FROM forgotten WHERE client_message_id=?2)",
            [&schedule.actor, &request.client_message_id],
            |r| r.get(0),
        ))?;
        if sent {
            return Ok(());
        }
        let ids = (&*format!("msg_{key}"), &*format!("wrk_{key}"));
        let fingerprint = message_fingerprint(&request)?;
        insert_message(tx, self, &schedule.actor, &request, &fingerprint, ids, now)?;
        write(
            tx,
            "UPDATE messages SET clock=?2 WHERE id=?1",
            params![ids.0, clock.to_string()],
        )
    }
    /// When a job was planned, when the clock sent its message.
    pub(crate) fn planned_for(&self, work: &str) -> Result<Option<String>, RefusalCode> {
        let db = self.db()?;
        err(db.query_row("SELECT m.clock->>'planned' FROM messages m JOIN work w ON w.message_id=m.id WHERE w.id=?1", [work], |r| r.get(0)))
    }
}
