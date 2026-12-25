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

pub(crate) const NAME: &str = "compare_files";
/// The most lines of one file, and the most lines by which two may differ. They
/// bound the time and the memory of a comparison.
const MOST_LINES: usize = 50_000;
const MOST_APART: usize = 2_000;
/// The most lines of each side that are listed, and the most characters of one.
const LISTED: usize = 100;
const SHOWN: usize = 300;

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
    Some(blocks)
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

/// A line as it is listed.
fn short(line: &str) -> String {
    line.chars().take(SHOWN).collect()
}

/// What the card of a file says changed against the file `against`, from where
/// the two differ. None when they do not.
pub(crate) fn card(
    against: String,
    old: &[String],
    new: &[String],
    blocks: &[Block],
) -> Option<Changed> {
    let mut card = Changed {
        against,
        changed: 0,
        added: 0,
        gone: 0,
        lines: Vec::new(),
    };
    for block in blocks {
        // The first line gone stands for the first new one, and so on.
        let (gone, came) = (&old[block.gone.clone()], &new[block.new.clone()]);
        let both = gone.len().min(came.len());
        card.changed += both as u32;
        card.gone += (gone.len() - both) as u32;
        card.added += (came.len() - both) as u32;
        for at in 0..gone.len().max(came.len()) {
            if card.lines.len() == LISTED {
                break;
            }
            card.lines.push(ChangedLine {
                before: gone.get(at).map(|line| short(line)),
                after: came.get(at).map(|line| short(line)),
            });
        }
    }
    (!blocks.is_empty()).then_some(card)
}

/// What a comparison comes to, in words for the brain.
pub(crate) fn said(old: &[String], new: &[String], blocks: Option<&[Block]>) -> String {
    let Some(blocks) = blocks else {
        return "These two files are too long or too different to compare line by line. Read them instead.".into();
    };
    if blocks.is_empty() {
        return "Every line is the same.".into();
    }
    let mut text = String::new();
    let mut list = |title: &str, lines: &[String], places: &mut dyn Iterator<Item = usize>| {
        let mut left = 0;
        for (number, at) in places.enumerate() {
            if number == 0 {
                text.push_str(title);
            }
            if number < LISTED {
                text.push_str(&short(&lines[at]));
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
        old,
        &mut blocks.iter().flat_map(|block| block.gone.clone()),
    );
    list(
        "Lines that are new:\n",
        new,
        &mut blocks.iter().flat_map(|block| block.new.clone()),
    );
    text.push_str("All other lines are the same.");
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
    let (old, new) = (lines(original)?, lines(new)?);
    let found = blocks(&old, &new);
    Ok(Outcome::Done {
        text: said(&old, &new, found.as_deref()),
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
