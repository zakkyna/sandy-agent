//! The way to the brain: the person's own ChatGPT account, or for development
//! and tests a program on this computer.
use sandy_core::agent::{Brain, Entry, Step, ToolSpec, Trouble};
use sandy_core::ports::Cancellation;
use sandy_core::protocol_chat::{BrainControl, BrainState};
use std::io;
use std::path::Path;

pub struct Connection {}

impl Connection {
    /// `folder` is a private folder for the account and nothing else. `test_url`
    /// is the value of SANDY_BRAIN_URL and stands in for the account. Anything
    /// but http on 127.0.0.1 or [::1] is an error. `changed` is called when the
    /// state moves by itself.
    pub fn open(
        _folder: &Path,
        _test_url: Option<&str>,
        _changed: Box<dyn Fn() + Send + Sync>,
    ) -> io::Result<Self> {
        Ok(Self {})
    }
    pub fn state(&self) -> BrainState {
        BrainState::Missing { problem: None }
    }
    /// Starts, cancels or ends the sign-in and gives the state after it.
    pub fn control(&self, _control: BrainControl) -> BrainState {
        self.state()
    }
}

impl Brain for Connection {
    fn next(
        &self,
        _rules: &str,
        _talk: &[Entry],
        _tools: &[ToolSpec],
        _stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        Err(Trouble::NeedsBrain)
    }
    fn ready(&self) -> bool {
        matches!(self.state(), BrainState::Ready { .. })
    }
}
