#[derive(Clone, Copy, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkState {
    /// Work is ready to start.
    Pending,
    /// Work is waiting for its inputs.
    PendingInputs,
    /// Work is currently running.
    Running,
    /// Work is waiting for a response.
    Waiting,
    /// Work needs permission.
    NeedsPermission,
    /// Work changed and needs attention.
    Changed,
    /// Work is paused.
    Paused,
    /// Work was interrupted.
    Interrupted,
    /// Work needs review.
    NeedsReview,
    /// Work is finished.
    Finished,
    /// Work was stopped.
    Stopped,
}

impl WorkState {
    pub const ALL: [Self; 11] = [
        Self::Pending,
        Self::PendingInputs,
        Self::Running,
        Self::Waiting,
        Self::NeedsPermission,
        Self::Changed,
        Self::Paused,
        Self::Interrupted,
        Self::NeedsReview,
        Self::Finished,
        Self::Stopped,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::PendingInputs => "pending_inputs",
            Self::Running => "running",
            Self::Waiting => "waiting",
            Self::NeedsPermission => "needs_permission",
            Self::Changed => "changed",
            Self::Paused => "paused",
            Self::Interrupted => "interrupted",
            Self::NeedsReview => "needs_review",
            Self::Finished => "finished",
            Self::Stopped => "stopped",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.as_str() == value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_states_are_one_closed_set() {
        let names: Vec<_> = WorkState::ALL.iter().map(|state| state.as_str()).collect();
        for state in WorkState::ALL {
            assert_eq!(WorkState::parse(state.as_str()), Some(state));
        }
        for (index, name) in names.iter().enumerate() {
            assert!(!names[index + 1..].contains(name));
        }
        assert_eq!(WorkState::parse("ready"), None);
        assert_eq!(WorkState::parse(""), None);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    InputChanged,
    InputHidden,
    WordingCheck,
    ChecksFailed,
    WorkerFailed,
}
impl Reason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InputChanged => "input_changed",
            Self::InputHidden => "input_hidden",
            Self::WordingCheck => "wording_check",
            Self::ChecksFailed => "checks_failed",
            Self::WorkerFailed => "worker_failed",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::InputChanged,
            Self::InputHidden,
            Self::WordingCheck,
            Self::ChecksFailed,
            Self::WorkerFailed,
        ]
        .into_iter()
        .find(|reason| reason.as_str() == value)
    }
}
