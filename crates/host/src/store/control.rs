use super::*;
use sandy_core::protocol_control::ControlWork;
use sandy_core::use_cases::control_work::{Outcome, control_work};
use sandy_core::work::state::WorkState;

impl Store {
    pub(crate) fn control_work(
        &self,
        session: &Session,
        request: &ControlWork,
        // What the person could read of an answer being written.
        shown: Option<&str>,
        change: io::Result<String>,
        now: UnixMillis,
    ) -> Result<Receipt, RefusalCode> {
        let fingerprint = Sha256Fingerprint.fingerprint(
            &serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?,
        )?;
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let authority = ReadTx(&tx)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        if request.authority_generation != authority {
            return Err(RefusalCode::Expired);
        }
        type Target = (i64, String, String, String);
        let target: Option<Target> = err(tx.query_row("SELECT w.revision,w.state,m.id,m.channel_id FROM work w JOIN messages m ON m.id=w.message_id WHERE w.id=?1", [&request.work_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional())?;
        // Hidden and unknown work are refused alike.
        let (revision, state, message, _) = target
            .filter(|(.., channel)| session.grants.contains(channel))
            .ok_or(RefusalCode::Unavailable)?;
        if let Some((old, receipt)) = ReadTx(&tx)
            .receipt(&authority, &session.actor, &request.command_id)
            .map_err(|_| RefusalCode::StorageUnavailable)?
        {
            return if old == fingerprint {
                Ok(receipt)
            } else {
                Err(RefusalCode::Conflict)
            };
        }
        if revision.to_string() != request.expected_revision {
            return Err(RefusalCode::Conflict);
        }
        let state = WorkState::parse(&state).ok_or(RefusalCode::StorageUnavailable)?;
        let outcome = control_work(state, request.control);
        // A guest send is never sent again, so it is not resumed.
        if matches!(outcome, Outcome::Resumed)
            && err(tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM guest_sends WHERE work_id=?1)",
                [&request.work_id],
                |r| r.get::<_, bool>(0),
            ))?
        {
            return Err(RefusalCode::InvalidRequest);
        }
        let next = match outcome {
            Outcome::Unchanged => state,
            Outcome::Paused => WorkState::Paused,
            Outcome::Stopped => WorkState::Stopped,
            Outcome::Resumed if inputs::missing(&tx, &message)? => WorkState::PendingInputs,
            Outcome::Resumed => WorkState::Pending,
        };
        if next != state {
            // The new revision shuts out whoever still works on the job.
            err(sends::cancel(&tx, &request.work_id, now))?;
            err(setups::cancel(&tx, &request.work_id))?;
            write(
                &tx,
                "UPDATE work SET state=?2,revision=revision+1,trouble=NULL,billing_unknown=0,go_on_at=NULL WHERE id=?1",
                params![request.work_id, next.as_str()],
            )?;
        }
        if next == WorkState::Stopped && next != state {
            write(
                &tx,
                "UPDATE work SET stopped_writing=?2 WHERE id=?1",
                params![request.work_id, shown],
            )?;
        }
        let receipt = Receipt {
            command_id: request.command_id.clone(),
            change: change.map_err(|_| RefusalCode::StorageUnavailable)?,
            message: None,
            work: vec![serde_json::json!({"workId":request.work_id,"state":next.as_str()})],
            interpretation: "applied".into(),
            applied: Some(vec![request.work_id.clone()]),
            held: Some(vec![]),
            draft: None,
        };
        keep_receipt(&tx, &authority, &session.actor, &fingerprint, &receipt, now)?;
        err(tx.commit())?;
        Ok(receipt)
    }
}
