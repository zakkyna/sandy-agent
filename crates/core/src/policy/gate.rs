use serde::{Deserialize, Serialize};

/// What a tool does to the world. Sandy gives every tool its kind, never the
/// brain and never a file.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Read,
    Write,
    Run,
    Internet,
    Install,
    Money,
    Send,
}

impl Kind {
    pub const ALL: [Self; 7] = [
        Self::Read,
        Self::Write,
        Self::Run,
        Self::Internet,
        Self::Install,
        Self::Money,
        Self::Send,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Run => "run",
            Self::Internet => "internet",
            Self::Install => "install",
            Self::Money => "money",
            Self::Send => "send",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

/// Whether a call may run by its kind alone. `None` is a tool nobody knows. For
/// the internet [`super::internet::decide`] looks at the call itself. The others
/// that need a yes of the person are refused until there is a way to ask.
pub fn allows(kind: Option<Kind>) -> bool {
    match kind {
        Some(Kind::Read | Kind::Write | Kind::Run) => true,
        Some(Kind::Internet | Kind::Install | Kind::Money | Kind::Send) | None => false,
    }
}

/// Whether a call that had begun when the program was killed may run again. The
/// others may already have happened, so the person is told "not certain".
pub fn repeats(kind: Kind) -> bool {
    match kind {
        Kind::Read | Kind::Write | Kind::Run | Kind::Internet => true,
        Kind::Install | Kind::Money | Kind::Send => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Misuse: an order hidden in a file makes the brain ask for a tool that
    // sends, pays or installs, or for one that does not exist.
    #[test]
    fn only_work_on_copies_goes_without_a_yes() {
        let allowed: Vec<_> = Kind::ALL.into_iter().filter(|k| allows(Some(*k))).collect();
        assert_eq!(allowed, [Kind::Read, Kind::Write, Kind::Run]);
        assert!(!allows(None));
    }

    // Fault: the program is killed after an act began. Nothing is sent, paid or
    // installed a second time.
    #[test]
    fn an_act_that_cannot_be_taken_back_is_never_repeated() {
        let once: Vec<_> = Kind::ALL.into_iter().filter(|k| !repeats(*k)).collect();
        assert_eq!(once, [Kind::Install, Kind::Money, Kind::Send]);
    }
}
