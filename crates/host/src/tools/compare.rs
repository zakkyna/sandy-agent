//! The tool `compare_files`: two files of the job line by line, over the text
//! that `read_file` gives. The loop asks the same of a file made from another.
//!
//! A line that is in both files, one for one, is the same line wherever it
//! stands. What is left over is put together by what it holds, the closest
//! first. What finds no partner is gone or new.
use super::{Job, read, spec};
use sandy_core::agent::{Outcome, ToolSpec};
use sandy_core::policy::gate::Kind;
use sandy_core::ports::Cancellation;
use sandy_core::protocol_chat::{Changed, ChangedLine};
use serde_json::json;
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

pub(crate) const NAME: &str = "compare_files";
/// The most lines of one file, and the most looks from a line of one file at a
/// line of the other. They bound the time and the memory of a comparison.
const MOST_LINES: usize = 50_000;
const MOST_LOOKS: usize = 5_000_000;
/// What at most so many of the lines left over hold is looked up first: a cell, a
/// word or two words side by side. It leads to the right line, and nearly every
/// line has one.
const FEW: usize = 50;
/// The most lines of each side that are listed, and the most characters of one.
const LISTED: usize = 100;
const SHOWN: usize = 300;
/// The characters shown before the first one in which two long lines differ.
const LEAD: usize = 60;

/// What a person would call different between two files.
pub(crate) struct Difference {
    /// One line that differs: as it was and as it is, by its number in each
    /// file. Both for a changed line, one of the two for a line gone or new.
    pub lines: Vec<(Option<usize>, Option<usize>)>,
    /// The other lines do not stand in the same order.
    pub elsewhere: bool,
}

/// One line of a file as it is compared.
struct Line {
    /// Its number in the file.
    at: usize,
    /// The cells of a row, or the whole line as one cell.
    cells: Vec<String>,
}

/// The cells of a row. A cell that begins with a quotation mark goes on to the
/// next single one; two in a row stand for one. Any other is part of the cell.
fn cells(line: &str, between: char) -> Vec<String> {
    let mut cells = vec![String::new()];
    let mut quoted = false;
    let mut rest = line.chars().peekable();
    while let Some(c) = rest.next() {
        let cell = cells.last_mut().expect("one is there");
        match c {
            '"' if quoted && rest.next_if_eq(&'"').is_some() => cell.push('"'),
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => quoted = true,
            c if c == between && !quoted => cells.push(String::new()),
            c => cell.push(c),
        }
    }
    for cell in &mut cells {
        *cell = cell.trim().to_string();
    }
    while cells.len() > 1 && cells.last().is_some_and(String::is_empty) {
        cells.pop();
    }
    cells
}

/// The lines of a file. An empty one stands where a sheet or a slide begins and
/// is no line of the person.
fn rows(name: &str, lines: &[String]) -> Vec<Line> {
    let holding = |between: &char| lines.iter().filter(|line| line.contains(*between)).count();
    let listed = ends(name, &["csv", "tsv"])
        .then(|| [',', ';', '\t'].into_iter().max_by_key(holding))
        .flatten();
    let row = |(at, line): (usize, &String)| Line {
        at,
        cells: match listed {
            Some(between) => cells(line, between),
            None => line
                .split('\t')
                .map(|cell| cell.trim().to_string())
                .collect(),
        },
    };
    let lines = lines.iter().enumerate();
    lines
        .filter(|(_, line)| !line.is_empty())
        .map(row)
        .collect()
}

/// Where `new` differs from `old`. None when that cannot be said truly: one is
/// too long, too much is alike, or more lines found no partner than did.
pub(crate) fn difference(
    old: &[String],
    new: &[String],
    names: [&str; 2],
    stop: &dyn Cancellation,
) -> Option<Difference> {
    if old.len().max(new.len()) > MOST_LINES {
        return None;
    }
    let (a, b) = (rows(names[0], old), rows(names[1], new));
    let (mut gone, mut added, elsewhere) = left_over(&a, &b);
    let pairs = partners(&a, &b, &mut gone, &mut added, stop)?;
    if gone.len().min(added.len()) > a.len() - gone.len() {
        return None;
    }
    let mut lines: Vec<_> = pairs
        .iter()
        .map(|&(x, y)| (Some(a[x].at), Some(b[y].at)))
        .collect();
    lines.extend(gone.iter().map(|&x| (Some(a[x].at), None)));
    lines.sort_unstable();
    lines.extend(added.iter().map(|&y| (None, Some(b[y].at))));
    Some(Difference { lines, elsewhere })
}

/// The lines of each file that the other does not have as often, and whether the
/// others stand in another order.
fn left_over(a: &[Line], b: &[Line]) -> (Vec<usize>, Vec<usize>, bool) {
    let mut more: HashMap<&[String], isize> = HashMap::new();
    for line in a {
        *more.entry(&line.cells).or_default() += 1;
    }
    for line in b {
        *more.entry(&line.cells).or_default() -= 1;
    }
    let mut spare = |line: &Line, sign: isize| {
        let more = more.get_mut(&line.cells[..]).expect("counted above");
        let is = *more * sign > 0;
        *more -= if is { sign } else { 0 };
        is
    };
    // Side by side from the start, as long as both are in one order.
    let (mut gone, mut added) = (Vec::new(), Vec::new());
    let (mut x, mut y) = (0, 0);
    while x < a.len() || y < b.len() {
        if x < a.len() && b.get(y).is_some_and(|line| line.cells == a[x].cells) {
            (x, y) = (x + 1, y + 1);
        } else if x < a.len() && spare(&a[x], 1) {
            gone.push(x);
            x += 1;
        } else if y < b.len() && spare(&b[y], -1) {
            added.push(y);
            y += 1;
        } else {
            // Of two equal lines, people take out the second.
            gone.extend((x..a.len()).rev().filter(|&at| spare(&a[at], 1)));
            added.extend((y..b.len()).rev().filter(|&at| spare(&b[at], -1)));
            gone.sort_unstable();
            added.sort_unstable();
            return (gone, added, true);
        }
    }
    (gone, added, false)
}

/// A cell or a word of a line.
struct Part {
    text: String,
    /// The cell it is or stands in.
    cell: usize,
    /// How much it says that a line of the other file which has it is this line.
    says: f64,
    /// How much it tells which of several such lines it is.
    tells: f64,
    /// Amounts change and dates move, names stay.
    number: bool,
    /// Two words side by side, which say something when both lines have them.
    pair: bool,
}

/// A line that found no equal, taken apart. Both in order of the alphabet.
struct Parts {
    cells: Vec<Part>,
    words: Vec<Part>,
}

impl Parts {
    fn texts(&self) -> BTreeSet<&str> {
        let parts = self.cells.iter().chain(&self.words);
        parts.map(|part| &part.text[..]).collect()
    }
}

/// More digits than letters, as in "12.500", "Rp 12.500" and "2026-12-24".
fn number(text: &str) -> bool {
    let many = |is: fn(char) -> bool| text.chars().filter(|&c| is(c)).count();
    many(char::is_numeric) > many(char::is_alphabetic)
}

/// The words of a line as they are looked up, each with its cell, and then every
/// two that stand side by side: "Article 5" is a name, "5" alone is a number.
fn small_words(line: &Line) -> Vec<(usize, String)> {
    let cells = line.cells.iter().enumerate();
    let words = cells.flat_map(|(at, cell)| cell.split_whitespace().map(move |word| (at, word)));
    let mut words: Vec<_> = words.map(|(at, word)| (at, word.to_lowercase())).collect();
    let pair = |two: &[(usize, String)]| (two[0].0, format!("{} {}", two[0].1, two[1].1));
    let pairs: Vec<_> = words.windows(2).map(pair).collect();
    words.extend(pairs);
    words
}

/// The cells of a line in the same way. The same number in another column is
/// another number.
fn small_cells(line: &Line) -> Vec<(usize, String)> {
    let filled = line
        .cells
        .iter()
        .enumerate()
        .filter(|(_, cell)| !cell.is_empty());
    let small = |(at, cell): (usize, &String)| match number(cell) {
        true => (at, format!("{at}\t{cell}")),
        false => (at, cell.to_lowercase()),
    };
    filled.map(small).collect()
}

/// How much the cells and words of two files say about which line this is: the
/// less, the more lines hold one, and the less, the fewer different ones its
/// column holds. Names are all different, and of units there are a few.
struct Rarity {
    cells: HashMap<String, usize>,
    words: HashMap<String, usize>,
    columns: Vec<f64>,
    /// How much of what the lines left over held in each column is still there.
    /// Where a person raised every amount, one that is there again is chance.
    kept: Vec<f64>,
    most_lines: usize,
}

/// Whether this column numbers the rows, one up from each to the next.
fn numbered(lines: &[Line], column: usize) -> bool {
    let cells = lines.iter().filter_map(|line| line.cells.get(column));
    let numbers: Vec<u64> = cells.filter_map(|cell| cell.parse().ok()).collect();
    numbers.len() > 2 && numbers.windows(2).all(|two| two[0] + 1 == two[1])
}

impl Rarity {
    fn of(files: [&[Line]; 2], left: [&[usize]; 2]) -> Self {
        // Counted in the file that holds it more often.
        let holders = |parts: fn(&Line) -> Vec<(usize, String)>| {
            let mut most: HashMap<String, usize> = HashMap::new();
            for lines in files {
                let mut many: HashMap<String, usize> = HashMap::new();
                for line in lines {
                    let once: HashSet<String> =
                        parts(line).into_iter().map(|part| part.1).collect();
                    for part in once {
                        *many.entry(part).or_default() += 1;
                    }
                }
                for (part, many) in many {
                    let most = most.entry(part).or_default();
                    *most = many.max(*most);
                }
            }
            most
        };
        let mut columns: Vec<f64> = Vec::new();
        for lines in files {
            let mut held: HashMap<usize, (f64, HashSet<&str>)> = HashMap::new();
            for (at, cell) in lines.iter().flat_map(|line| line.cells.iter().enumerate()) {
                let (many, different) = held.entry(at).or_default();
                *many += f64::from(u8::from(!cell.is_empty()));
                different.extend(Some(&cell[..]).filter(|cell| !cell.is_empty()));
            }
            columns.resize(columns.len().max(held.len()), 0.0);
            for (at, (many, different)) in held {
                columns[at] = columns[at].max(different.len() as f64 / many.max(1.0));
            }
        }
        let mut there: Vec<HashMap<&str, [usize; 2]>> = vec![HashMap::new(); columns.len()];
        for file in 0..2 {
            let lines = left[file].iter().map(|&at| &files[file][at]);
            for (at, cell) in lines.flat_map(|line| line.cells.iter().enumerate()) {
                there[at].entry(cell).or_default()[file] += 1;
            }
        }
        let kept = |(at, cells): (usize, &HashMap<&str, [usize; 2]>)| {
            let both: usize = cells.values().map(|[a, b]| a.min(b)).sum();
            let all: usize = cells.values().map(|[a, b]| a.max(b)).sum();
            // People number a list anew, and then the same number is another row.
            let place = files.iter().all(|lines| numbered(lines, at));
            both as f64 / all as f64 * if place { 0.2 } else { 1.0 }
        };
        Self {
            cells: holders(small_cells),
            words: holders(small_words),
            kept: there.iter().enumerate().map(kept).collect(),
            columns,
            most_lines: files[0].len().max(files[1].len()),
        }
    }

    fn parts(&self, line: &Line) -> Parts {
        let parts = |found: Vec<(usize, String)>, holders: &HashMap<String, usize>, words| {
            let part = |(cell, text): (usize, String)| Part {
                cell,
                says: self.columns[cell] / holders[&text] as f64,
                tells: self.kept[cell]
                    * ((self.most_lines + 1) as f64 / holders[&text] as f64).ln(),
                number: number(&text),
                pair: words && text.contains(' '),
                text,
            };
            let mut parts: Vec<Part> = found.into_iter().map(part).collect();
            // Where there is no name, the first number stands for it.
            if parts.iter().all(|part| part.number)
                && let Some(first) = parts.first_mut()
            {
                first.number = false;
            }
            parts.sort_by(|x, y| x.text.cmp(&y.text));
            parts
        };
        Parts {
            cells: parts(small_cells(line), &self.cells, false),
            words: parts(small_words(line), &self.words, true),
        }
    }
}

/// What both have, one for one, and what only the one and only the other has.
fn shared<'a>(a: Vec<&'a Part>, b: Vec<&'a Part>) -> [Vec<&'a Part>; 3] {
    let [mut both, mut only_a, mut only_b] = [const { Vec::new() }; 3];
    let mut b = b.into_iter().peekable();
    for x in a {
        only_b.extend(std::iter::from_fn(|| b.next_if(|y| y.text < x.text)));
        match b.next_if(|y| y.text == x.text) {
            Some(_) => both.push(x),
            None => only_a.push(x),
        }
    }
    only_b.extend(b);
    [both, only_a, only_b]
}

/// How alike two lines are, or None when nothing says that they are one line.
/// They are when they share a name that no other line has, or when what they
/// share says at least as much as what tells them apart. A number says less than
/// a name when it is the same and hardly anything when it differs, as amounts
/// are what people change. The weights were tried on thousands of made lists.
///
/// Of several such lines the closer one is that whose cells tell more together:
/// three that many rows hold tell more than one that few do.
fn likeness(a: &Parts, b: &Parts) -> Option<(i64, i64)> {
    type Says = fn(&Part) -> f64;
    let sum = |parts: &[&Part], says: Says, number: f64, pair: f64| -> f64 {
        let weigh = |part: &&Part| match part {
            part if part.pair => pair * says(part),
            part if part.number => number * says(part),
            part => says(part),
        };
        parts.iter().map(weigh).sum()
    };
    // What the longer line has besides, such as a new column, counts little.
    let apart = |a: f64, b: f64| a.min(b) + (a - b).abs() / 4.0;
    let rare: Says = |part| part.says;
    let [both, only_a, only_b] = shared(a.cells.iter().collect(), b.cells.iter().collect());
    let tells: f64 = both.iter().map(|part| part.tells).sum();
    let named = |part: &&Part| part.cell == 0 && !part.number && part.says > 0.8;
    let named = both.iter().any(named);
    let mut held = sum(&both, rare, 0.6, 0.5);
    let mut lost = apart(sum(&only_a, rare, 0.0, 0.0), sum(&only_b, rare, 0.0, 0.0));
    // Cells that differ can still share most of their words.
    fn within<'a>(words: &'a [Part], cells: &[&Part]) -> Vec<&'a Part> {
        let names = |word: &&Part| cells.iter().any(|c| c.cell == word.cell && !c.number);
        words.iter().filter(names).collect()
    }
    let [both, only_a, only_b] = shared(within(&a.words, &only_a), within(&b.words, &only_b));
    let words = sum(&both, rare, 0.6, 0.5);
    if words > 0.0 {
        let share = |says: Says| {
            let lost = apart(sum(&only_a, says, 0.2, 0.0), sum(&only_b, says, 0.2, 0.0));
            let same = sum(&both, says, 0.6, 0.5);
            same / (same + lost)
        };
        // Two people with one family name are still two people.
        let share = match a.cells.len().max(b.cells.len()) {
            1 => 0.8 * share(rare),
            _ => 0.8 * share(rare).min(share(|_| 1.0)).min(words),
        };
        held += share * lost;
        lost -= share * lost;
    }
    let alike = held > 0.0 && (named || held + 1e-9 >= lost);
    let whole = |weight: f64| (weight * 1e6) as i64;
    alike.then(|| (whole(tells), whole(held - lost)))
}

/// Puts the lines left over together, the closest first, and takes them out of
/// `gone` and `added`. Where they stand decides only between equals. None when
/// that takes too long.
fn partners(
    a: &[Line],
    b: &[Line],
    gone: &mut Vec<usize>,
    added: &mut Vec<usize>,
    stop: &dyn Cancellation,
) -> Option<Vec<(usize, usize)>> {
    let mut pairs = Vec::new();
    if gone.is_empty() || added.is_empty() {
        return Some(pairs);
    }
    let rarity = Rarity::of([a, b], [gone, added]);
    let parts = |lines: &[Line], left: &[usize]| -> HashMap<usize, Parts> {
        let part = |&at: &usize| (at, rarity.parts(&lines[at]));
        left.iter().map(part).collect()
    };
    let (of_a, of_b) = (parts(a, gone), parts(b, added));
    // How many lines that are in both stand before each.
    let before = |left: &[usize]| -> HashMap<usize, usize> {
        left.iter()
            .enumerate()
            .map(|(many, &at)| (at, at - many))
            .collect()
    };
    let (place_a, place_b) = (before(gone), before(added));
    let mut looks = 0;
    for most in [FEW, usize::MAX] {
        let mut holding: HashMap<&str, Vec<usize>> = HashMap::new();
        for &y in added.iter() {
            for text in of_b[&y].texts() {
                holding.entry(text).or_default().push(y);
            }
        }
        let holders = |x: &usize| {
            let texts = of_a[x].texts().into_iter();
            let lines = texts.filter_map(|text| holding.get(text));
            lines.filter(|lines| lines.len() <= most)
        };
        looks += gone.iter().flat_map(holders).map(Vec::len).sum::<usize>();
        if looks > MOST_LOOKS {
            return None;
        }
        let mut close = Vec::new();
        for (at, &x) in gone.iter().enumerate() {
            // Asking for it costs a look into the storage.
            if at % 100 == 0 && stop.cancelled() {
                return None;
            }
            let found: BTreeSet<usize> = holders(&x).flatten().copied().collect();
            for y in found {
                if let Some(alike) = likeness(&of_a[&x], &of_b[&y]) {
                    close.push((Reverse(alike), place_a[&x].abs_diff(place_b[&y]), x, y));
                }
            }
        }
        close.sort_unstable();
        let (mut from, mut to) = (HashSet::new(), HashSet::new());
        for (_, _, x, y) in close {
            if !from.contains(&x) && !to.contains(&y) {
                from.insert(x);
                to.insert(y);
                pairs.push((x, y));
            }
        }
        gone.retain(|x| !from.contains(x));
        added.retain(|y| !to.contains(y));
    }
    Some(pairs)
}

/// Whether the name of a file ends in one of these.
fn ends(file: &str, endings: &[&str]) -> bool {
    Path::new(file)
        .extension()
        .is_some_and(|end| endings.iter().any(|one| end.eq_ignore_ascii_case(one)))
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
            "Every line is in both files. Only their order differs.".into()
        } else {
            "Every line is the same.".into()
        };
    }
    let entries: Vec<_> = lines.iter().map(|line| entry(line, old, new)).collect();
    let mut text = String::new();
    let mut list = |title: &str, lines: &mut dyn Iterator<Item = &String>| {
        let mut left = 0;
        for (number, line) in lines.enumerate() {
            if number == 0 {
                text.push_str(title);
            }
            if number < LISTED {
                // With a sign, so that no line passes for a word of Sandy.
                text.push_str(&format!("- {line}\n"));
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
        "All other lines are in both files, some in another place."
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
            format!("{path} cannot be compared line by line: it is a PDF, a picture or a drawing, holds no text or could not be read whole. Read both with read_file, or look at them with look=true.")
        })
    };
    let names = [original, new];
    let (old, new) = (lines(original)?, lines(new)?);
    let found = difference(&old, &new, names, stop);
    Ok(Outcome::Done {
        text: said(&old, &new, found.as_ref()),
        pictures: Vec::new(),
        made: Vec::new(),
        unread: Vec::new(),
        web: None,
    })
}

pub(super) fn tool() -> ToolSpec {
    spec(
        NAME,
        Kind::Read,
        "Compare two files of the job line by line, such as two contracts, or an original and your changed copy: which lines are gone and which are new. A row of a table is a line. Not for a PDF, a picture or an SVG drawing.",
        json!({"original": {"type": "string"}, "new": {"type": "string"}}),
        &["original", "new"],
    )
}
