use crate::ports::{Session, StoreTx};
use crate::protocol::{MessageRef, Receipt, RefusalCode, SubmitMessage};

pub enum Decision {
    Replay(Box<Receipt>),
    Accept(Option<MessageRef>),
}

pub fn authorize(session: &Session, authority: &str) -> Result<(), RefusalCode> {
    if session.authority_generation != authority {
        return Err(RefusalCode::Expired);
    }
    if session.actor != "owner" || session.device != "local" || session.device_generation != "1" {
        return Err(RefusalCode::Unavailable);
    }
    Ok(())
}

pub fn submit_message<T: StoreTx>(
    tx: &T,
    session: &Session,
    request: &SubmitMessage,
    fingerprint: &str,
    message_fingerprint: &str,
) -> Result<Decision, RefusalCode> {
    let authority = tx
        .authority()
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    authorize(session, &authority)?;
    if request.authority_generation != authority {
        return Err(RefusalCode::Expired);
    }
    if !session.grants.contains(&request.channel_id) {
        return Err(RefusalCode::Unavailable);
    }
    if let Some((previous, receipt)) = tx
        .receipt(&authority, &session.actor, &request.command_id)
        .map_err(|_| RefusalCode::StorageUnavailable)?
    {
        if !receipt
            .channel_id()
            .is_some_and(|channel| session.grants.iter().any(|grant| grant == channel))
        {
            return Err(RefusalCode::Unavailable);
        }
        return if previous == fingerprint {
            Ok(Decision::Replay(Box::new(receipt)))
        } else {
            Err(RefusalCode::Conflict)
        };
    }
    if !tx
        .target_available(&request.channel_id, request.reply_to.as_deref())
        .map_err(|_| RefusalCode::StorageUnavailable)?
    {
        return Err(RefusalCode::Unavailable);
    }
    if let Some((previous, message)) = tx
        .message(&session.actor, &request.client_message_id)
        .map_err(|_| RefusalCode::StorageUnavailable)?
    {
        if !session.grants.contains(&message.channel_id) {
            return Err(RefusalCode::Unavailable);
        }
        return if previous == message_fingerprint {
            Ok(Decision::Accept(Some(message)))
        } else {
            Err(RefusalCode::Conflict)
        };
    }
    Ok(Decision::Accept(None))
}
