//! The tool `compare_files`: two files of the job line by line, over the text
//! that `read_file` gives. The loop asks the same of a file made from another.
use super::{Job, read, spec};
use sandy_core::agent::{Outcome, ToolSpec};
use sandy_core::policy::gate::Kind;
use sandy_core::ports::Cancellation;
use sandy_core::protocol_chat::{Changed, ChangedLine};
use serde_json::json;
use std::cmp::Reverse;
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

/// Lines of the first file that are not in the second, or the other way round,
/// or both, at one place.
struct Place {
    gone: Vec<usize>,
    new: Vec<usize>,
}

/// What a person would call different between two files.
pub(crate) struct Difference {
    /// One line that differs: as it was and as it is, by its number in each
    /// file. Both for a changed line, one of the two for a line gone or new.
    pub lines: Vec<(Option<usize>, Option<usize>)>,
    /// Some lines that the two do not have at the same place are in both all the
    /// same: they stand elsewhere, or only break at other points.
    pub elsewhere: bool,
}

/// Where the second of the files named `names` differs from the first, without
/// what is only somewhere else: a line that is in both files is neither gone nor
/// new, however far it moved. None when the two are too long or too different to
/// compare.
pub(crate) fn difference(old: &[String], new: &[String], names: [&str; 2]) -> Option<Difference> {
    let pages = names.iter().any(|name| wrapped(name));
    let mut places = Vec::new();
    let mut differing = 0;
    for block in blocks(old, new)? {
        differing += block.gone.len() + block.new.len();
        if pages {
            by_words(block, old, new, &mut places);
        } else {
            places.push(Place {
                gone: block.gone.collect(),
                new: block.new.collect(),
            });
        }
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
    let listed: usize = places.iter().map(|p| p.gone.len() + p.new.len()).sum();
    let mut lines = Vec::new();
    for Place { gone, new } in &places {
        // On a page, two lines may have become one: that one then stands for
        // both, so that neither is said to be gone.
        let last = |side: &[usize]| side.last().copied().filter(|_| pages);
        lines.extend((0..gone.len().max(new.len())).map(|at| {
            (
                gone.get(at).copied().or_else(|| last(gone)),
                new.get(at).copied().or_else(|| last(new)),
            )
        }));
    }
    let table = names.iter().any(|name| ends(name, &["csv", "tsv", "xlsx"]));
    changed_and_moved(&mut lines, old, new, table);
    Some(Difference {
        lines,
        elsewhere: listed < differing,
    })
}

/// The words of these lines in order, each with the number of its line.
fn words(lines: &[String], at: Range<usize>) -> (Vec<String>, Vec<usize>) {
    at.flat_map(|at| {
        lines[at]
            .split_whitespace()
            .map(move |word| (word.into(), at))
    })
    .unzip()
}

/// The lines of one side of a block on a page that differ: those of which
/// nothing is left in their place, and those that only changed. `out` marks the
/// words that the other side does not have, `replaced` those that have others in
/// their place.
fn lost_and_changed(at: &[usize], out: &[bool], replaced: &[bool]) -> (Vec<usize>, Vec<usize>) {
    let (mut lost, mut changed) = (Vec::new(), Vec::new());
    let mut from = 0;
    for line in at.chunk_by(|a, b| a == b) {
        let words = from..from + line.len();
        from = words.end;
        let gone = out[words.clone()].iter().filter(|out| **out).count();
        if gone == 0 {
            continue;
        }
        // Most of it, as a word here and there is also in the next line.
        if 2 * gone > line.len() && !replaced[words].contains(&true) {
            lost.push(line[0]);
        } else {
            changed.push(line[0]);
        }
    }
    (lost, changed)
}

/// A page breaks its lines wherever the letters reach the edge, so there the
/// words of a block are compared: a line differs only when it holds a word that
/// does.
fn by_words(block: Block, old: &[String], new: &[String], places: &mut Vec<Place>) {
    let (a, a_at) = words(old, block.gone.clone());
    let (b, b_at) = words(new, block.new.clone());
    let Some(found) = blocks(&a, &b) else {
        places.push(Place {
            gone: block.gone.collect(),
            new: block.new.collect(),
        });
        return;
    };
    let (mut a_out, mut a_replaced) = (vec![false; a.len()], vec![false; a.len()]);
    let (mut b_out, mut b_replaced) = (vec![false; b.len()], vec![false; b.len()]);
    for word in found {
        let both = !word.gone.is_empty() && !word.new.is_empty();
        a_out[word.gone.clone()].fill(true);
        a_replaced[word.gone].fill(both);
        b_out[word.new.clone()].fill(true);
        b_replaced[word.new].fill(both);
    }
    let (lost, mut before) = lost_and_changed(&a_at, &a_out, &a_replaced);
    let (added, mut after) = lost_and_changed(&b_at, &b_out, &b_replaced);
    // Words were only taken out of a line, or only put into one: it is shown
    // with the line that holds the rest of it.
    let kept = || {
        let a = (0..a.len()).filter(|&at| !a_out[at]);
        let b = (0..b.len()).filter(|&at| !b_out[at]);
        a.zip(b).map(|(a, b)| (a_at[a], b_at[b]))
    };
    if after.is_empty() {
        after = kept()
            .filter(|k| before.contains(&k.0))
            .map(|k| k.1)
            .collect();
        after.dedup();
    } else if before.is_empty() {
        before = kept()
            .filter(|k| after.contains(&k.1))
            .map(|k| k.0)
            .collect();
        before.dedup();
    }
    places.push(Place {
        gone: lost,
        new: Vec::new(),
    });
    places.push(Place {
        gone: before,
        new: after,
    });
    places.push(Place {
        gone: Vec::new(),
        new: added,
    });
}

/// What a line holds: the cells of a row, the words of a text. The first one,
/// and all of them in order of the alphabet.
fn parts(line: &str, table: bool) -> (&str, Vec<&str>) {
    let mut parts: Vec<&str> = if table {
        let between: &[char] = if line.contains('\t') {
            &['\t']
        } else {
            &[',', ';']
        };
        line.split(between)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect()
    } else {
        line.split_whitespace().collect()
    };
    let first = parts.first().copied().unwrap_or_default();
    parts.sort_unstable();
    (first, parts)
}

/// A line that was changed and moved because of it, as when a list is sorted by
/// the price that was raised, is one changed line: a line gone and a new one
/// that hold mostly the same are put together, the closest first. Half is
/// enough for two rows that begin with the same cell, their name. Only lines
/// that differ come here, at most `MOST_APART` of them, which bounds the time.
fn changed_and_moved(
    lines: &mut Vec<(Option<usize>, Option<usize>)>,
    old: &[String],
    new: &[String],
    table: bool,
) {
    let added: Vec<_> = (0..lines.len())
        .filter(|&at| lines[at].0.is_none())
        .filter_map(|at| Some((at, parts(&new[lines[at].1?], table))))
        .collect();
    let mut close = Vec::new();
    for (gone, &pair) in lines.iter().enumerate() {
        let (Some(line), None) = pair else {
            continue;
        };
        let (first, held) = parts(&old[line], table);
        for (at, (other, there)) in &added {
            let (mut x, mut y, mut same) = (0, 0, 0);
            while x < held.len() && y < there.len() {
                let order = held[x].cmp(there[y]);
                same += usize::from(order.is_eq());
                x += usize::from(order.is_le());
                y += usize::from(order.is_ge());
            }
            let most = held.len().max(there.len());
            if 2 * same > most || table && 2 * same == most && first == *other {
                close.push((same * 1_000 / most, gone, *at));
            }
        }
    }
    close.sort_by_key(|&(share, gone, at)| (Reverse(share), gone, at));
    let mut used = vec![false; lines.len()];
    for (_, gone, at) in close {
        if lines[gone].1.is_none() && !used[at] {
            lines[gone].1 = lines[at].1;
            used[at] = true;
        }
    }
    let mut used = used.into_iter();
    lines.retain(|_| used.next() != Some(true));
}

/// Whether the name of a file ends in one of these.
fn ends(file: &str, endings: &[&str]) -> bool {
    Path::new(file)
        .extension()
        .is_some_and(|end| endings.iter().any(|one| end.eq_ignore_ascii_case(one)))
}

/// Whether the lines of this file end where its letters reach the edge of a
/// page, not where a line of it ends.
pub(crate) fn wrapped(file: &str) -> bool {
    ends(file, &["pdf"])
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

/// A line that differs, as it is listed: before and now.
fn entry(
    &(before, after): &(Option<usize>, Option<usize>),
    old: &[String],
    new: &[String],
) -> (Option<String>, Option<String>) {
    cut(
        before.map(|line| old[line].as_str()),
        after.map(|line| new[line].as_str()),
    )
}

/// What the card of a file says changed against the file `against`, which the
/// person `given` or Sandy made before. None when nothing differs.
pub(crate) fn card(
    against: String,
    given: bool,
    old: &[String],
    new: &[String],
    lines: &[(Option<usize>, Option<usize>)],
) -> Option<Changed> {
    let count = |before, after| {
        let is = |line: &&(Option<usize>, Option<usize>)| {
            (line.0.is_some(), line.1.is_some()) == (before, after)
        };
        lines.iter().filter(is).count() as u32
    };
    (!lines.is_empty()).then(|| Changed {
        against,
        given,
        changed: count(true, true),
        added: count(false, true),
        gone: count(true, false),
        lines: lines
            .iter()
            .take(LISTED)
            .map(|line| {
                let (before, after) = entry(line, old, new);
                ChangedLine { before, after }
            })
            .collect(),
    })
}

/// What a comparison comes to, in words for the brain.
pub(crate) fn said(old: &[String], new: &[String], found: Option<&Difference>) -> String {
    let Some(Difference { lines, elsewhere }) = found else {
        return "These two files are too long or too different to compare line by line. Read them instead.".into();
    };
    if lines.is_empty() {
        return if *elsewhere {
            "Every line is in both files. Only their order or the places where they break differ."
                .into()
        } else {
            "Every line is the same.".into()
        };
    }
    let mut entries: Vec<_> = lines.iter().map(|line| entry(line, old, new)).collect();
    // A line of a page that stands for two is named once.
    for at in (1..lines.len()).rev() {
        if lines[at].0 == lines[at - 1].0 {
            entries[at].0 = None;
        }
        if lines[at].1 == lines[at - 1].1 {
            entries[at].1 = None;
        }
    }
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
    let names = [original, new];
    let (old, new) = (lines(original)?, lines(new)?);
    let found = difference(&old, &new, names);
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
