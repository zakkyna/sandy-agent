//! A grant is attached to a new job once. A reconnect or changed readers
//! require a new choice. A worker never repeats a review after an interruption.
use super::*;
use crate::store::journal::Job;
use sandy_core::agent::Usage;
use sandy_core::policy::review::{other, pair, requested};
use sandy_core::protocol_chat::{
    BrainMaker, BrainState, BrainView, ReviewOutcome, ReviewStatus, ReviewView,
};

pub(crate) struct Access {
    pub view: ReviewView,
    pub service: Option<BrainMaker>,
    pub revision: String,
    pub terms: String,
}

/// Counts change as the person uses the service, independently of who may
/// read their work. Availability and the applicable limits are checked afresh
/// by the connection at each call.
fn identity(state: &BrainState) -> BrainState {
    match state {
        BrainState::Ready { with, .. } => BrainState::Ready {
            with: *with,
            free: None,
        },
        _ => state.clone(),
    }
}

impl Store {
    pub(crate) fn review_access(
        &self,
        lead: &BrainView,
        second: BrainView,
    ) -> Result<Option<Access>, RefusalCode> {
        // A connected primary does not make the other plan available.
        // Keep an existing connection visible so it can be withdrawn.
        let offered = other(&lead.state).is_some_and(|maker| {
            lead.ways.contains_key(&maker) && second.ways.contains_key(&maker)
        });
        if matches!(
            lead.state,
            BrainState::Ready {
                with: BrainMaker::Test,
                ..
            }
        ) || (!offered && matches!(second.state, BrainState::Missing { .. }))
        {
            return Ok(None);
        }
        let (revision, permitted): (String, Option<String>) = err(self.db()?.query_row(
            "SELECT revision,permitted FROM review_setting WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ))?;
        let service = pair(lead, &second);
        let terms = migrate::digest(
            &serde_json::to_string(&(
                "request-and-draft-text-v1",
                identity(&lead.state),
                identity(&second.state),
                service,
                &lead.ways,
            ))
            .map_err(|_| RefusalCode::StorageUnavailable)?,
        );
        Ok(Some(Access {
            view: ReviewView {
                revision: migrate::digest(&format!("{revision} {terms}")),
                automatic: service.is_some() && permitted.as_ref() == Some(&terms),
                brain: second.state,
            },
            revision,
            service,
            terms,
        }))
    }

    pub(crate) fn change_review(
        &self,
        expected: Option<&str>,
        permit: Option<&str>,
    ) -> Result<(), RefusalCode> {
        let count = err(self.db()?.execute(
            "UPDATE review_setting SET revision=hex(randomblob(16)), permitted=?1
             WHERE id=1 AND (?2 IS NULL OR revision=?2)",
            params![permit, expected],
        ))?;
        if count != 1 {
            return Err(RefusalCode::Conflict);
        }
        Ok(())
    }

    /// Consume before either call. Only committing a completed answer can
    /// replace 'skipped'. A simple answer needs no automatic second opinion.
    pub(crate) fn take_review(
        &self,
        job: &Job,
        substantial: bool,
    ) -> Result<Option<String>, RefusalCode> {
        let grant: Option<(String, bool)> = err(self
            .db()?
            .query_row(
                "SELECT seen, requested FROM reviews WHERE work_id=?1 AND status='pending'",
                [&job.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let Some((seen, explicit)) = grant else {
            return Ok(None);
        };
        let result = self.change(job, |tx| {
            if !substantial && !explicit {
                write(
                    tx,
                    "DELETE FROM reviews WHERE work_id=?1 AND status='pending'",
                    [&job.id],
                )?;
                return Ok(None);
            }
            write(
                tx,
                "UPDATE reviews SET status='skipped' WHERE work_id=?1 AND status='pending'",
                [&job.id],
            )?;
            Ok(Some(seen))
        })?;
        Ok(result.flatten())
    }

    pub(crate) fn count_review(&self, job: &Job, usage: Usage) -> Result<(), RefusalCode> {
        self.change(job, |tx| write(tx,
            "UPDATE reviews SET used_input=used_input+?2, used_output=used_output+?3 WHERE work_id=?1",
            params![job.id, usage.input as i64, usage.output as i64],
        ))?;
        Ok(())
    }
}

pub(super) fn reserve(
    tx: &Transaction<'_>,
    id: &str,
    request: &SubmitMessage,
    access: Option<&Access>,
) -> Result<(), RefusalCode> {
    if !requested(
        request.review.as_ref(),
        request.pace.unwrap_or_default(),
        access.map(|a| &a.view),
    )? {
        return Ok(());
    }
    let access = access.ok_or(RefusalCode::Unavailable)?;
    let service = match access.service {
        Some(BrainMaker::Chatgpt) => "chatgpt",
        Some(BrainMaker::Openrouter) => "openrouter",
        _ => return Err(RefusalCode::Unavailable),
    };
    let count = err(tx.execute(
        "INSERT INTO reviews(work_id, revision, seen, service, requested)
         SELECT ?1, revision, ?2, ?3, ?4 FROM review_setting WHERE revision=?5",
        params![
            id,
            access.view.revision,
            service,
            request.review.is_some(),
            access.revision
        ],
    ))?;
    if count != 1 {
        return Err(RefusalCode::Conflict);
    }
    Ok(())
}

/// Recheck withdrawal in the same transaction that delivers these words.
pub(super) fn finish<'a>(
    tx: &Transaction<'_>,
    id: &str,
    original: &'a str,
    reviewed: Option<&'a str>,
) -> Result<&'a str, RefusalCode> {
    let Some(revised) = reviewed else {
        return Ok(original);
    };
    let status = if original == revised {
        "unchanged"
    } else {
        "revised"
    };
    let count = err(tx.execute(
        "UPDATE reviews SET status=?2 WHERE work_id=?1 AND status='skipped'
         AND revision=(SELECT revision FROM review_setting WHERE id=1)",
        params![id, status],
    ))?;
    Ok(if count == 1 { revised } else { original })
}

pub(super) fn outcome(db: &Connection, id: &str) -> Result<Option<ReviewOutcome>, RefusalCode> {
    err(db
        .query_row(
            "SELECT service,status FROM reviews WHERE work_id=?1",
            [id],
            |r| {
                let with = match r.get::<_, String>(0)?.as_str() {
                    "chatgpt" => BrainMaker::Chatgpt,
                    "openrouter" => BrainMaker::Openrouter,
                    _ => return Err(rusqlite::Error::InvalidQuery),
                };
                let status = match r.get::<_, String>(1)?.as_str() {
                    "unchanged" => ReviewStatus::Unchanged,
                    "revised" => ReviewStatus::Revised,
                    _ => ReviewStatus::Skipped,
                };
                Ok(ReviewOutcome { with, status })
            },
        )
        .optional())
}
