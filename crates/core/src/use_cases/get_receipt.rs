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
    if !receipt
        .channel_id()
        .is_some_and(|channel| session.grants.iter().any(|grant| grant == channel))
    {
        return Err(RefusalCode::Unavailable);
    }
    Ok(receipt)
}
