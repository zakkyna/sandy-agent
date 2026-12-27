//! One question and at most one handoff to a local simulator per request.
mod history;
use super::journal::Job;
use super::*;
pub(crate) use history::restore_history;
use sandy_core::policy::internet::Answer;
use sandy_core::policy::simulation::{Preview, SimulatedSend, Simulation, Status, VALID_MS};
use sandy_core::ports::IdSource;

pub(crate) const TOOL: &str = "simulate_send";

pub(super) fn cancel(db: &Connection, work: &str, now: UnixMillis) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE simulated_sends SET status='canceled',at=?2
         WHERE work_id=?1 AND status IN ('waiting','queued')",
        params![work, now.0 as i64],
    )?;
    Ok(())
}

pub(super) fn abandon(db: &Connection, work: &str) -> rusqlite::Result<()> {
    db.execute("UPDATE simulated_sends SET status='canceled' WHERE work_id=?1 AND status IN ('waiting','queued')", [work])?;
    Ok(())
}

fn held(db: &Connection) -> Result<bool, RefusalCode> {
    err(
        db.query_row("SELECT held FROM send_checkpoint WHERE id=1", [], |r| {
            r.get(0)
        }),
    )
}

fn uncertain(db: &Connection, channel: &str) -> Result<bool, RefusalCode> {
    err(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM simulated_sends WHERE channel_id=?1 AND status='uncertain'
          UNION ALL SELECT 1 FROM simulation_warnings WHERE channel_id=?1)",
        [channel],
        |r| r.get(0),
    ))
}

fn preview(shown: &str) -> Result<Preview, RefusalCode> {
    let Simulation::Send(p) =
        serde_json::from_str(shown).map_err(|_| RefusalCode::StorageUnavailable)?;
    Ok(p)
}

/// Fix the question to this actor, channel, job, call, revision, exact words
/// and files. A user edit affects the preview only, not the AI's conversation.
struct At<'a> {
    work: &'a str,
    step: i64,
    ordinal: i64,
}

impl At<'_> {
    fn binding(&self, db: &Connection, id: &str, shown: &str) -> Result<String, RefusalCode> {
        let sql = "SELECT json_array(s.id,s.ownership_generation,s.authority_generation,m.channel_id,
                        m.actor,w.id,w.revision,c.step,c.ordinal,c.tool,c.arguments,?4,?5)
                 FROM calls c JOIN work w ON w.id=c.work_id JOIN messages m ON m.id=w.message_id,workspace s
                 WHERE c.work_id=?1 AND c.step=?2 AND c.ordinal=?3 AND c.kind='send' AND c.tool=?6
                       AND m.clock IS NULL AND s.activation='active'";
        let data: String = err(db.query_row(
            sql,
            params![self.work, self.step, self.ordinal, id, shown, TOOL],
            |r| r.get(0),
        ))?;
        Ok(migrate::digest(&data))
    }

    fn ask(
        &self,
        tx: &Transaction<'_>,
        id: &str,
        mut p: Preview,
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        let channel: String = err(tx.query_row(
            "SELECT m.channel_id FROM messages m JOIN work w ON w.message_id=m.id WHERE w.id=?1",
            [self.work],
            |r| r.get(0),
        ))?;
        p.may_have_sent = uncertain(tx, &channel)?;
        p.expires_at = now.0.saturating_add(VALID_MS);
        let shown =
            serde_json::to_string(&Simulation::Send(p)).map_err(|_| RefusalCode::InvalidRequest)?;
        let binding = self.binding(tx, id, &shown)?;
        write(
            tx,
            "INSERT INTO simulated_sends(id,work_id,channel_id,step,ordinal,shown,binding,at,status)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'waiting')",
            params![
                id,
                self.work,
                channel,
                self.step,
                self.ordinal,
                shown,
                binding,
                now.0 as i64
            ],
        )?;
        write(
            tx,
            "UPDATE work SET state='needs_permission' WHERE id=?1",
            [self.work],
        )
    }
}

pub(super) fn decide(
    tx: &Transaction<'_>,
    response: Response<'_>,
    change: &str,
    now: UnixMillis,
) -> Result<(), RefusalCode> {
    match response {
        Response::Answer(r) if r.answer == Answer::No => write(
            tx,
            "UPDATE simulated_sends SET status='declined',at=?2 WHERE id=?1 AND status='waiting'",
            params![r.question_id, now.0 as i64],
        ),
        Response::Answer(r) => apply(tx, &r.question_id, Decision::Approve, now),
        Response::Revise(r) => apply(
            tx,
            &r.question_id,
            Decision::Replace {
                next: format!("sim_{change}"),
                text: Some(&r.text),
            },
            now,
        ),
    }
}

enum Decision<'a> {
    Approve,
    Replace { next: String, text: Option<&'a str> },
}

fn apply(
    tx: &Transaction<'_>,
    id: &str,
    decision: Decision<'_>,
    now: UnixMillis,
) -> Result<(), RefusalCode> {
    if held(tx)? {
        return Err(RefusalCode::Unavailable);
    }
    type Waiting = (String, i64, i64, String, String, String);
    let (work, step, ordinal, shown, binding, channel): Waiting = err(tx.query_row(
        "SELECT work_id,step,ordinal,shown,binding,channel_id
         FROM simulated_sends WHERE id=?1 AND status='waiting'",
        [id],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        },
    ))?;
    let at = At {
        work: &work,
        step,
        ordinal,
    };
    if at.binding(tx, id, &shown)? != binding {
        return Err(RefusalCode::Conflict);
    }
    let mut p = preview(&shown)?;
    if let Decision::Replace { next, text } = decision {
        if let Some(text) = text {
            p.text = text.into();
        }
        write(
            tx,
            "UPDATE simulated_sends SET status='superseded',shown=NULL WHERE id=?1",
            [id],
        )?;
        return at.ask(tx, &next, p, now);
    }
    if p.expires_at <= now.0 {
        return Err(RefusalCode::Expired);
    }
    if !p.may_have_sent && uncertain(tx, &channel)? {
        return Err(RefusalCode::Conflict);
    }
    write(
        tx,
        "UPDATE simulated_sends SET status='queued',at=?2 WHERE id=?1",
        params![id, now.0 as i64],
    )
}

/// Another job lost its receipt. A question still visible on a second screen
/// must be shown again, with its own warning and its own new ID.
fn refresh_warnings(
    tx: &Transaction<'_>,
    ids: &dyn IdSource,
    now: UnixMillis,
) -> Result<(), RefusalCode> {
    if held(tx)? {
        return Ok(());
    }
    let waiting: Vec<(String, String)> = {
        let mut query = err(tx.prepare(
            "SELECT id,channel_id FROM simulated_sends
             WHERE status='waiting' AND shown->>'$.mayHaveSent'=0",
        ))?;
        err(err(query.query_map([], |r| Ok((r.get(0)?, r.get(1)?))))?.collect())?
    };
    for (id, channel) in waiting {
        if uncertain(tx, &channel)? {
            let next = ids
                .id("sim_")
                .map_err(|_| RefusalCode::StorageUnavailable)?;
            apply(tx, &id, Decision::Replace { next, text: None }, now)?;
        }
    }
    Ok(())
}

pub(crate) enum Plan {
    Waiting,
    Refused(&'static str),
    Claimed(Claim),
}

pub(crate) struct Claim {
    id: String,
    at: u64,
    digest: String,
    expires: u64,
}

impl Store {
    pub(crate) fn send_held(&self) -> Result<bool, RefusalCode> {
        held(&*self.db()?)
    }

    /// A receipt can be durable before its outcome has reached the agent.
    /// Reading it is the only operation allowed for a begun simulation.
    pub(crate) fn prior_send(
        &self,
        job: &Job,
        step: i64,
        ordinal: i64,
    ) -> Result<Status, RefusalCode> {
        let db = self.db()?;
        let status: Option<String> = err(db
            .query_row(
                "SELECT status FROM simulated_sends
                 WHERE work_id=?1 AND step=?2 AND ordinal=?3 AND status<>'superseded'",
                params![job.id, step, ordinal],
                |r| r.get(0),
            )
            .optional())?;
        Ok(match status.as_deref() {
            Some("accepted") => Status::Accepted,
            Some("canceled") => Status::Canceled,
            _ => Status::Uncertain,
        })
    }

    pub(crate) fn simulations(
        &self,
        channel: &str,
    ) -> Result<(Vec<SimulatedSend>, bool), RefusalCode> {
        let db = self.db()?;
        let mut query = err(db.prepare(
            "SELECT w.message_id,s.id,s.at,s.status,s.shown
             FROM simulated_sends s LEFT JOIN work w ON w.id=s.work_id
             WHERE s.channel_id=?1 AND status IN ('declined','canceled','uncertain','accepted')
             ORDER BY s.at,s.rowid",
        ))?;
        let mut rows = err(query.query([channel]))?;
        let mut result = Vec::new();
        while let Some(row) = err(rows.next())? {
            let shown: Option<String> = err(row.get(4))?;
            let status = match err(row.get::<_, String>(3))?.as_str() {
                // A deleted source can remove the evidence the person would
                // inspect. Keep the known result distinct from a lost reply.
                "accepted" if shown.is_some() => Status::Accepted,
                "declined" => Status::Declined,
                "canceled" => Status::Canceled,
                _ => Status::Uncertain,
            };
            result.push(SimulatedSend {
                message_id: err(row.get(0))?,
                question_id: err(row.get(1))?,
                at: err(row.get::<_, i64>(2))? as u64,
                status,
                preview: shown.as_deref().map(preview).transpose()?,
            });
        }
        Ok((result, held(&db)?))
    }

    /// Mark the exact call begun *and* consume its one yes together. From
    /// that commit on, losing the program means "not certain".
    pub(crate) fn plan_send(
        &self,
        job: &Job,
        position: (i64, i64),
        candidate: Option<Preview>,
        id: &str,
        now: UnixMillis,
    ) -> Result<Option<Plan>, RefusalCode> {
        self.change(job, |tx| {
            let at = At { work: &job.id, step: position.0, ordinal: position.1 };
            type Prior = (String, String, Option<String>, Option<String>);
            let row: Option<Prior> = err(tx.query_row(
                "SELECT id,status,shown,binding FROM simulated_sends
                 WHERE work_id=?1 AND status<>'superseded'",
                [&job.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            ).optional())?;
            let (false, Some(mut fresh)) = (held(tx)?, candidate) else {
                err(cancel(tx, &job.id, now))?;
                return Ok(Plan::Refused(
                    "Simulation unavailable. Use only addresses at example.invalid, readable words and unchanged files of this chat.",
                ));
            };
            let Some((question, status, shown, binding)) = row else {
                at.ask(tx, id, fresh, now)?;
                return Ok(Plan::Waiting);
            };
            if status != "queued" {
                return Ok(Plan::Refused(match status.as_str() {
                    "declined" => "The person declined the simulation. Do not propose it again.",
                    "uncertain" => "Not certain whether the simulator accepted this. Do not try again.",
                    "accepted" => "This simulation was already accepted. Nothing was sent to a real person.",
                    _ => "The simulation was canceled. Nothing was sent.",
                }));
            }
            let shown = shown.ok_or(RefusalCode::StorageUnavailable)?;
            let issued = preview(&shown)?;
            // The original call is also part of the binding. Take only the
            // approved local edit from the preview.
            fresh.text.clone_from(&issued.text);
            fresh.expires_at = issued.expires_at;
            fresh.may_have_sent = issued.may_have_sent;
            let seal = at.binding(tx, &question, &shown)?;
            if fresh != issued || binding.as_ref() != Some(&seal) || now.0 >= issued.expires_at
                || (!issued.may_have_sent && uncertain(tx, &job.channel)?) {
                err(cancel(tx, &job.id, now))?;
                if binding.as_ref() != Some(&seal) {
                    write(tx, "UPDATE simulated_sends SET shown=NULL WHERE id=?1", [&question])?;
                }
                return Ok(Plan::Refused("The preview changed or expired. Nothing was sent."));
            }
            write(
                tx,
                "UPDATE calls SET begun=?4 WHERE work_id=?1 AND step=?2 AND ordinal=?3
                 AND begun IS NULL AND ended IS NULL",
                params![job.id, at.step, at.ordinal, now.0 as i64],
            )?;
            write(
                tx,
                "UPDATE simulated_sends SET status='uncertain',at=?2 WHERE id=?1 AND status='queued'",
                params![question, now.0 as i64],
            )?;
            Ok(Plan::Claimed(Claim {
                id: question,
                at: now.0,
                digest: seal,
                expires: issued.expires_at,
            }))
        })
    }
}
