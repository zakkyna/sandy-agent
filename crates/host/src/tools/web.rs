//! Reading a page of the web.
use super::Job;
use sandy_core::agent::Outcome;
use sandy_core::policy::address::Address;
use sandy_core::ports::Cancellation;

pub(super) const NAME: &str = "open_address";

/// Fetches one public page or PDF and saves its whole text in work/. An error
/// means that nothing left this computer, not even the name of the site to be
/// looked up. After that it is `Outcome::Done`, with `failed` in its `web` when
/// no page came.
pub(super) fn open_address(
    _job: &Job,
    _address: &Address,
    _stop: &dyn Cancellation,
) -> Result<Outcome, String> {
    Err("Opening a page is not available yet.".into())
}
