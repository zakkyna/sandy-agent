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
use std::ops::Range;
use std::path::Path;

pub(crate) const NAME: &str = "compare_files";
/// The most lines of one file, and the most looks from a line of one file at a
/// line of the other. They bound the time and the memory of a comparison.
const MOST_LINES: usize = 50_000;
const MOST_LOOKS: usize = 5_000_000;
/// A word or cell that at most so many of the lines left over hold is looked up
/// first: it leads to the right line, and nearly every line has one.
const FEW: usize = 50;
/// The most lines that the sheets of a PDF repeat at the top or at the foot.
const EDGE: usize = 6;
/// The most words before and after a place that are looked at.
const AROUND: usize = 40;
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
    /// The other lines do not stand in the same order, or break at other points.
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

/// The lines of a file. An empty one stands where a sheet, a slide or a page
/// begins and is no line of the person.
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
    let pages = names.iter().any(|name| wrapped(name));
    let (mut a, mut b) = (rows(names[0], old), rows(names[1], new));
    let repeated = pages.then(|| [once(old, &mut a), once(new, &mut b)]);
    let words = if pages {
        Some(same_words(&a, &b)?)
    } else {
        None
    };
    let (mut gone, mut added, elsewhere) = match &words {
        None => left_over(&a, &b),
        Some([old_words, new_words]) => {
            let (gone, added) = (old_words.differ(), new_words.differ());
            let same = |lines: &[Line], left: &[usize]| -> Vec<Vec<String>> {
                let kept = (0..lines.len()).filter(|at| left.binary_search(at).is_err());
                kept.map(|at| lines[at].cells.clone()).collect()
            };
            let elsewhere = same(&a, &gone) != same(&b, &added);
            (gone, added, elsewhere)
        }
    };
    if let Some(repeated) = &repeated {
        // One file may have a sheet more, and with it one more head and foot.
        let again = |line: &String| {
            let (words, _) = numbers(line);
            repeated.iter().any(|once| once.numbered.contains(&words))
                || repeated.iter().any(|once| once.lines.contains(line))
                    && old.contains(line)
                    && new.contains(line)
        };
        gone.retain(|&x| !again(&old[a[x].at]));
        added.retain(|&y| !again(&new[b[y].at]));
    }
    let mut pairs = BTreeSet::new();
    if let Some([old_words, new_words]) = &words {
        // A line that kept most of its words stands where they stand now.
        for &x in &gone {
            pairs.extend(old_words.beside(x, new_words).map(|y| (x, y)));
        }
        for &y in &added {
            pairs.extend(new_words.beside(y, old_words).map(|x| (x, y)));
        }
        let (from, to): (HashSet<_>, HashSet<_>) = pairs.iter().copied().unzip();
        gone.retain(|x| !from.contains(x));
        added.retain(|y| !to.contains(y));
    }
    pairs.extend(partners(&a, &b, &mut gone, &mut added, stop)?);
    if let Some(repeated) = &repeated {
        // The head of a table that changed is one line, on however many sheets.
        let mut seen = HashSet::new();
        pairs.retain(|&(x, y)| {
            let (before, after) = (&old[a[x].at], &new[b[y].at]);
            let head = repeated.iter().any(|once| once.lines.contains(before));
            seen.insert((before, after)) || !head
        });
    }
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

/// A cell or a word of a line, and how much it says about which line this is.
struct Part {
    text: String,
    /// The cell it is or stands in.
    cell: usize,
    says: f64,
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

fn words_of(line: &Line) -> impl Iterator<Item = (usize, &str)> {
    let cells = line.cells.iter().enumerate();
    cells.flat_map(|(at, cell)| cell.split_whitespace().map(move |word| (at, word)))
}

/// The words of a line as they are looked up, each with its cell, and then every
/// two that stand side by side: "Article 5" is a name, "5" alone is a number.
fn small_words(line: &Line) -> Vec<(usize, String)> {
    let small = |(at, word): (usize, &str)| (at, word.to_lowercase());
    let mut words: Vec<_> = words_of(line).map(small).collect();
    let named = words.windows(2).filter(|two| !number(&two[0].1));
    let pairs: Vec<_> = named
        .map(|two| (two[0].0, format!("{} {}", two[0].1, two[1].1)))
        .collect();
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
}

impl Rarity {
    fn of(files: [&[Line]; 2]) -> Self {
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
        Self {
            cells: holders(small_cells),
            words: holders(small_words),
            columns,
        }
    }

    fn parts(&self, line: &Line) -> Parts {
        let parts = |found: Vec<(usize, String)>, holders: &HashMap<String, usize>, words| {
            let part = |(cell, text): (usize, String)| Part {
                cell,
                says: self.columns[cell] / holders[&text] as f64,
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
fn likeness(a: &Parts, b: &Parts) -> Option<i64> {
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
    alike.then_some(((held - lost) * 1e6) as i64)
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
    let rarity = Rarity::of([a, b]);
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

/// The words of one file of pages in the order they are read.
struct Words {
    /// Where the words of each line begin, and where the last line ends.
    start: Vec<usize>,
    /// The line each word stands in.
    line: Vec<usize>,
    /// The word of the other file that is this one.
    to: Vec<Option<usize>>,
}

impl Words {
    fn of(&self, line: usize) -> Range<usize> {
        self.start[line]..self.start[line + 1]
    }

    /// The lines that hold a word the other file does not have in its place.
    fn differ(&self) -> Vec<usize> {
        let differs = |&line: &usize| self.to[self.of(line)].contains(&None);
        (0..self.start.len() - 1).filter(differs).collect()
    }

    /// The line of the other file that holds what became of this one, when most of
    /// its words are still there: of the lines they stand in one that differs
    /// too, and then the one with the most of them.
    fn beside(&self, line: usize, other: &Self) -> Option<usize> {
        let kept: Vec<usize> = self.to[self.of(line)].iter().flatten().copied().collect();
        let mut lines: HashMap<usize, usize> = HashMap::new();
        for &word in &kept {
            *lines.entry(other.line[word]).or_default() += 1;
        }
        let differs = |line: usize| other.to[other.of(line)].contains(&None);
        let most = lines
            .into_iter()
            .max_by_key(|&(at, many)| (differs(at), many, Reverse(at)));
        most.filter(|_| 2 * kept.len() > self.of(line).len())
            .map(|(at, _)| at)
    }
}

/// Puts words of one file on the same words of the other, one for one.
struct Seats<'a> {
    a: Vec<&'a str>,
    b: Vec<&'a str>,
    /// Whether a line begins with this word.
    begins_a: Vec<bool>,
    begins_b: Vec<bool>,
    /// Where each word of `b` stands.
    places: HashMap<&'a str, Vec<usize>>,
    to: Vec<Option<usize>>,
    from: Vec<Option<usize>>,
    looks: usize,
}

impl Seats<'_> {
    fn put(&mut self, x: usize, y: usize) -> bool {
        let free = self
            .a
            .get(x)
            .is_some_and(|word| self.b.get(y) == Some(word))
            && self.to[x].is_none()
            && self.from[y].is_none();
        if free {
            (self.to[x], self.from[y]) = (Some(y), Some(x));
        }
        free
    }

    /// Puts these words where all of them stand together and nothing sits yet. Of
    /// several places it takes the one with the most of the same words around it,
    /// or none when there may be `only` one.
    fn seat(&mut self, run: Range<usize>, only: bool) {
        if self.to[run.clone()].iter().any(Option::is_some) {
            return;
        }
        let places = |at: usize| self.places.get(self.a[at]).map_or(&[][..], |all| all);
        let rare = run.clone().min_by_key(|&at| places(at).len());
        let Some((rare, places)) = rare.map(|at| (at - run.start, places(at))) else {
            return;
        };
        self.looks += places.len();
        let same = |&from: &usize| self.b.get(from..from + run.len()) == Some(&self.a[run.clone()]);
        let starts = places.iter().filter_map(|place| place.checked_sub(rare));
        let mut found: Vec<usize> = starts.filter(same).collect();
        if only && found.len() > 1 {
            return;
        }
        found.retain(|&from| {
            self.from[from..from + run.len()]
                .iter()
                .all(Option::is_none)
        });
        let around = |from: usize| {
            let after = self.a[run.end..].iter().zip(&self.b[from + run.len()..]);
            let before = self.a[..run.start].iter().rev();
            let before = before.zip(self.b[..from].iter().rev());
            after.take(AROUND).take_while(|(a, b)| a == b).count()
                + before.take(AROUND).take_while(|(a, b)| a == b).count()
        };
        let best = found.into_iter().min_by_key(|&from| Reverse(around(from)));
        for (x, y) in run.zip(best.into_iter().flat_map(|from| from..)) {
            self.put(x, y);
        }
    }

    /// Goes on from every word that has its place, as long as the next is the same
    /// in both. Not where both begin a new line: that is another row, or the
    /// first words of it say nothing.
    fn spread(&mut self) {
        for x in 1..self.a.len() {
            if let Some(y) = self.to[x - 1].map(|y| y + 1)
                && !(self.begins_a[x] && self.begins_b.get(y) == Some(&true))
            {
                self.put(x, y);
            }
        }
        for x in (1..self.a.len()).rev() {
            if let Some(y) = self.to[x].filter(|&y| y > 0)
                && !(self.begins_a[x] && self.begins_b[y])
            {
                self.put(x - 1, y - 1);
            }
        }
    }
}

/// A page breaks its lines wherever the letters reach the edge, so there the
/// words are compared: which word of each file is which of the other, wherever
/// they stand. None when that takes too long.
fn same_words(a: &[Line], b: &[Line]) -> Option<[Words; 2]> {
    let lines = |lines: &[Line]| -> (Vec<usize>, Vec<usize>) {
        let mut start = vec![0];
        let mut line = Vec::new();
        for (at, words) in lines.iter().map(words_of).enumerate() {
            line.extend(words.map(|_| at));
            start.push(line.len());
        }
        (start, line)
    };
    let begins = |lines: &[Line]| {
        let words = lines.iter().flat_map(|line| words_of(line).enumerate());
        words.map(|(at, _)| at == 0).collect()
    };
    let mut seats = Seats {
        begins_a: begins(a),
        begins_b: begins(b),
        a: a.iter().flat_map(words_of).map(|word| word.1).collect(),
        b: b.iter().flat_map(words_of).map(|word| word.1).collect(),
        places: HashMap::new(),
        to: Vec::new(),
        from: Vec::new(),
        looks: 0,
    };
    seats.to = vec![None; seats.a.len()];
    seats.from = vec![None; seats.b.len()];
    for (at, word) in seats.b.iter().enumerate() {
        seats.places.entry(word).or_default().push(at);
    }
    let (start, line) = lines(a);
    let mut order: Vec<Range<usize>> = start.windows(2).map(|at| at[0]..at[1]).collect();
    // Whole lines, the longest before those that could be a part of them, and
    // first those that can be in one place only: they show where the others are.
    order.sort_by_key(|run| Reverse(run.len()));
    let (long, single) = order.split_at(order.partition_point(|run| run.len() > 1));
    for only in [true, false] {
        for run in long {
            seats.seat(run.clone(), only);
            if seats.looks > MOST_LOOKS {
                return None;
            }
        }
        seats.spread();
    }
    // Then what stands together of the lines that changed.
    for run in long {
        for from in run.start..run.end.saturating_sub(2) {
            seats.seat(from..from + 3, false);
        }
        if seats.looks > MOST_LOOKS {
            return None;
        }
    }
    seats.spread();
    for run in single {
        seats.seat(run.clone(), false);
    }
    let (to, from) = (seats.to, seats.from);
    let (new_start, new_line) = lines(b);
    Some([
        Words { start, line, to },
        Words {
            start: new_start,
            line: new_line,
            to: from,
        },
    ])
}

/// What the sheets of a PDF say again: heads, feet and page numbers.
#[derive(Default)]
struct Repeated {
    lines: HashSet<String>,
    /// Lines with the number of the page, without their numbers.
    numbered: HashSet<String>,
}

/// A line without its numbers, and the numbers.
fn numbers(line: &str) -> (String, Vec<u64>) {
    let (mut words, mut numbers) = (String::new(), Vec::new());
    for run in line
        .as_bytes()
        .chunk_by(|a, b| a.is_ascii_digit() == b.is_ascii_digit())
    {
        let run = String::from_utf8_lossy(run);
        match run.parse() {
            Ok(number) => {
                words.push('#');
                numbers.push(number);
            }
            Err(_) => words.push_str(&run),
        }
    }
    (words, numbers)
}

/// Whether the second line is the first with the number of the next page.
fn next_page(one: &str, next: &str) -> bool {
    let ((words, one), (same, next)) = (numbers(one), numbers(next));
    let mut counted = one
        .iter()
        .zip(&next)
        .filter(|(one, next)| one != next)
        .peekable();
    words == same && counted.peek().is_some() && counted.all(|(one, next)| one + 1 == *next)
}

/// Leaves each line that the sheets of a PDF repeat at the top or at the foot
/// once, at the end, where it parts no paragraph, and page numbers not at all.
fn once(lines: &[String], rows: &mut Vec<Line>) -> Repeated {
    let mut sheets: Vec<Vec<usize>> = vec![Vec::new()];
    for (at, line) in lines.iter().enumerate() {
        if line.is_empty() {
            sheets.push(Vec::new());
        } else {
            sheets.last_mut().expect("one is there").push(at);
        }
    }
    sheets.retain(|sheet| !sheet.is_empty());
    let mut repeated = Repeated::default();
    let mut out = BTreeSet::new();
    for pair in sheets.windows(2) {
        for foot in [false, true] {
            let nth = |sheet: &[usize], at: usize| {
                let at = if foot {
                    sheet.len().checked_sub(at + 1)?
                } else {
                    at
                };
                sheet.get(at).copied()
            };
            let mut level = true;
            for at in 0..EDGE {
                let (Some(x), Some(y)) = (nth(&pair[0], at), nth(&pair[1], at)) else {
                    break;
                };
                if level && next_page(&lines[x], &lines[y]) {
                    out.extend([x, y]);
                    repeated.numbered.insert(numbers(&lines[y]).0);
                    continue;
                }
                level &= lines[x] == lines[y];
                if level {
                    out.extend([x, y]);
                } else if foot || !pair[0].iter().any(|&at| lines[at] == lines[y]) {
                    break;
                }
                // Not level, it may be the head of a table that began further
                // down. It stays, as a line of a text can be there twice too.
                repeated.lines.insert(lines[y].clone());
            }
        }
    }
    let (edge, body): (Vec<Line>, Vec<Line>) = std::mem::take(rows)
        .into_iter()
        .partition(|row| out.contains(&row.at));
    let mut there: HashSet<&str> = body.iter().map(|row| &lines[row.at][..]).collect();
    *rows = body;
    rows.extend(edge.into_iter().filter(|row| {
        !repeated.numbered.contains(&numbers(&lines[row.at]).0) && there.insert(&lines[row.at])
    }));
    repeated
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
    let (mut before, mut after) = (HashSet::new(), HashSet::new());
    for (line, entry) in lines.iter().zip(&mut entries) {
        if !before.insert(line.0) {
            entry.0 = None;
        }
        if !after.insert(line.1) {
            entry.1 = None;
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
    let found = difference(&old, &new, names, stop);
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
