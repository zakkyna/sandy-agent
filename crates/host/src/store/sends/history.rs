//! Minimal evidence kept outside the backup. A record can only stop work or
//! warn the person. It never permits a handoff.
use super::*;
use sandy_core::policy::simulation::Observation;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

const NAME: &str = "simulation-history";
const BAD: RefusalCode = RefusalCode::StorageUnavailable;

#[derive(Serialize, Deserialize)]
struct History {
    computer: String,
    attempts: Vec<Attempt>,
}

#[derive(Serialize, Deserialize)]
struct Attempt {
    id: String,
    at: u64,
    generation: String,
    channel: String,
    message: String,
    audience: String,
    digest: String,
}

fn stamp(value: &impl Serialize) -> Result<String, RefusalCode> {
    Ok(migrate::digest(
        &serde_json::to_string(value).map_err(|_| BAD)?,
    ))
}

impl History {
    fn write(&self, root: &Path) -> Result<(), RefusalCode> {
        let mut file = tempfile::NamedTempFile::new_in(root).map_err(|_| BAD)?;
        serde_json::to_writer(&mut file, self).map_err(|_| BAD)?;
        file.as_file().sync_all().map_err(|_| BAD)?;
        file.persist(root.join(NAME)).map_err(|_| BAD)?;
        File::open(root)
            .and_then(|dir| dir.sync_all())
            .map_err(|_| BAD)
    }

    /// The independent file can be one record ahead if power failed between
    /// the two writes. A missing record, even at the end, is a gap.
    fn read(db: &Connection, root: &Path, starting: bool) -> Result<(Self, usize), RefusalCode> {
        let (computer, through, expected): (String, i64, String) = err(db.query_row(
            "SELECT json_array(w.id,w.host_id),c.through,c.stamp
             FROM workspace w,send_checkpoint c WHERE c.id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ))?;
        let through = through as usize;
        let computer = migrate::digest(&computer);
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
            .open(root.join(NAME));
        let file = match file {
            Err(e)
                if e.kind() == io::ErrorKind::NotFound
                    && starting
                    && !held(db)?
                    && through == 0 =>
            {
                let new = Self {
                    computer,
                    attempts: Vec::new(),
                };
                new.write(root)?;
                return Ok((new, 0));
            }
            file => file.map_err(|_| BAD)?,
        };
        let meta = file.metadata().map_err(|_| BAD)?;
        if !meta.is_file()
            || meta.mode() & 0o077 != 0
            || meta.nlink() != 1
            || meta.uid() != nix::unistd::Uid::effective().as_raw()
        {
            return Err(BAD);
        }
        let history: Self = serde_json::from_reader(io::BufReader::new(file)).map_err(|_| BAD)?;
        if history.computer != computer
            || history.attempts.len() < through
            || (through > 0 && stamp(&&history.attempts[..through])? != expected)
        {
            return Err(BAD);
        }
        Ok((history, through))
    }

    fn checkpoint(&self, tx: &Transaction<'_>) -> Result<(), RefusalCode> {
        write(
            tx,
            "UPDATE send_checkpoint SET through=?1,stamp=?2 WHERE id=1",
            params![self.attempts.len() as i64, stamp(&self.attempts)?],
        )
    }
}

fn hold(tx: &Transaction<'_>) -> Result<(), RefusalCode> {
    write(tx, "UPDATE send_checkpoint SET held=1 WHERE id=1", [])?;
    err(tx.execute(
        "UPDATE simulated_sends SET status='uncertain' WHERE status='accepted'",
        [],
    ))?;
    Ok(())
}

fn reconcile(
    tx: &Transaction<'_>,
    history: Result<(History, usize), RefusalCode>,
) -> Result<(), RefusalCode> {
    match history {
        Ok((history, through)) => {
            for (i, entry) in history.attempts.iter().enumerate() {
                let gone: bool = err(tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM forgotten WHERE id=?1)",
                    [&entry.message],
                    |r| r.get(0),
                ))?;
                if gone {
                    continue;
                }
                let work: Option<String> = err(tx
                    .query_row(
                        "SELECT w.id FROM work w JOIN messages m ON w.message_id=m.id
                     WHERE m.id=?1 AND m.channel_id=?2",
                        params![entry.message, entry.channel],
                        |r| r.get(0),
                    )
                    .optional())?;
                // A snapshot can contain an older preview of the same job.
                // It is not a second, canceled send and its text may differ.
                if i >= through && work.is_some() {
                    err(tx.execute(
                        "UPDATE simulated_sends SET status='superseded',shown=NULL
                         WHERE work_id=?1 AND id<>?2 AND status='canceled'",
                        params![work, entry.id],
                    ))?;
                }
                err(tx.execute(
                    "INSERT INTO simulated_sends(id,channel_id,at,work_id,status)
                     VALUES(?1,?2,?3,?4,'uncertain')
                     ON CONFLICT(id) DO UPDATE SET status='uncertain',at=excluded.at,shown=NULL
                     WHERE ?5 AND status NOT IN ('accepted','uncertain')",
                    params![entry.id, entry.channel, entry.at as i64, work, i >= through],
                ))?;
            }
            if history.attempts.len() > through {
                history.checkpoint(tx)?;
            }
        }
        Err(_) => hold(tx)?,
    }
    Ok(())
}

/// Whether the live chat is from before sends existed, so it cannot have a
/// history. Restore has already found it whole, under the workspace lock, so
/// its version is evidence; a missing table alone would not be. A chat from
/// another workspace says nothing about the restored one.
fn predates_sends(live: &Connection, restored: &Connection) -> Result<bool, RefusalCode> {
    // The migration that added send_checkpoint, not the latest one.
    const INTRODUCED: i64 = 14;
    let last: i64 = err(
        live.query_row("SELECT max(version) FROM schema_migrations", [], |r| {
            r.get(0)
        }),
    )?;
    if last >= INTRODUCED {
        return Ok(false);
    }
    let computer = |db: &Connection| -> Result<String, RefusalCode> {
        err(
            db.query_row("SELECT json_array(id,host_id) FROM workspace", [], |r| {
                r.get(0)
            }),
        )
    };
    if computer(live)? != computer(restored)? {
        return Err(BAD);
    }
    Ok(true)
}

/// Check the live checkpoint before replacing it, then carry all recorded
/// attempts into the restored chat. A backup can contain a claim of success
/// but cannot supply the missing receipt for an independent handoff.
pub(crate) fn restore_history(
    root: &Path,
    live: Option<&Path>,
    restored: &mut Connection,
) -> Result<(), RefusalCode> {
    let tx = err(restored.transaction())?;
    let read = |path: &Path| {
        let current = err(Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        ))?;
        if predates_sends(&current, &tx)? {
            // Both chats have the same ids, so this first empty history is
            // right for either one if the restore stops before the end.
            let (history, _) = History::read(&tx, root, true)?;
            return if history.attempts.is_empty() {
                Ok((history, Vec::new()))
            } else {
                Err(BAD)
            };
        }
        if held(&current)? {
            return Err(BAD);
        }
        let (history, _) = History::read(&current, root, false)?;
        let mut warnings = err(current.prepare("SELECT channel_id FROM simulation_warnings"))?;
        let channels: Vec<String> = err(err(warnings.query_map([], |r| r.get(0)))?.collect())?;
        Ok((history, channels))
    };
    let checked = live
        .ok_or(BAD)
        .and_then(read)
        .and_then(|(history, channels)| {
            let (restored, through) = History::read(&tx, root, false)?;
            if stamp(&restored)? != stamp(&history)? {
                return Err(BAD);
            }
            for channel in channels {
                err(tx.execute(
                    "INSERT OR IGNORE INTO simulation_warnings(channel_id) VALUES(?1)",
                    [channel],
                ))?;
            }
            Ok((history, through))
        });
    err(tx.execute(
        "UPDATE simulated_sends SET status='uncertain' WHERE status='accepted'",
        [],
    ))?;
    reconcile(&tx, checked)?;
    err(tx.commit())
}

impl Store {
    /// The normal opener alone has a recovery file. Reading a prospective
    /// backup must not initialize one, or consult the live computer.
    pub(crate) fn recover_sends(
        &self,
        root: &Path,
        ids: &dyn IdSource,
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        // The person can review an unanswered preview. Never silently resume
        // the short window after yes but before a dispatch claim.
        err(tx.execute(
            "UPDATE simulated_sends SET status='canceled' WHERE status='queued'",
            [],
        ))?;
        reconcile(&tx, History::read(&tx, root, true))?;
        refresh_warnings(&tx, ids, now)?;
        err(tx.commit())
    }

    /// Append and sync the dispatch record *before* the simulator sees it.
    fn record(&self, root: &Path, job: &Job, claim: &Claim) -> Result<bool, RefusalCode> {
        let result = self.change(job, |tx| {
            let Ok((mut history, through)) = History::read(tx, root, false) else {
                hold(tx)?;
                return Ok(false);
            };
            if held(tx)?
                || history.attempts.len() != through
                || history.attempts.iter().any(|a| a.id == claim.id)
            {
                hold(tx)?;
                return Ok(false);
            }
            let (generation, message, shown): (String, String, String) = err(tx.query_row(
                "SELECT w.authority_generation,j.message_id,s.shown
                 FROM workspace w,simulated_sends s JOIN work j ON j.id=s.work_id
                 WHERE s.id=?1 AND j.id=?2 AND s.binding=?3 AND s.status='uncertain'",
                params![claim.id, job.id, claim.digest],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            ))?;
            let p = preview(&shown)?;
            history.attempts.push(Attempt {
                id: claim.id.clone(),
                at: claim.at,
                generation,
                channel: job.channel.clone(),
                message,
                audience: stamp(&(&claim.id, &p.account, &p.recipients))?,
                digest: claim.digest.clone(),
            });
            if history.write(root).is_err() {
                hold(tx)?;
                return Ok(false);
            }
            history.checkpoint(tx)?;
            Ok(true)
        })?;
        Ok(result == Some(true))
    }

    /// The one call is local and bounded. Stop and the last check serialize on
    /// the same write lock. A late receipt belongs only to its own attempt.
    pub(crate) fn handoff(
        &self,
        root: &Path,
        job: &Job,
        claim: &Claim,
        recheck_files: impl FnOnce() -> bool,
        now: impl FnOnce() -> Option<UnixMillis>,
    ) -> Result<Status, RefusalCode> {
        self.hook("simulation_begun");
        let observed = if self.record(root, job, claim)? {
            self.hook("simulation_before_handoff");
            // Stop must not wait for large files to be read. The simulator
            // receives only the approved digest, so it cannot reopen a file.
            let intact = recheck_files();
            self.change(job, |tx| {
                let recorded = History::read(tx, root, false).is_ok_and(|(history, through)| {
                    history.attempts.len() == through
                        && history
                            .attempts
                            .iter()
                            .any(|a| a.id == claim.id && a.digest == claim.digest)
                });
                if held(tx)? || !recorded {
                    hold(tx)?;
                    return Ok(Observation::NotHandedOver);
                }
                let (step, ordinal, shown): (i64, i64, String) = err(tx.query_row(
                    "SELECT step,ordinal,shown FROM simulated_sends
                     WHERE id=?1 AND work_id=?2 AND status='uncertain'",
                    params![claim.id, job.id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                ))?;
                let at = At {
                    work: &job.id,
                    step,
                    ordinal,
                };
                if !intact
                    || at.binding(tx, &claim.id, &shown)? != claim.digest
                    || now().is_none_or(|t| t.0 >= claim.expires)
                {
                    return Ok(Observation::NotHandedOver);
                }
                Ok(simulator(&claim.id, &claim.digest, || {
                    self.hook("simulator_received")
                }))
            })?
            .unwrap_or(Observation::NotHandedOver)
        } else {
            Observation::NotHandedOver
        };
        self.hook("simulation_before_receipt");
        let status = observed.status(&claim.id, &claim.digest);
        let name = match status {
            Status::Accepted => "accepted",
            Status::Canceled => "canceled",
            _ => return Ok(Status::Uncertain),
        };
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        write(
            &tx,
            "UPDATE simulated_sends SET status=?2 WHERE id=?1 AND status='uncertain' AND binding=?3",
            params![claim.id, name, claim.digest],
        )?;
        err(tx.commit())?;
        self.hook("simulation_receipt_saved");
        Ok(status)
    }
}

/// No address, text, file, socket or credentials. The fault tests observe this
/// boundary from another process and can drop the reply after acceptance.
fn simulator(attempt: &str, digest: &str, received: impl FnOnce()) -> Observation {
    received();
    Observation::Receipt {
        attempt: attempt.into(),
        digest: digest.into(),
    }
}
