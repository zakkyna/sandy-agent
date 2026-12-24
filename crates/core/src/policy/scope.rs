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
