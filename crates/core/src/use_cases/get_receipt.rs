use super::submit_message::authorize;
use crate::ports::{Session, StoreTx};
use crate::protocol::{Receipt, RefusalCode};

pub fn get_receipt<T: StoreTx>(
    tx: &T,
    session: &Session,
    command_id: &str,
) -> Result<Receipt, RefusalCode> {
    let authority = tx
        .authority()
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    authorize(session, &authority)?;
    let (_, receipt) = tx
        .receipt(&authority, &session.actor, command_id)
        .map_err(|_| RefusalCode::StorageUnavailable)?
        .ok_or(RefusalCode::Unavailable)?;
    // A control carries no message, so its channel is that of its work.
    let channel = match receipt.channel_id() {
        Some(channel) => Some(channel.to_string()),
        None => match receipt
            .work
            .first()
            .and_then(|work| work["workId"].as_str())
        {
            Some(work) => tx
                .work_channel(work)
                .map_err(|_| RefusalCode::StorageUnavailable)?,
            None => None,
        },
    };
    if !channel.is_some_and(|channel| session.grants.contains(&channel)) {
        return Err(RefusalCode::Unavailable);
    }
    Ok(receipt)
}
