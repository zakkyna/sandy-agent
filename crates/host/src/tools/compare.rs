//! The tool `compare_files`: two files of the job line by line, over the text
//! that `read_file` gives. The loop asks the same of a file made from another.
use super::{Job, read, spec};
use sandy_core::agent::{Outcome, ToolSpec};
use sandy_core::policy::gate::Kind;
use sandy_core::ports::Cancellation;
use sandy_core::protocol_chat::{Changed, ChangedLine};
use serde_json::json;
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

pub(crate) const NAME: &str = "compare_files";
/// The most lines of one file, and the most lines by which two may differ. They
/// bound the time and the memory of a comparison.
const MOST_LINES: usize = 50_000;
const MOST_APART: usize = 2_000;
/// The most lines of each side that are listed, and the most characters of one.
const LISTED: usize = 100;
const SHOWN: usize = 300;
/// The characters shown before the first one in which two long lines differ.
const LEAD: usize = 60;

/// One place where two files differ: the lines of the first that are gone and
/// the lines of the second that stand there. One of them may be empty.
pub(crate) struct Block {
    pub gone: Range<usize>,
    pub new: Range<usize>,
}

/// Where `new` differs from `old`, by the fewest lines taken out and put in.
/// None when they are too long or too different.
pub(crate) fn blocks(old: &[String], new: &[String]) -> Option<Vec<Block>> {
    if old.len().max(new.len()) > MOST_LINES {
        return None;
    }
    let mut ids = HashMap::new();
    let mut known = |lines| -> Vec<usize> {
        let lines: &[String] = lines;
        lines
            .iter()
            .map(|line| {
                let next = ids.len();
                *ids.entry(line.clone()).or_insert(next)
            })
            .collect()
    };
    let (a, b) = (known(old), known(new));
    let (gone, added) = marks(&a, &b)?;
    let mut blocks = Vec::new();
    let (mut x, mut y) = (0, 0);
    while x < a.len() || y < b.len() {
        let (from_x, from_y) = (x, y);
        while x < a.len() && gone[x] {
            x += 1;
        }
        while y < b.len() && added[y] {
            y += 1;
        }
        if (x, y) == (from_x, from_y) {
            // A line that both have.
            x += 1;
            y += 1;
        } else {
            blocks.push(Block {
                gone: from_x..x,
                new: from_y..y,
            });
        }
    }
    Some(joined(blocks, &a, &b))
}

/// A block that only takes lines out, or only puts lines in, can stand anywhere
/// along equal neighbouring lines. When one can be moved until it meets a block
/// of the other sort, the two are one change at one place.
fn joined(blocks: Vec<Block>, a: &[usize], b: &[usize]) -> Vec<Block> {
    let mut joined: Vec<Block> = Vec::new();
    for next in blocks {
        let one = joined.last().and_then(|last| {
            // The lines both have between the two blocks.
            let run = next.gone.start - last.gone.end;
            let down = |lines: &[usize], block: &Range<usize>| {
                (0..run).all(|at| lines[block.start + at] == lines[block.end + at])
            };
            let up = |lines: &[usize], block: &Range<usize>| {
                (1..=run).all(|at| lines[block.start - at] == lines[block.end - at])
            };
            if last.new.is_empty() && next.gone.is_empty() {
                if down(a, &last.gone) {
                    Some(Block {
                        gone: next.gone.start - last.gone.len()..next.gone.start,
                        new: next.new.clone(),
                    })
                } else {
                    up(b, &next.new).then(|| Block {
                        gone: last.gone.clone(),
                        new: last.new.start..last.new.start + next.new.len(),
                    })
                }
            } else if last.gone.is_empty() && next.new.is_empty() {
                if down(b, &last.new) {
                    Some(Block {
                        gone: next.gone.clone(),
                        new: next.new.start - last.new.len()..next.new.start,
                    })
                } else {
                    up(a, &next.gone).then(|| Block {
                        gone: last.gone.start..last.gone.start + next.gone.len(),
                        new: last.new.clone(),
                    })
                }
            } else {
                None
            }
        });
        match one {
            Some(one) => {
                joined.pop();
                joined.push(one);
            }
            None => joined.push(next),
        }
    }
    joined
}

/// One place where lines of the first file are not in the second, or the other
/// way round, or both.
pub(crate) struct Place {
    pub gone: Vec<usize>,
    pub new: Vec<usize>,
}

/// What a person would call different between two files.
pub(crate) struct Difference {
    pub places: Vec<Place>,
    /// Some lines that the two do not have at the same place are in both all the
    /// same: they stand elsewhere, or only break at other points.
    pub elsewhere: bool,
}

/// Where the two differ, without what is only somewhere else: a line that is in
/// both files is neither gone nor new, however far it moved. `wrapped` is for
/// pages, whose lines end wherever the letters reach the edge: there a place
/// with the same words on both sides is no difference. None when the two are too
/// long or too different to compare.
pub(crate) fn difference(old: &[String], new: &[String], wrapped: bool) -> Option<Difference> {
    let mut places: Vec<Place> = blocks(old, new)?
        .into_iter()
        .map(|block| Place {
            gone: block.gone.collect(),
            new: block.new.collect(),
        })
        .collect();
    let lines =
        |places: &[Place]| -> usize { places.iter().map(|p| p.gone.len() + p.new.len()).sum() };
    let differing = lines(&places);
    if wrapped {
        places.retain(|place| {
            let words = |lines: &[String], places: &[usize]| {
                let words = places.iter().flat_map(|&at| lines[at].split_whitespace());
                words.map(String::from).collect::<Vec<_>>()
            };
            words(old, &place.gone) != words(new, &place.new)
        });
    }
    // Every line that is only somewhere else, one for one.
    let mut left: HashMap<&str, usize> = HashMap::new();
    for &at in places.iter().flat_map(|place| &place.gone) {
        *left.entry(&old[at]).or_default() += 1;
    }
    let mut moved: HashMap<&str, usize> = HashMap::new();
    for place in &mut places {
        place.new.retain(|&at| {
            let found = left.get_mut(new[at].as_str()).filter(|many| **many > 0);
            let stays = found.is_none();
            if let Some(many) = found {
                *many -= 1;
                *moved.entry(&new[at]).or_default() += 1;
            }
            stays
        });
    }
    for place in &mut places {
        place.gone.retain(|&at| {
            let found = moved.get_mut(old[at].as_str()).filter(|many| **many > 0);
            let stays = found.is_none();
            if let Some(many) = found {
                *many -= 1;
            }
            stays
        });
    }
    places.retain(|place| !place.gone.is_empty() || !place.new.is_empty());
    let elsewhere = lines(&places) < differing;
    Some(Difference { places, elsewhere })
}

/// Whether the lines of this file end where its letters reach the edge of a
/// page, not where a line of it ends.
pub(crate) fn wrapped(file: &str) -> bool {
    Path::new(file)
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("pdf"))
}

/// Which lines of `a` are not in `b` and which of `b` are not in `a`, after
/// Myers: "An O(ND) difference algorithm and its variations", 1986.
fn marks(a: &[usize], b: &[usize]) -> Option<(Vec<bool>, Vec<bool>)> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let most = (n + m).min(MOST_APART as isize);
    // The furthest line of `a` reached on each diagonal x - y.
    let mut reach = vec![0isize; 2 * most as usize + 3];
    let at = |diagonal: isize| (diagonal + most + 1) as usize;
    // `reach` as it was after each number of differences.
    let mut trace: Vec<Vec<isize>> = Vec::new();
    for d in 0..=most {
        for k in (-d..=d).step_by(2) {
            let down = k == -d || (k != d && reach[at(k - 1)] < reach[at(k + 1)]);
            let mut x = if down {
                reach[at(k + 1)]
            } else {
                reach[at(k - 1)] + 1
            };
            while x < n && x - k < m && a[x as usize] == b[(x - k) as usize] {
                x += 1;
            }
            reach[at(k)] = x;
            if x >= n && x - k >= m {
                return Some(back(&trace, n, m));
            }
        }
        trace.push(reach[at(-d)..=at(d)].to_vec());
    }
    None
}

/// The way back from the ends of both, one difference at a time.
fn back(trace: &[Vec<isize>], n: isize, m: isize) -> (Vec<bool>, Vec<bool>) {
    let (mut gone, mut added) = (vec![false; n as usize], vec![false; m as usize]);
    let (mut x, mut y) = (n, m);
    for d in (1..=trace.len() as isize).rev() {
        let before = &trace[d as usize - 1];
        let reached = |k: isize| before[(k + d - 1) as usize];
        let k = x - y;
        let down = k == -d || (k != d && reached(k - 1) < reached(k + 1));
        let from = if down { k + 1 } else { k - 1 };
        x = reached(from);
        y = x - from;
        if down {
            added[y as usize] = true;
        } else {
            gone[x as usize] = true;
        }
    }
    (gone, added)
}

/// A line from its character `from` on, at most `SHOWN` long, with "…" wherever
/// something is left out.
fn short(line: &str, from: usize) -> String {
    let mut shown = String::new();
    let mut room = SHOWN;
    if from > 0 {
        shown.push('…');
        room -= 1;
    }
    let mut rest = line.chars().skip(from);
    if rest.clone().count() > room {
        shown.extend(rest.by_ref().take(room - 1));
        shown.push('…');
    } else {
        shown.extend(rest);
    }
    shown
}

/// The line before and the line now of one entry, as they are listed. Two long
/// ones both begin shortly before the first character in which they differ, so
/// that the difference is seen.
fn cut(before: Option<&str>, after: Option<&str>) -> (Option<String>, Option<String>) {
    let from = match (before, after) {
        (Some(a), Some(b)) => {
            let longest = a.chars().count().max(b.chars().count());
            let same = a.chars().zip(b.chars()).take_while(|(a, b)| a == b);
            match longest.checked_sub(SHOWN) {
                Some(over @ 1..) => same.count().saturating_sub(LEAD).min(over + 1),
                _ => 0,
            }
        }
        _ => 0,
    };
    let short = |line| short(line, from);
    (before.map(short), after.map(short))
}

/// The entries of one place: the first line gone stands for the first new one,
/// and so on.
fn entries<'a>(
    place: &'a Place,
    old: &'a [String],
    new: &'a [String],
) -> impl Iterator<Item = (Option<String>, Option<String>)> + 'a {
    (0..place.gone.len().max(place.new.len())).map(move |at| {
        let before = place.gone.get(at).map(|&line| old[line].as_str());
        let after = place.new.get(at).map(|&line| new[line].as_str());
        cut(before, after)
    })
}

/// What the card of a file says changed against the file `against`, which the
/// person `given` or Sandy made before. None when nothing differs.
pub(crate) fn card(
    against: String,
    given: bool,
    old: &[String],
    new: &[String],
    places: &[Place],
) -> Option<Changed> {
    let mut card = Changed {
        against,
        given,
        changed: 0,
        added: 0,
        gone: 0,
        lines: Vec::new(),
    };
    for place in places {
        let both = place.gone.len().min(place.new.len());
        card.changed += both as u32;
        card.gone += (place.gone.len() - both) as u32;
        card.added += (place.new.len() - both) as u32;
        let room = LISTED - card.lines.len();
        card.lines.extend(
            entries(place, old, new)
                .take(room)
                .map(|(before, after)| ChangedLine { before, after }),
        );
    }
    (!places.is_empty()).then_some(card)
}

/// What a comparison comes to, in words for the brain.
pub(crate) fn said(old: &[String], new: &[String], found: Option<&Difference>) -> String {
    let Some(Difference { places, elsewhere }) = found else {
        return "These two files are too long or too different to compare line by line. Read them instead.".into();
    };
    if places.is_empty() {
        return if *elsewhere {
            "Every line is in both files. Only their order or the places where they break differ."
                .into()
        } else {
            "Every line is the same.".into()
        };
    }
    let entries: Vec<_> = places.iter().flat_map(|p| entries(p, old, new)).collect();
    let mut text = String::new();
    let mut list = |title: &str, lines: &mut dyn Iterator<Item = &String>| {
        let mut left = 0;
        for (number, line) in lines.enumerate() {
            if number == 0 {
                text.push_str(title);
            }
            if number < LISTED {
                text.push_str(line);
                text.push('\n');
            } else {
                left += 1;
            }
        }
        if left > 0 {
            text.push_str(&format!("and {left} more\n"));
        }
    };
    list(
        "Lines of the original that are no longer there:\n",
        &mut entries.iter().filter_map(|(before, _)| before.as_ref()),
    );
    list(
        "Lines that are new:\n",
        &mut entries.iter().filter_map(|(_, after)| after.as_ref()),
    );
    text.push_str(if *elsewhere {
        "All other lines are in both files, some in another place or broken at another point."
    } else {
        "All other lines are the same."
    });
    text
}

pub(super) fn compare_files(
    job: &Job,
    original: &str,
    new: &str,
    stop: &dyn Cancellation,
) -> Result<Outcome, String> {
    let lines = |path: &str| {
        read::lines(&job.file(path)?, stop).ok_or_else(|| {
            format!("{path} cannot be compared line by line: it is a picture, holds no text or could not be read whole.")
        })
    };
    let pages = wrapped(original) || wrapped(new);
    let (old, new) = (lines(original)?, lines(new)?);
    let found = difference(&old, &new, pages);
    Ok(Outcome::Done {
        text: said(&old, &new, found.as_ref()),
        pictures: Vec::new(),
        made: Vec::new(),
        unread: Vec::new(),
    })
}

pub(super) fn tool() -> ToolSpec {
    spec(
        NAME,
        Kind::Read,
        "Compare two files of the job line by line, such as two contracts, or an original and your changed copy: which lines are gone and which are new. A row of a table is a line.",
        json!({"original": {"type": "string"}, "new": {"type": "string"}}),
        &["original", "new"],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Use: lines are moved, repeated and changed in a list. What is named as
    // gone and as new has to lead from one file to the other.
    #[test]
    fn the_lines_named_lead_from_one_file_to_the_other() {
        let lines = |mut seed: u64| -> Vec<String> {
            (0..seed % 40)
                .map(|_| {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005) + 1;
                    format!("row {}", (seed >> 40) % 5)
                })
                .collect()
        };
        for seed in 1..2_000 {
            let (old, new) = (lines(seed), lines(seed * 31 + 7));
            let found = blocks(&old, &new).unwrap();
            let mut made = old.clone();
            for block in found.iter().rev() {
                made.splice(block.gone.clone(), new[block.new.clone()].iter().cloned());
            }
            assert_eq!(made, new, "{seed}");
            // And no more lines than have to be: as many stay as the longest
            // run of common lines.
            let mut common = vec![vec![0; new.len() + 1]; old.len() + 1];
            for x in (0..old.len()).rev() {
                for y in (0..new.len()).rev() {
                    common[x][y] = if old[x] == new[y] {
                        common[x + 1][y + 1] + 1
                    } else {
                        common[x + 1][y].max(common[x][y + 1])
                    };
                }
            }
            let gone: usize = found.iter().map(|block| block.gone.len()).sum();
            assert_eq!(old.len() - gone, common[0][0], "{seed}");
        }
    }
}
