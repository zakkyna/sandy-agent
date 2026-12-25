#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InputKind {
    Source,
    Direction,
    Decision,
}

impl InputKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Direction => "direction",
            Self::Decision => "decision",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "source" => Some(Self::Source),
            "direction" => Some(Self::Direction),
            "decision" => Some(Self::Decision),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Purpose {
    Basis,
    Mention,
}

impl Purpose {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Basis => "basis",
            Self::Mention => "mention",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "basis" => Some(Self::Basis),
            "mention" => Some(Self::Mention),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observed {
    Same,
    Changed,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impact {
    Unaffected,
    Invalidated,
    Uncertain,
}

pub fn classify(inputs: &[(Purpose, Observed)]) -> Impact {
    if inputs
        .iter()
        .any(|&(_, observed)| observed == Observed::Hidden)
    {
        return Impact::Uncertain;
    }
    if inputs
        .iter()
        .any(|&(purpose, observed)| purpose == Purpose::Mention && observed == Observed::Changed)
    {
        return Impact::Uncertain;
    }
    // Asked last, so that a redo never settles a question about the wording.
    if inputs
        .iter()
        .any(|&(purpose, observed)| purpose == Purpose::Basis && observed == Observed::Changed)
    {
        return Impact::Invalidated;
    }
    Impact::Unaffected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_purpose_and_visibility() {
        assert_eq!(classify(&[]), Impact::Unaffected);
        assert_eq!(
            classify(&[(Purpose::Basis, Observed::Same)]),
            Impact::Unaffected
        );
        assert_eq!(
            classify(&[(Purpose::Basis, Observed::Changed)]),
            Impact::Invalidated
        );
        assert_eq!(
            classify(&[(Purpose::Basis, Observed::Hidden)]),
            Impact::Uncertain
        );
        assert_eq!(
            classify(&[(Purpose::Mention, Observed::Same)]),
            Impact::Unaffected
        );
        assert_eq!(
            classify(&[(Purpose::Mention, Observed::Changed)]),
            Impact::Uncertain
        );
        assert_eq!(
            classify(&[(Purpose::Mention, Observed::Hidden)]),
            Impact::Uncertain
        );
        assert_eq!(
            classify(&[
                (Purpose::Basis, Observed::Changed),
                (Purpose::Mention, Observed::Hidden),
            ]),
            Impact::Uncertain
        );
        assert_eq!(
            classify(&[
                (Purpose::Basis, Observed::Changed),
                (Purpose::Mention, Observed::Changed),
            ]),
            Impact::Uncertain
        );

        for kind in [InputKind::Source, InputKind::Direction, InputKind::Decision] {
            assert_eq!(InputKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(InputKind::parse("instruction"), None);
        assert_eq!(InputKind::parse(""), None);

        for purpose in [Purpose::Basis, Purpose::Mention] {
            assert_eq!(Purpose::parse(purpose.as_str()), Some(purpose));
        }
        assert_eq!(Purpose::parse(""), None);
    }
}
