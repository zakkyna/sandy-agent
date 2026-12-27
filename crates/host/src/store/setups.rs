//! A setup, the unchanged approval it consumes and the private bytes it enables.
use super::journal::Job;
use super::*;
use crate::capability::{Data, Review, hash};
use sandy_core::policy::capability::{LIFETIME, Package, Preview, Status, ToolQuestion, ToolSetup};
use sandy_core::policy::internet::Answer;
use sandy_core::protocol_control::{AnswerQuestion, RemoveTool};

const BAD: RefusalCode = RefusalCode::StorageUnavailable;

fn json<T: serde::Serialize>(data: &T) -> Result<String, RefusalCode> {
    serde_json::to_string(data).map_err(|_| BAD)
}

pub(super) fn cancel(db: &Connection, work: &str) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE tool_setups SET status='canceled',shown=NULL
         WHERE work_id=?1 AND status IN ('waiting','queued')",
        [work],
    )?;
    Ok(())
}

/// Reuse needs the same independently reviewed release, computer, active
/// owner and channel. Each use has its own selection and call below.
fn scope(db: &Connection, work: &str, review: &Review) -> Result<String, RefusalCode> {
    let context: String = err(db.query_row(
        "SELECT json_array(s.id,s.host_id,s.ownership_generation,s.authority_generation,
                           m.actor,m.channel_id,?2)
         FROM workspace s, work w JOIN messages m ON m.id=w.message_id
         WHERE w.id=?1 AND m.clock IS NULL AND s.activation='active'",
        params![work, json(review)?],
        |r| r.get(0),
    ))?;
    Ok(migrate::digest(&context))
}

fn binding(
    db: &Connection,
    work: &str,
    at: (i64, i64),
    id: &str,
    scope: &str,
    shown: &str,
) -> Result<String, RefusalCode> {
    let call: String = err(db.query_row(
        "SELECT json_array(w.id,w.revision,c.step,c.ordinal,c.arguments,?4,?5,?6)
         FROM calls c JOIN work w ON w.id=c.work_id
         WHERE w.id=?1 AND c.step=?2 AND c.ordinal=?3 AND c.tool='run_program' AND c.kind='install'",
        params![work, at.0, at.1, id, scope, shown],
        |r| r.get(0),
    ))?;
    Ok(migrate::digest(&call))
}

pub(crate) enum Plan {
    Waiting,
    Refused(&'static str),
    Start(Box<Claim>),
}

pub(crate) struct Claim {
    id: String,
    at: (i64, i64),
    scope: String,
    binding: String,
    shown: String,
    expires_at: u64,
    first: bool,
    review: Review,
}

impl Store {
    pub(super) fn decide_setup(
        &self,
        tx: &Transaction<'_>,
        request: &AnswerQuestion,
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        let id = &request.question_id;
        if request.answer == Answer::No {
            return write(
                tx,
                "UPDATE tool_setups SET status='declined',shown=NULL WHERE id=?1",
                [id],
            );
        }
        type Waiting = (String, i64, i64, String, String, String);
        let (work, step, ordinal, shown, expected, seal): Waiting = err(tx.query_row(
            "SELECT work_id,step,ordinal,shown,scope,binding FROM tool_setups
             WHERE id=?1 AND status='waiting'",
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
        let ToolQuestion::Install(offer) = serde_json::from_str(&shown).map_err(|_| BAD)?;
        if offer.expires_at <= now.0 {
            return Err(RefusalCode::Expired);
        }
        let review = self
            .review(&offer.package.tool_id, now)
            .ok_or(RefusalCode::Unavailable)?;
        if offer.package != review.package
            || scope(tx, &work, &review)? != expected
            || binding(tx, &work, (step, ordinal), id, &expected, &shown)? != seal
        {
            return Err(RefusalCode::Conflict);
        }
        write(
            tx,
            "UPDATE tool_setups SET status='queued' WHERE id=?1",
            [id],
        )
    }

    pub(crate) fn plan_tool(
        &self,
        job: &Job,
        at: (i64, i64),
        candidate: Option<Preview>,
        new_id: &str,
        now: UnixMillis,
    ) -> Result<Option<Plan>, RefusalCode> {
        self.change(job, |tx| {
            let stale = || -> Result<Plan, RefusalCode> {
                err(cancel(tx, &job.id))?;
                Ok(Plan::Refused("The reviewed tool, permission or selected files are no longer available."))
            };
            let Some(mut offer) = candidate else { return stale() };
            let tool = &offer.package.tool_id;
            let Some(review) = self.review(tool, now).filter(|r| r.package == offer.package) else {
                return stale();
            };
            let access = scope(tx, &job.id, &review)?;
            type Prior = (String, String, String, Option<String>, String, String);
            let prior: Option<Prior> = err(tx.query_row(
                "SELECT id,work_id,status,shown,scope,binding FROM tool_setups
                 WHERE work_id=?1 OR (channel_id=?2 AND tool_id=?3
                    AND status IN ('waiting','queued','uncertain','ready'))
                 ORDER BY work_id=?1 DESC LIMIT 1",
                params![job.id, job.channel, tool],
                |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)),
            ).optional())?;
            let Some((id, work, status, shown, original, seal)) = prior else {
                offer.expires_at = now.0.saturating_add(LIFETIME).min(review.valid_until);
                let shown = json(&ToolQuestion::Install(offer))?;
                let seal = binding(tx, &job.id, at, new_id, &access, &shown)?;
                write(tx,
                    "INSERT INTO tool_setups(id,work_id,channel_id,step,ordinal,tool_id,package,shown,scope,binding,status)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'waiting')",
                    params![new_id,job.id,job.channel,at.0,at.1,review.package.tool_id,json(&review.package)?,shown,access,seal],
                )?;
                write(tx, "UPDATE work SET state='needs_permission' WHERE id=?1", [&job.id])?;
                return Ok(Plan::Waiting);
            };
            let first = match status.as_str() {
                "declined" => return Ok(Plan::Refused("The person declined this setup. Do not ask again.")),
                "ready" => false,
                "queued" if work == job.id => true,
                _ => return stale(),
            };
            if access != original { return stale() }
            offer.expires_at = if first {
                let ToolQuestion::Install(issued) = serde_json::from_str(shown.as_deref().ok_or(BAD)?)
                    .map_err(|_| BAD)?;
                issued.expires_at
            } else {
                review.valid_until
            };
            let expires_at = offer.expires_at;
            let fresh = json(&ToolQuestion::Install(offer))?;
            let bound = binding(tx, &job.id, at, &id, &access, &fresh)?;
            if now.0 >= expires_at || (first && (shown.as_ref() != Some(&fresh) || bound != seal)) {
                return stale();
            }
            write(tx,
                "UPDATE calls SET begun=?4 WHERE work_id=?1 AND step=?2 AND ordinal=?3
                 AND begun IS NULL AND ended IS NULL",
                params![job.id,at.0,at.1,now.0 as i64],
            )?;
            if first {
                write(tx,
                    "UPDATE tool_setups SET status='uncertain',shown=NULL WHERE id=?1 AND status='queued'",
                    [&id],
                )?;
            }
            Ok(Plan::Start(Box::new(Claim {
                id, at, scope:access, binding:bound, shown:fresh, expires_at, first, review,
            })))
        })
    }

    /// Last check while the same write lock excludes a stop or removal.
    fn current(
        &self,
        tx: &Transaction<'_>,
        job: &Job,
        claim: &Claim,
        now: UnixMillis,
    ) -> Result<bool, RefusalCode> {
        let status = if claim.first { "uncertain" } else { "ready" };
        let active: bool = err(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM tool_setups WHERE id=?1 AND scope=?2 AND status=?3
             AND tool_id=?4 AND package=?5 AND (?6=0 OR binding=?7))",
            params![
                claim.id,
                claim.scope,
                status,
                claim.review.package.tool_id,
                json(&claim.review.package)?,
                claim.first,
                claim.binding
            ],
            |r| r.get(0),
        ))?;
        Ok(active
            && now.0 < claim.expires_at
            && self.review(&claim.review.package.tool_id, now).as_ref() == Some(&claim.review)
            && scope(tx, &job.id, &claim.review)? == claim.scope
            && binding(tx, &job.id, claim.at, &claim.id, &claim.scope, &claim.shown)?
                == claim.binding)
    }

    /// Fetch only the approved release, or read the private copy. No input
    /// file or model-supplied address is available to this operation.
    pub(crate) fn tool_payload(
        &self,
        job: &Job,
        claim: &Claim,
        now: impl FnOnce() -> UnixMillis,
    ) -> Result<Option<Vec<u8>>, RefusalCode> {
        let payload = self.change(job, |tx| {
            if !self.current(tx, job, claim, now())? {
                return Ok(None);
            }
            let bytes = if claim.first {
                self.tool_source
                    .as_ref()
                    .and_then(|s| s.obtain(&claim.review.package))
            } else {
                err(tx.query_row(
                    "SELECT payload FROM tool_setups WHERE id=?1",
                    [&claim.id],
                    |r| r.get(0),
                ))?
            };
            Ok(bytes.filter(|bytes| claim.review.matches(bytes)))
        })?;
        Ok(payload.flatten())
    }

    pub(crate) fn apply_tool(
        &self,
        job: &Job,
        claim: &Claim,
        payload: &[u8],
        input: &[Data],
        now: impl Fn() -> UnixMillis,
    ) -> Result<Option<Data>, RefusalCode> {
        Ok(self
            .change(job, |tx| {
                let Some(source) = self.tool_source.as_ref() else {
                    return Ok(None);
                };
                let ToolQuestion::Install(approved) =
                    serde_json::from_str(&claim.shown).map_err(|_| BAD)?;
                if !claim.review.matches(payload)
                    || approved.files.len() != input.len()
                    || !approved.files.iter().zip(input).all(|(file, data)| {
                        file.media_type == data.media_type
                            && file.size == data.bytes.len() as u64
                            && hash(&data.bytes) == file.digest
                            && approved.package.accepts.contains(&data.media_type)
                    })
                    || !self.current(tx, job, claim, now())?
                    || !source
                        .probe(payload, b"sample")
                        .is_some_and(|p| claim.review.isolated(&p))
                    || !self.current(tx, job, claim, now())?
                {
                    return Ok(None);
                }
                Ok(source.apply(payload, input))
            })?
            .flatten())
    }

    /// Publish the package only after digest, isolation and output checks.
    pub(crate) fn activate_tool(
        &self,
        job: &Job,
        claim: &Claim,
        payload: &[u8],
        now: impl FnOnce() -> UnixMillis,
    ) -> Result<bool, RefusalCode> {
        Ok(self.change(job, |tx| {
            if !claim.review.matches(payload) || !self.current(tx, job, claim, now())? { return Ok(false) }
            if claim.first {
                write(tx,
                    "UPDATE tool_setups SET status='ready',payload=?2 WHERE id=?1 AND status='uncertain'",
                    params![claim.id,payload],
                )?;
            }
            Ok(true)
        })? == Some(true))
    }

    pub(crate) fn disable_tool(&self, job: &Job, claim: &Claim) -> Result<(), RefusalCode> {
        self.change(job, |tx| {
            err(tx.execute(
                "UPDATE tool_setups SET status='unavailable',payload=NULL
                 WHERE id=?1 AND scope=?2 AND status IN ('uncertain','ready')",
                params![claim.id, claim.scope],
            ))
        })?;
        Ok(())
    }

    /// Trust can be withdrawn between requests. Forget the stored bytes and
    /// seal off the old approval, including a preview on another screen.
    pub(crate) fn audit_tools(
        &self,
        session: &Session,
        channel: &str,
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        self.authorize(session, &session.authority_generation)?;
        if !session.grants.iter().any(|c| c == channel) {
            return Err(RefusalCode::Unavailable);
        }
        let mut db = self.db()?;
        let stale = {
            let mut query = err(db.prepare(
                "SELECT id,work_id,tool_id,package,scope,payload,
                        status='ready' OR COALESCE(shown->>'$.expiresAt'>?2,0)
                 FROM tool_setups
                 WHERE channel_id=?1 AND status IN ('waiting','queued','ready')",
            ))?;
            let mut rows = err(query.query(params![channel, now.0 as i64]))?;
            let mut stale = Vec::<String>::new();
            while let Some(row) = err(rows.next())? {
                let tool: String = err(row.get(2))?;
                if err(row.get::<_, bool>(6))?
                    && let Some(review) = self.review(&tool, now)
                {
                    let work: String = err(row.get(1))?;
                    let payload: Option<Vec<u8>> = err(row.get(5))?;
                    if err(row.get::<_, String>(3))? == json(&review.package)?
                        && scope(&db, &work, &review)? == err(row.get::<_, String>(4))?
                        && payload.is_none_or(|p| review.matches(&p))
                    {
                        continue;
                    }
                }
                stale.push(err(row.get(0))?);
            }
            stale
        };
        if !stale.is_empty() {
            let tx = self.write_tx(&mut db)?;
            for id in stale {
                write(
                    &tx,
                    "UPDATE tool_setups SET status='unavailable',payload=NULL,shown=NULL WHERE id=?1",
                    [id],
                )?;
            }
            questions::go_on(&tx)?;
            err(tx.commit())?;
        }
        Ok(())
    }

    pub(crate) fn tool_setups(&self, channel: &str) -> Result<Vec<ToolSetup>, RefusalCode> {
        let db = self.db()?;
        let mut query = err(db.prepare(
            "SELECT w.message_id,t.id,t.package,t.status FROM tool_setups t
             JOIN work w ON w.id=t.work_id WHERE t.channel_id=?1
             AND t.status NOT IN ('waiting','queued') ORDER BY t.rowid",
        ))?;
        let mut rows = err(query.query([channel]))?;
        let mut setups = Vec::new();
        while let Some(row) = err(rows.next())? {
            let package: Package =
                serde_json::from_str(&err(row.get::<_, String>(2))?).map_err(|_| BAD)?;
            let status = match err(row.get::<_, String>(3))?.as_str() {
                "ready" => Status::Ready,
                "declined" => Status::Declined,
                "canceled" => Status::Canceled,
                "unavailable" => Status::Unavailable,
                "removed" => Status::Removed,
                _ => Status::Uncertain,
            };
            setups.push(ToolSetup {
                message_id: err(row.get(0))?,
                question_id: err(row.get(1))?,
                tool_id: package.tool_id,
                name: package.name,
                version: package.version,
                digest: package.digest,
                status,
            });
        }
        Ok(setups)
    }

    pub(crate) fn remove_tool(
        &self,
        session: &Session,
        request: &RemoveTool,
        change: io::Result<String>,
        now: UnixMillis,
    ) -> Result<Receipt, RefusalCode> {
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let authority = ReadTx(&tx).authority().map_err(|_| BAD)?;
        submit_message::authorize(session, &authority)?;
        if request.authority_generation != authority {
            return Err(RefusalCode::Expired);
        }
        let target: Option<(String, String)> = err(tx
            .query_row(
                "SELECT t.work_id,t.channel_id FROM tool_setups t JOIN work w ON w.id=t.work_id
             JOIN messages m ON m.id=w.message_id WHERE t.id=?1 AND m.actor=?2",
                params![request.question_id, session.actor],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let (work, _) = target
            .filter(|(_, channel)| session.grants.contains(channel))
            .ok_or(RefusalCode::Unavailable)?;
        let fingerprint =
            Sha256Fingerprint.fingerprint(&serde_json::to_value(request).map_err(|_| BAD)?)?;
        if let Some((old, receipt)) = ReadTx(&tx)
            .receipt(&authority, &session.actor, &request.command_id)
            .map_err(|_| BAD)?
        {
            return if old == fingerprint {
                Ok(receipt)
            } else {
                Err(RefusalCode::Conflict)
            };
        }
        if err(tx.execute(
            "UPDATE tool_setups SET status='removed',payload=NULL
             WHERE id=?1 AND tool_id=?2 AND package->>'$.digest'=?3
             AND status IN ('ready','unavailable','uncertain')",
            params![request.question_id, request.tool_id, request.digest],
        ))? != 1
        {
            return Err(RefusalCode::Conflict);
        }
        let receipt = Receipt {
            command_id: request.command_id.clone(),
            change: change.map_err(|_| BAD)?,
            message: None,
            work: vec![],
            interpretation: "applied".into(),
            applied: Some(vec![work]),
            held: Some(vec![]),
            draft: None,
        };
        keep_receipt(&tx, &authority, &session.actor, &fingerprint, &receipt, now)?;
        err(tx.commit())?;
        Ok(receipt)
    }
}
