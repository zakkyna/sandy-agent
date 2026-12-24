use std::collections::HashSet;

pub fn covers_exactly(visible: &[String], included: &[String], exceptions: &[String]) -> bool {
    let expected: HashSet<&str> = visible.iter().map(String::as_str).collect();
    let mut actual = HashSet::new();
    expected.len() == visible.len()
        && included
            .iter()
            .chain(exceptions)
            .all(|id| actual.insert(id.as_str()))
        && actual == expected
}

pub struct ScopeSnapshot {
    pub decision: String,
    pub revision: String,
    pub members: Vec<String>,
    pub expires: u64,
    pub invalidated: bool,
}

impl ScopeSnapshot {
    pub fn is_current(
        &self,
        decision: &str,
        expected: &str,
        current: Option<&str>,
        members: &[String],
        now: u64,
    ) -> bool {
        !self.invalidated
            && self.decision == decision
            && self.revision == expected
            && current == Some(expected)
            && now < self.expires
            && self.members == members
    }
}
