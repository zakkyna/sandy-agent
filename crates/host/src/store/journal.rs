//! A job as the loop works on it. Every write says which job it was taken as,
//! so a worker that comes late changes nothing.
use super::*;
use sandy_core::agent::{Call, Outcome, Picture, Step, Trouble, Web};
use sandy_core::policy::gate::Kind;
use sandy_core::protocol::Pace;
use sandy_core::protocol_chat::Changed;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// A job this program took, at the revision it had then.
#[derive(Clone, Debug)]
pub(crate) struct Job {
    pub id: String,
    pub revision: i64,
    pub channel: String,
    /// The place of its message in the order of all messages.
    pub seq: i64,
    pub pace: Pace,
    /// The person asked for research.
    pub research: bool,
}

/// One step of the journal. The marks of tries that brought no step, and of what
/// was sent in steps that are gone, are not among them.
pub(crate) struct StepRow {
    pub seq: i64,
    pub sandy: bool,
    pub say: String,
    /// For a step of the brain its own to read, for a step of Sandy why it was
    /// written.
    pub keep: Option<String>,
    pub calls: Vec<CallRow>,
}
pub(crate) struct CallRow {
    pub ordinal: i64,
    pub call: Call,
    pub kind: Option<Kind>,
    pub begun: bool,
    pub files: Vec<String>,
    /// What it sent, or was about to send when it was cut off.
    pub web: Option<Web>,
    pub outcome: Option<Outcome>,
}

/// Whether a job `w` has not ended and goes on by itself, or once the person has
/// answered it.
pub(super) const GOING: &str = "(w.state IN ('pending','pending_inputs','running','interrupted','needs_permission') OR w.state='needs_review' AND w.go_on_at IS NOT NULL)";

/// What came of asking to wait for an earlier job.
pub(crate) enum Wait {
    /// The job waits, and is let go of.
    Begun,
    /// That one ended: with an answer, or without.
    Over { finished: bool },
    /// No earlier job of the chat has this number.
    Unknown,
}

/// A message of the chat that became a job.
pub(crate) struct Asked {
    /// The number of the message, which names its job to the brain.
    pub seq: i64,
    pub at: UnixMillis,
    pub work_id: String,
    pub stopped: bool,
    pub finished: bool,
    /// For a yes or no of the person.
    pub waiting: bool,
    /// It has not ended and goes on by itself, or after that yes or no.
    pub going: bool,
    pub parts: Vec<MessagePart>,
    pub language: Option<String>,
}
/// A file a message names. `size` is there once its bytes are.
pub(crate) struct Attached {
    pub seq: i64,
    pub name: String,
    pub digest: String,
    pub size: Option<u64>,
    pub has_work: bool,
}
/// A file Sandy handed over.
pub(crate) struct Handed {
    pub seq: i64,
    pub work_id: String,
    pub id: String,
    /// Empty for none.
    pub folder: String,
    pub name: String,
    pub version: u32,
    pub digest: String,
    pub size: u64,
}
pub(crate) struct NewFile {
    pub id: String,
    pub folder: String,
    pub name: String,
    pub media_type: String,
    pub pages: Option<u32>,
    pub size: u64,
    pub digest: String,
    pub changed: Option<Changed>,
}

fn holds(db: &Connection, store: &Store, job: &Job) -> Result<bool, RefusalCode> {
    err(db.query_row("SELECT EXISTS(SELECT 1 FROM work, workspace s WHERE work.id=?1 AND work.state='running' AND work.revision=?2 AND s.id=?3 AND s.ownership_generation=?4 AND s.activation='active')", params![job.id, job.revision, store.workspace_id, store.ownership_generation], |r| r.get(0)))
}

fn code(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::NeedsBrain => "needs_brain",
        Trouble::SignedOut => "signed_out",
        Trouble::Limit { .. } => "limit",
        Trouble::MinuteLimit { .. } => "minute_limit",
        Trouble::Busy { .. } | Trouble::Crowded { .. } => "busy",
        Trouble::NoModel { .. } => "no_model",
        Trouble::NoCredit | Trouble::BillingUnknown => "no_credit",
        Trouble::Blocked => "blocked",
        Trouble::Charged => "charged",
        Trouble::Offline | Trouble::Failed => "offline",
        Trouble::TooLong => "too_long",
        Trouble::Broken => "broken",
    }
}

/// Why the loop wrote a step of its own, which compares the made files with
/// those they were made from. These are steps of the brain without words.
pub(crate) const COMPARE: &str = "sandy:compare";
/// The same step once a second look at it found nothing to mend.
pub(crate) const LOOKED: &str = "sandy:looked";
/// The same step once the look found something, and the step of Sandy right after
/// it that says what.
pub(crate) const FOUND: &str = "sandy:found";
/// Why the loop set down an answer again: mending after the look came to
/// nothing, so what there is is handed over.
pub(crate) const AS_IT_IS: &str = "sandy:as_it_is";

/// Why Sandy wrote the step after a reply that broke off or said nothing.
pub(crate) const CUT: &str = "cut";

/// What such a reply's calls come to, and what the brain is told about it.
pub(crate) struct BrokeOff {
    pub outcome: &'static str,
    pub words: &'static str,
}

/// Why Sandy wrote the step that names the files it did not hand over, one to a
/// line.
pub(crate) const LEFT_OUT: &str = "left_out";

/// Why Sandy wrote the step after which the made files are handed over without
/// the brain's closing words, which did not come.
pub(crate) const NO_CLOSING: &str = "no_closing";

/// The last time job ?1 got further: it was taken up, a step came, or a tool
/// began or ended.
pub(super) const SINCE: &str = "SELECT MAX(taken,COALESCE((SELECT MAX(created) FROM steps WHERE work_id=?1),0),COALESCE((SELECT MAX(COALESCE(ended,begun)) FROM calls WHERE work_id=?1),0)) FROM work WHERE id=?1";

const MINUTE: u64 = 60_000;
/// With no connection nothing is used up, so the job asks again after this long,
/// for as long as it lasts.
const RETRY_WAIT: u64 = MINUTE;
/// The minutes a job waits after the first, second and later request in a row
/// that may have been counted and brought no step. After the last it stops.
const WAITS: [u64; 5] = [1, 2, 4, 8, 15];
/// The mark in the journal of a request that may have been counted and brought
/// no step.
const UNANSWERED: &str = "unanswered";
/// The mark in the journal of something that was sent in a step that was thrown
/// away. Its words are the [`Web`].
pub(super) const SENT: &str = "sent";

impl Store {
    /// Lets work in trouble go on when its time has come, or a brain is there.
    /// `again`: a brain is back, perhaps with another account, so a limit is
    /// asked about again.
    pub(crate) fn wake(
        &self,
        now: UnixMillis,
        ready: bool,
        again: bool,
    ) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        // A guest message never goes on by itself.
        err(tx.execute("UPDATE work SET state='pending',trouble=NULL,billing_unknown=0,go_on_at=NULL WHERE state='needs_review' AND (go_on_at<=?1 OR (?2 AND trouble IN ('needs_brain','signed_out')) OR (?3 AND trouble IN ('limit','minute_limit','busy','no_model'))) AND NOT EXISTS(SELECT 1 FROM guest_sends g WHERE g.work_id=work.id)", params![now.0 as i64, ready, again]))?;
        err(tx.commit())
    }
    /// Takes the job of the oldest message that can go on. `held` are the jobs
    /// other workers have in hand, so any other job still running was left by a
    /// failed write.
    pub(crate) fn take(
        &self,
        held: &HashSet<String>,
        aside: &HashMap<(String, i64), Job>,
        now: UnixMillis,
    ) -> Result<Option<Job>, RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        // Messages do not wait for each other, but for two cases. A job waits when
        // it asked for what an earlier one makes. And the limit of the plan that
        // one job ran into holds for the next. CROSS JOIN looks at the jobs first:
        // beginning with the messages took seconds in a long chat.
        let job = {
            let mut statement = err(tx.prepare(&format!("SELECT j.id,j.revision,m.channel_id,m.seq,m.pace IS ?1,m.research IS 1 FROM work j CROSS JOIN messages m ON m.id=j.message_id WHERE j.state IN ('pending','interrupted','running') AND NOT EXISTS(SELECT 1 FROM work w WHERE w.id=j.waits_for AND {GOING}) AND (EXISTS(SELECT 1 FROM guest_sends g WHERE g.work_id=j.id) OR NOT EXISTS(SELECT 1 FROM work o CROSS JOIN messages om ON om.id=o.message_id WHERE om.channel_id=m.channel_id AND om.seq<m.seq AND o.trouble='limit' AND o.go_on_at IS NOT NULL)) ORDER BY m.seq")))?;
            let mut waiting = err(statement.query_map([Pace::Quick.as_str()], |r| {
                Ok(Job {
                    id: r.get(0)?,
                    revision: r.get(1)?,
                    channel: r.get(2)?,
                    seq: r.get(3)?,
                    // Research takes its time.
                    pace: if r.get(4)? && !r.get(5)? {
                        Pace::Quick
                    } else {
                        Pace::Careful
                    },
                    research: r.get(5)?,
                })
            }))?;
            err(waiting
                .find(|job| {
                    job.as_ref().map_or(true, |job| {
                        !held.contains(&job.id)
                            && !aside.contains_key(&(job.id.clone(), job.revision))
                    })
                })
                .transpose())?
        };
        if let Some(job) = &job {
            write(
                &tx,
                "UPDATE work SET state='running',taken=?2,waits_for=NULL WHERE id=?1",
                params![job.id, now.0 as i64],
            )?;
            // A call that was cut off begins anew: the time in between is no work.
            err(tx.execute(
                "UPDATE calls SET begun=?2 WHERE work_id=?1 AND begun IS NOT NULL AND ended IS NULL",
                params![job.id, now.0 as i64],
            ))?;
        }
        err(tx.commit())?;
        Ok(job)
    }
    pub(crate) fn holds(&self, job: &Job) -> Result<bool, RefusalCode> {
        holds(&*self.db()?, self, job)
    }
    /// The jobs whose folder is still needed. One that begins anew makes its own.
    pub(crate) fn unfinished(&self) -> Result<Vec<String>, RefusalCode> {
        let db = self.db()?;
        let mut statement =
            err(db.prepare("SELECT id FROM work w WHERE state NOT IN ('finished','stopped') AND EXISTS(SELECT 1 FROM steps WHERE work_id=w.id AND NOT (speaker='sandy' AND keep IS ?1))"))?;
        err(err(statement.query_map([SENT], |r| r.get(0)))?.collect())
    }
    /// Whether a job goes on by itself, now or in time.
    pub(crate) fn goes_on(&self) -> Result<bool, RefusalCode> {
        err(self.db()?.query_row("SELECT EXISTS(SELECT 1 FROM work WHERE state IN ('pending','running','interrupted') OR state='needs_review' AND go_on_at IS NOT NULL)", [], |r| r.get(0)))
    }
    /// Lets a job wait for the earlier one of the message `seq`, and go on once
    /// that has ended. `unseen`: it ended while this one was worked on, which has
    /// not been given what came of it, so it is taken up anew all the same.
    pub(crate) fn wait_for(
        &self,
        job: &Job,
        seq: i64,
        unseen: &HashSet<String>,
    ) -> Result<Option<Wait>, RefusalCode> {
        self.change(job, |tx| {
            // Only an earlier one: no two jobs ever wait for each other.
            let earlier: Option<(String, bool, bool)> = err(tx
                .query_row(
                    &format!("SELECT w.id,{GOING},w.state='finished' FROM work w JOIN messages m ON m.id=w.message_id WHERE m.channel_id=?1 AND m.seq=?2 AND m.seq<?3 AND NOT EXISTS(SELECT 1 FROM guest_sends g WHERE g.work_id=w.id)"),
                    params![job.channel, seq, job.seq],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional())?;
            let Some((earlier, going, finished)) = earlier else {
                return Ok(Wait::Unknown);
            };
            if !going && !unseen.contains(&earlier) {
                return Ok(Wait::Over { finished });
            }
            write(
                tx,
                "UPDATE work SET state='pending',waits_for=?2 WHERE id=?1",
                params![job.id, earlier],
            )?;
            Ok(Wait::Begun)
        })
    }
    /// The files of a channel but for those `given`, as folder and name.
    pub(crate) fn names_but(
        &self,
        channel: &str,
        given: &HashSet<String>,
    ) -> Result<HashSet<(String, String)>, RefusalCode> {
        let given = serde_json::json!(given).to_string();
        let db = self.db()?;
        let mut statement = err(db.prepare("SELECT folder,name FROM files WHERE channel_id=?1 AND id NOT IN (SELECT value FROM json_each(?2))"))?;
        err(err(statement.query_map([channel, &given], |r| Ok((r.get(0)?, r.get(1)?))))?.collect())
    }
    /// One change of a job that this worker still holds. None when it does not.
    pub(super) fn change<T>(
        &self,
        job: &Job,
        change: impl FnOnce(&Transaction<'_>) -> Result<T, RefusalCode>,
    ) -> Result<Option<T>, RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        if !holds(&tx, self, job)? {
            return Ok(None);
        }
        let value = change(&tx)?;
        err(tx.commit())?;
        Ok(Some(value))
    }
    pub(crate) fn add_brain_step(
        &self,
        job: &Job,
        step: &Step,
        calls: &[(Call, Option<Kind>)],
        broke_off: Option<&BrokeOff>,
        now: UnixMillis,
    ) -> Result<Option<()>, RefusalCode> {
        let added = self.change(job, |tx| {
            write(
                tx,
                &format!("INSERT INTO steps(work_id,seq,speaker,say,keep,used_input,used_output,created,thought) SELECT ?1,COALESCE(MAX(seq),0)+1,'brain',?2,?3,?4,?5,?6,MAX(0,?6-({SINCE})) FROM steps WHERE work_id=?1"),
                params![job.id, step.say, step.keep, step.used.input as i64, step.used.output as i64, now.0 as i64],
            )?;
            for (ordinal, (call, kind)) in calls.iter().enumerate() {
                write(
                    tx,
                    "INSERT INTO calls(work_id,step,ordinal,call_id,tool,arguments,kind) SELECT ?1,MAX(seq),?2,?3,?4,?5,?6 FROM steps WHERE work_id=?1",
                    params![job.id, ordinal as i64, call.id, call.tool, call.arguments.to_string(), kind.map(Kind::as_str)],
                )?;
            }
            // In the same write, so that no call of it ever waits to be run.
            if let Some(broke_off) = broke_off {
                if !calls.is_empty() {
                    err(tx.execute(
                        "UPDATE calls SET ended=?2,outcome=?3,refused=1 WHERE work_id=?1 AND ended IS NULL",
                        params![job.id, now.0 as i64, broke_off.outcome],
                    ))?;
                }
                write(
                    tx,
                    "INSERT INTO steps(work_id,seq,speaker,say,keep,created) SELECT ?1,COALESCE(MAX(seq),0)+1,'sandy',?2,?3,?4 FROM steps WHERE work_id=?1",
                    params![job.id, broke_off.words, CUT, now.0 as i64],
                )?;
            }
            Ok(())
        })?;
        self.hook("after_step");
        Ok(added)
    }
    /// Sandy's own word to the brain, and `why` it was written.
    pub(crate) fn add_sandy_step(
        &self,
        job: &Job,
        say: &str,
        why: &str,
        now: UnixMillis,
    ) -> Result<Option<()>, RefusalCode> {
        self.change(job, |tx| {
            write(
                tx,
                "INSERT INTO steps(work_id,seq,speaker,say,keep,created) SELECT ?1,COALESCE(MAX(seq),0)+1,'sandy',?2,?3,?4 FROM steps WHERE work_id=?1",
                params![job.id, say, why, now.0 as i64],
            )
        })
    }
    /// `web` is what the call is about to send.
    pub(crate) fn begin(
        &self,
        job: &Job,
        step: i64,
        ordinal: i64,
        files: &[String],
        web: Option<&Web>,
        now: UnixMillis,
    ) -> Result<Option<()>, RefusalCode> {
        let files = serde_json::json!(files).to_string();
        let web = web.map(|web| serde_json::json!(web).to_string());
        let begun = self.change(job, |tx| {
            write(
                tx,
                "UPDATE calls SET begun=?4,files=?5,web=?6 WHERE work_id=?1 AND step=?2 AND ordinal=?3 AND ended IS NULL",
                params![job.id, step, ordinal, now.0 as i64, files, web],
            )
        })?;
        self.hook("after_begun");
        Ok(begun)
    }
    /// Notes what a call under way has sent so far.
    pub(crate) fn going_on(
        &self,
        job: &Job,
        step: i64,
        ordinal: i64,
        web: &Web,
    ) -> Result<Option<()>, RefusalCode> {
        let web = serde_json::json!(web).to_string();
        self.change(job, |tx| {
            write(
                tx,
                "UPDATE calls SET web=?4 WHERE work_id=?1 AND step=?2 AND ordinal=?3 AND begun IS NOT NULL AND ended IS NULL",
                params![job.id, step, ordinal, web],
            )
        })
    }
    /// Writes what came of a call, which is named by its step and its place there.
    /// `files` replaces the call's files, and `web` what it was about to send.
    pub(crate) fn end(
        &self,
        job: &Job,
        (step, ordinal): (i64, i64),
        outcome: &Outcome,
        files: &[String],
        web: Option<&Web>,
        now: UnixMillis,
    ) -> Result<Option<()>, RefusalCode> {
        let files = serde_json::json!(files).to_string();
        let (text, refused, pictures, unread): (&str, bool, &[Picture], &[String]) = match outcome {
            Outcome::Done {
                text,
                pictures,
                unread,
                ..
            } => (text, false, pictures, unread),
            Outcome::Refused(words) => (words, true, &[], &[]),
        };
        let web = web.map(|web| serde_json::json!(web).to_string());
        let unread = serde_json::json!(unread).to_string();
        let ended = self.change(job, |tx| {
            write(
                tx,
                "UPDATE calls SET ended=?4,outcome=?5,refused=?6,files=?7,unread=?8,web=?9 WHERE work_id=?1 AND step=?2 AND ordinal=?3 AND ended IS NULL",
                params![job.id, step, ordinal, now.0 as i64, text, refused, files, unread, web],
            )?;
            for (number, picture) in pictures.iter().enumerate() {
                write(
                    tx,
                    "INSERT INTO pictures(work_id,step,call,ordinal,media_type,bytes,name) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                    params![job.id, step, ordinal, number as i64, picture.media_type, picture.bytes, picture.name],
                )?;
            }
            Ok(())
        })?;
        self.hook("after_outcome");
        Ok(ended)
    }
    /// Puts the job aside, with the time at which it goes on by itself. How
    /// often it has waited since its last step is read from the journal, so that
    /// a restart changes nothing.
    pub(crate) fn trouble(
        &self,
        job: &Job,
        trouble: Trouble,
        now: UnixMillis,
    ) -> Result<Option<()>, RefusalCode> {
        let after = |minutes: u64| now.0 + minutes * MINUTE;
        // A time already past would ask again at once, over and over.
        let named = |until: Option<UnixMillis>| until.map(|at| at.0).filter(|at| *at > now.0);
        self.change(job, |tx| {
            let guest = guest::is_guest(tx, &job.id)?;
            let mut code = code(trouble);
            let go_on_at = match trouble {
                // A guest message is not tried again, so nothing may promise it.
                _ if guest => {
                    if matches!(trouble, Trouble::Failed | Trouble::Offline) {
                        code = self::code(Trouble::Broken);
                    }
                    None
                }
                Trouble::Offline => Some(now.0 + RETRY_WAIT),
                Trouble::Failed
                | Trouble::Limit { until: Some(_) }
                | Trouble::MinuteLimit { .. }
                | Trouble::Busy { .. }
                | Trouble::NoModel { until: Some(_) } => {
                    // Those since the last step of the brain.
                    let tries: u32 = err(tx.query_row(
                        "SELECT COUNT(*) FROM steps WHERE work_id=?1 AND speaker='sandy' AND keep=?2 AND seq>(SELECT COALESCE(MAX(seq),0) FROM steps WHERE work_id=?1 AND speaker='brain')",
                        params![job.id, UNANSWERED],
                        |r| r.get(0),
                    ))?;
                    if let Some(&minutes) = WAITS.get(tries as usize) {
                        write(
                            tx,
                            "INSERT INTO steps(work_id,seq,speaker,say,keep,created) SELECT ?1,COALESCE(MAX(seq),0)+1,'sandy','',?2,?3 FROM steps WHERE work_id=?1",
                            params![job.id, UNANSWERED, now.0 as i64],
                        )?;
                        let wait = after(minutes);
                        Some(match trouble {
                            // The maker's word for when its limit ends.
                            Trouble::Limit { until } => named(until).unwrap_or(wait),
                            Trouble::MinuteLimit { until }
                            | Trouble::Busy { until }
                            | Trouble::NoModel { until } => wait.max(named(until).unwrap_or(0)),
                            _ => wait,
                        })
                    } else {
                        // Stopped. Try again counts from the start.
                        err(tx.execute(
                            "DELETE FROM steps WHERE work_id=?1 AND speaker='sandy' AND keep=?2",
                            params![job.id, UNANSWERED],
                        ))?;
                        // What is said of no connection promises another try.
                        if trouble == Trouble::Failed {
                            code = self::code(Trouble::Broken);
                        }
                        None
                    }
                }
                _ => None,
            };
            write(
                tx,
                "UPDATE work SET state='needs_review',trouble=?2,go_on_at=?3,billing_unknown=?4 WHERE id=?1",
                params![job.id, code, go_on_at.map(|at| at as i64), trouble == Trouble::BillingUnknown],
            )
        })
    }
    /// Notes what the second look at the comparisons of the last step came to. The
    /// words about a finding are the next step, in the same write.
    pub(crate) fn looked(
        &self,
        job: &Job,
        step: i64,
        finding: Option<&str>,
        now: UnixMillis,
    ) -> Result<Option<()>, RefusalCode> {
        let why = if finding.is_some() { FOUND } else { LOOKED };
        let noted = self.change(job, |tx| {
            write(
                tx,
                "UPDATE steps SET keep=?3 WHERE work_id=?1 AND seq=?2",
                params![job.id, step, why],
            )?;
            if let Some(words) = finding {
                write(
                    tx,
                    "INSERT INTO steps(work_id,seq,speaker,say,keep,created) SELECT ?1,COALESCE(MAX(seq),0)+1,'sandy',?2,?3,?4 FROM steps WHERE work_id=?1",
                    params![job.id, words, why, now.0 as i64],
                )?;
            }
            Ok(())
        })?;
        self.hook("after_look");
        Ok(noted)
    }
    /// When the pictures of these jobs are more than `most`, takes the oldest
    /// out for good until `left` are left, and notes it in what came of their
    /// calls. Those of this job's last step of the brain stay: it has not seen
    /// them. True when one was taken out.
    pub(crate) fn drop_pictures(
        &self,
        job: &Job,
        works: &[String],
        most: usize,
        left: usize,
    ) -> Result<bool, RefusalCode> {
        let works = serde_json::json!(works).to_string();
        let dropped = self.change(job, |tx| {
            let mut statement = err(tx.prepare("SELECT p.work_id,p.step,p.call,p.ordinal,p.name,p.work_id=?2 AND p.step=(SELECT MAX(seq) FROM steps WHERE work_id=?2 AND speaker='brain') FROM pictures p JOIN work w ON w.id=p.work_id JOIN messages m ON m.id=w.message_id WHERE p.work_id IN (SELECT value FROM json_each(?1)) ORDER BY m.seq,p.step,p.call,p.ordinal"))?;
            type Row = (String, i64, i64, i64, String, bool);
            let pictures: Vec<Row> = err(err(statement.query_map(params![works, job.id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            }))?
            .collect())?;
            if pictures.len() <= most {
                return Ok(false);
            }
            let mut dropped = false;
            let old = pictures.iter().filter(|picture| !picture.5);
            for (work, step, call, ordinal, name, _) in old.take(pictures.len() - left) {
                write(
                    tx,
                    "DELETE FROM pictures WHERE work_id=?1 AND step=?2 AND call=?3 AND ordinal=?4",
                    params![work, step, call, ordinal],
                )?;
                let name = if name.is_empty() { "of an earlier step" } else { name };
                write(
                    tx,
                    "UPDATE calls SET outcome=outcome||?4 WHERE work_id=?1 AND step=?2 AND ordinal=?3",
                    params![work, step, call, format!("\n(Picture {name} was taken out to save room. Do not say anything about it from memory. Read the file again to see it.)")],
                )?;
                dropped = true;
            }
            Ok(dropped)
        })?;
        Ok(dropped.unwrap_or(false))
    }
    /// Throws away the steps of a job that goes on, because the files they were
    /// made with have changed. What was sent stays in the journal, and the answers
    /// of the person hang on the job.
    pub(crate) fn forget_steps(&self, job: &Job) -> Result<Option<()>, RefusalCode> {
        self.change(job, |tx| {
            err(sends::abandon(tx, &job.id))?;
            err(setups::cancel(tx, &job.id))?;
            err(questions::keep_sent(tx, &job.id))?;
            // What was waited for stays counted.
            err(tx.execute(
                "DELETE FROM steps WHERE work_id=?1 AND NOT (speaker='sandy' AND keep IN (?2,?3))",
                params![job.id, UNANSWERED, SENT],
            ))?;
            Ok(())
        })
    }
    /// Throws the steps away, so that Try again starts from the beginning.
    pub(crate) fn start_over(&self, job: &Job) -> Result<Option<()>, RefusalCode> {
        self.change(job, |tx| {
            err(sends::abandon(tx, &job.id))?;
            err(setups::cancel(tx, &job.id))?;
            err(questions::keep_sent(tx, &job.id))?;
            err(tx.execute(
                "DELETE FROM steps WHERE work_id=?1 AND NOT (speaker='sandy' AND keep=?2)",
                params![job.id, SENT],
            ))?;
            write(
                tx,
                "UPDATE work SET state='needs_review',trouble='broken',billing_unknown=0 WHERE id=?1",
                [&job.id],
            )
        })
    }
    /// Hands the files over and ends the job. The bytes are already stored.
    /// `left_out` names the made files that are not among them.
    pub(crate) fn finish(
        &self,
        job: &Job,
        files: &[NewFile],
        left_out: &[String],
        answer: Option<(i64, String)>,
        reviewed: Option<String>,
    ) -> Result<Option<()>, RefusalCode> {
        let finished = self.change(job, |tx| {
            // The answer's step, with its words as the person is to read them.
            if let Some((seq, say)) = &answer {
                let say = review::finish(tx, &job.id, say, reviewed.as_deref())?;
                write(
                    tx,
                    "UPDATE steps SET say=?3 WHERE work_id=?1 AND seq=?2",
                    params![job.id, seq, say],
                )?;
            }
            if !left_out.is_empty() {
                write(
                    tx,
                    "INSERT INTO steps(work_id,seq,speaker,say,keep,created) SELECT ?1,COALESCE(MAX(seq),0)+1,'sandy',?2,?3,0 FROM steps WHERE work_id=?1",
                    params![job.id, left_out.join("\n"), LEFT_OUT],
                )?;
            }
            for (ordinal, file) in files.iter().enumerate() {
                write(
                    tx,
                    "INSERT INTO files(id,work_id,channel_id,ordinal,name,version,media_type,pages,size,digest,folder,changed) SELECT ?1,?2,?3,?4,?5,COALESCE((SELECT version+(digest<>?9) FROM files WHERE channel_id=?3 AND folder=?10 AND name=?5 ORDER BY version DESC LIMIT 1),1),?6,?7,?8,?9,?10,?11",
                    params![file.id, job.id, job.channel, ordinal as i64, file.name, file.media_type, file.pages, file.size as i64, file.digest, file.folder, file.changed.as_ref().and_then(|changed| serde_json::to_string(changed).ok())],
                )?;
            }
            write(tx, "UPDATE work SET state='finished' WHERE id=?1", [&job.id])?;
            self.hook("before_finish_commit");
            Ok(())
        })?;
        self.hook("after_finish");
        Ok(finished)
    }

    pub(crate) fn steps(&self, work_id: &str) -> Result<Vec<StepRow>, RefusalCode> {
        let db = self.db()?;
        let mut statement = err(db.prepare(
            "SELECT seq,speaker='sandy',say,keep FROM steps WHERE work_id=?1 AND NOT (speaker='sandy' AND keep IN (?2,?3)) ORDER BY seq",
        ))?;
        let marks = params![work_id, UNANSWERED, SENT];
        let mut steps: Vec<StepRow> = err(err(statement.query_map(marks, |r| {
            Ok(StepRow {
                seq: r.get(0)?,
                sandy: r.get(1)?,
                say: r.get(2)?,
                keep: r.get(3)?,
                calls: Vec::new(),
            })
        }))?
        .collect())?;
        let mut calls = err(db.prepare("SELECT ordinal,call_id,tool,arguments,kind,begun IS NOT NULL,files,outcome,refused,web FROM calls WHERE work_id=?1 AND step=?2 ORDER BY ordinal"))?;
        let mut pictures = err(db.prepare("SELECT media_type,bytes,name FROM pictures WHERE work_id=?1 AND step=?2 AND call=?3 ORDER BY ordinal"))?;
        for step in &mut steps {
            step.calls = err(err(calls.query_map(params![work_id, step.seq], |r| {
                let kind = r
                    .get::<_, Option<String>>(4)?
                    .and_then(|kind| Kind::parse(&kind));
                let files: Vec<String> =
                    serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default();
                let web: Option<Web> = r
                    .get::<_, Option<String>>(9)?
                    .and_then(|web| serde_json::from_str(&web).ok());
                let outcome = match (r.get::<_, Option<String>>(7)?, r.get::<_, Option<bool>>(8)?) {
                    // See `forget::remove`.
                    (Some(words), _) if words.is_empty() => {
                        Some(Outcome::Refused("Deleted with an earlier request.".into()))
                    }
                    (Some(words), Some(true)) => Some(Outcome::Refused(words)),
                    (Some(text), _) => Some(Outcome::Done {
                        text,
                        unread: Vec::new(),
                        web: web.clone().map(Box::new),
                        pictures: Vec::new(),
                        made: match kind {
                            Some(Kind::Write | Kind::Run) => files.clone(),
                            _ => Vec::new(),
                        },
                    }),
                    (None, _) => None,
                };
                let arguments: String = r.get(3)?;
                Ok(CallRow {
                    ordinal: r.get(0)?,
                    call: Call {
                        id: r.get(1)?,
                        tool: r.get(2)?,
                        arguments: serde_json::from_str(&arguments).unwrap_or(Value::Null),
                    },
                    kind,
                    begun: r.get(5)?,
                    files,
                    web,
                    outcome,
                })
            }))?
            .collect())?;
            for call in &mut step.calls {
                if let Some(Outcome::Done { pictures: into, .. }) = &mut call.outcome {
                    *into = err(err(pictures.query_map(
                        params![work_id, step.seq, call.ordinal],
                        |r| {
                            Ok(Picture {
                                name: r.get(2)?,
                                media_type: r.get(0)?,
                                bytes: r.get(1)?,
                            })
                        },
                    ))?
                    .collect())?;
                }
            }
        }
        Ok(steps)
    }
    /// The jobs of the chat up to this one, oldest first, at most `limit`. Guest
    /// messages and their answers are not told to an ordinary brain.
    pub(crate) fn asked(&self, job: &Job, limit: usize) -> Result<Vec<Asked>, RefusalCode> {
        let db = self.db()?;
        let mut statement = err(db.prepare(&format!("SELECT w.id,w.state,m.parts,m.output_language,{GOING},m.seq,m.created FROM work w JOIN messages m ON m.id=w.message_id WHERE m.channel_id=?1 AND m.seq<=?2 AND NOT EXISTS(SELECT 1 FROM guest_sends g WHERE g.work_id=w.id) ORDER BY m.seq DESC LIMIT ?3")))?;
        let mut asked: Vec<Asked> = err(err(statement.query_map(
            params![job.channel, job.seq, limit as i64],
            |r| {
                let state: String = r.get(1)?;
                let parts: String = r.get(2)?;
                Ok(Asked {
                    work_id: r.get(0)?,
                    stopped: state == "stopped",
                    finished: state == "finished",
                    waiting: state == "needs_permission",
                    going: r.get(4)?,
                    seq: r.get(5)?,
                    at: UnixMillis(r.get::<_, i64>(6)? as u64),
                    parts: serde_json::from_str(&parts).unwrap_or_default(),
                    language: r.get(3)?,
                })
            },
        ))?
        .collect())?;
        asked.reverse();
        Ok(asked)
    }
    /// The folders and names under which files were handed over in a channel.
    pub(crate) fn names(&self, channel: &str) -> Result<Vec<(String, String)>, RefusalCode> {
        let db = self.db()?;
        let mut statement = err(db.prepare("SELECT folder,name FROM files WHERE channel_id=?1"))?;
        err(err(statement.query_map([channel], |r| Ok((r.get(0)?, r.get(1)?))))?.collect())
    }
    /// Every file the messages of the chat up to this job name, and every file
    /// handed over for them, both in the order of the chat.
    pub(crate) fn chat_files(
        &self,
        job: &Job,
    ) -> Result<(Vec<Attached>, Vec<Handed>), RefusalCode> {
        let db = self.db()?;
        let mut statement = err(db.prepare("SELECT m.seq,json_extract(p.value,'$.name'),substr(json_extract(p.value,'$.digest'),8),i.size,EXISTS(SELECT 1 FROM work w WHERE w.message_id=m.id) FROM messages m JOIN json_each(m.parts) p LEFT JOIN inputs i ON i.actor=m.actor AND i.item_id=json_extract(p.value,'$.itemId') AND i.version=json_extract(p.value,'$.version') AND 'sha256:'||i.digest=json_extract(p.value,'$.digest') WHERE m.channel_id=?1 AND m.seq<=?2 AND json_extract(p.value,'$.kind')='attachment' ORDER BY m.seq,p.key"))?;
        let attached = err(err(statement.query_map(params![job.channel, job.seq], |r| {
            Ok(Attached {
                seq: r.get(0)?,
                name: r.get(1)?,
                digest: r.get(2)?,
                size: r.get::<_, Option<i64>>(3)?.map(|size| size as u64),
                has_work: r.get(4)?,
            })
        }))?
        .collect())?;
        let mut statement = err(db.prepare("SELECT m.seq,f.work_id,f.id,f.name,f.version,f.digest,f.size,f.folder FROM files f JOIN work w ON w.id=f.work_id JOIN messages m ON m.id=w.message_id WHERE f.channel_id=?1 AND m.seq<=?2 ORDER BY m.seq,f.ordinal"))?;
        let handed = err(err(statement.query_map(params![job.channel, job.seq], |r| {
            Ok(Handed {
                seq: r.get(0)?,
                work_id: r.get(1)?,
                id: r.get(2)?,
                name: r.get(3)?,
                version: r.get(4)?,
                digest: r.get(5)?,
                size: r.get::<_, i64>(6)? as u64,
                folder: r.get(7)?,
            })
        }))?
        .collect())?;
        Ok((attached, handed))
    }
}
