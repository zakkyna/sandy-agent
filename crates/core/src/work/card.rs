use serde::{Deserialize, Serialize};

/// A row as it is printed on a page or in a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub name: String,
    pub amount: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Changed {
    /// The position in the newer list.
    pub row: usize,
    pub before: String,
    pub after: String,
}

/// The older row each newer row stands for: the one at the same position when
/// the names match, otherwise the same occurrence of the name.
fn partners<'a>(before: &'a [Row], after: &'a [Row]) -> Vec<Option<&'a Row>> {
    after
        .iter()
        .enumerate()
        .map(|(position, row)| {
            let same = |other: &&Row| other.name == row.name;
            before.get(position).filter(same).or_else(|| {
                let occurrence = after[..position].iter().filter(same).count();
                before.iter().filter(same).nth(occurrence)
            })
        })
        .collect()
}

/// The amounts that differ. A row without a partner is not a change.
pub fn changes(before: &[Row], after: &[Row]) -> Vec<Changed> {
    partners(before, after)
        .into_iter()
        .zip(after)
        .enumerate()
        .filter_map(|(row, (old, new))| {
            let old = old.filter(|old| old.amount != new.amount)?;
            Some(Changed {
                row,
                before: old.amount.clone(),
                after: new.amount.clone(),
            })
        })
        .collect()
}

/// Whether every row that did not change from the version before also equals the
/// row of the file, so that "every other number still matches" is true.
pub fn others_match(file: &[Row], after: &[Row], changes: &[Changed]) -> bool {
    file.len() == after.len()
        && partners(file, after)
            .into_iter()
            .zip(after)
            .enumerate()
            .all(|(row, (old, new))| {
                changes.iter().any(|change| change.row == row)
                    || old.is_some_and(|old| old.amount == new.amount)
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(rows: &[(&str, &str)]) -> Vec<Row> {
        rows.iter()
            .map(|(name, amount)| Row {
                name: (*name).into(),
                amount: (*amount).into(),
            })
            .collect()
    }

    #[test]
    fn changes_pair_rows_with_the_same_name() {
        let file = rows(&[("tea", "Rp1"), ("cake", "Rp2"), ("tea", "Rp3")]);
        let same_places = rows(&[("tea", "Rp1"), ("cake", "Rp5"), ("tea", "Rp4")]);
        let moved = rows(&[
            ("cake", "Rp2"),
            ("tea", "Rp1"),
            ("tea", "Rp9"),
            ("new", "Rp7"),
        ]);
        let found = |after: &[Row]| {
            changes(&file, after)
                .into_iter()
                .map(|c| (c.row, c.before, c.after))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            found(&same_places),
            [
                (1, "Rp2".into(), "Rp5".into()),
                (2, "Rp3".into(), "Rp4".into())
            ]
        );
        // The third row is at its own position. The second is the first "tea".
        assert_eq!(found(&moved), [(2, "Rp3".into(), "Rp9".into())]);
        assert!(others_match(
            &file,
            &same_places,
            &changes(&file, &same_places)
        ));
        assert!(!others_match(&file, &same_places, &[]));
        assert!(!others_match(&file, &moved, &changes(&file, &moved)));
    }
}
