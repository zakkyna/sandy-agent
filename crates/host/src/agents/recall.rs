//! What an AI program on this computer kept of the person: its notes, and what
//! they asked it lately. It is read where it is and shown to that program alone.
use sandy_core::ports::UnixMillis;
use sandy_core::protocol_chat::MemorySource;
use serde_json::Value;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Below the home folder, "*" for any name: the notes, and the talks with one
/// message a line.
type Places = (&'static [&'static str], &'static [&'static str]);

/// The most characters of all notes and of one, of all requests and of one.
const NOTES: (usize, usize) = (100_000, 12_000);
const REQUESTS: (usize, usize) = (40_000, 400);
/// The most talks that are read, the newest first, and the most bytes of one.
const TALKS: usize = 80;
const TALK: u64 = 2_000_000;

fn places(source: MemorySource) -> Option<Places> {
    match source {
        // <https://learn.chatgpt.com/docs/customization/memories>
        MemorySource::ChatgptApp => Some((
            &[
                ".codex/AGENTS.md",
                ".codex/memories/*.md",
                ".codex/memories/*/*.md",
                ".codex/memories_v2/*.md",
                ".codex/memories_v2/*/*.md",
            ],
            &[".codex/sessions/*/*/*/*.jsonl"],
        )),
        // <https://code.claude.com/docs/en/memory>
        MemorySource::ClaudeApp => Some((
            &[".claude/CLAUDE.md", ".claude/projects/*/memory/*.md"],
            &[".claude/projects/*/*.jsonl"],
        )),
        // <https://geminicli.com/docs/tools/memory/>
        MemorySource::GeminiApp => Some((&[".gemini/GEMINI.md"], &[])),
        _ => None,
    }
}

/// All of it as one text, empty when there is nothing.
pub fn kept(source: MemorySource, home: &Path) -> String {
    let Some((notes, talks)) = places(source) else {
        return String::new();
    };
    let mut text = String::new();
    let mut left = NOTES.0;
    for place in notes {
        for (path, at) in newest(home, place) {
            let words = read(&path, 4 * NOTES.1 as u64);
            let words: String = words.trim().chars().take(NOTES.1.min(left)).collect();
            if !words.is_empty() {
                left -= words.chars().count();
                text.push_str(&format!("## A note of {}\n{words}\n\n", day(at)));
            }
        }
    }
    let mut asked = String::new();
    let mut left = REQUESTS.0;
    let all = talks.iter().flat_map(|place| newest(home, place));
    for (path, at) in all.take(TALKS) {
        for request in read(&path, TALK).lines().filter_map(request) {
            let request: String = request.chars().take(REQUESTS.1.min(left)).collect();
            if !request.is_empty() {
                left -= request.chars().count();
                asked.push_str(&format!("- {}: {request}\n", day(at)));
            }
        }
    }
    if !asked.is_empty() {
        text.push_str(&format!("## What the person asked lately\n{asked}"));
    }
    text
}

/// The person's own words in one line of a talk. What the program put in front of
/// them starts with a tag or a heading.
fn request(line: &str) -> Option<String> {
    if !line.contains(r#""role":"user""#) {
        return None;
    }
    let line: Value = serde_json::from_str(line).ok()?;
    let theirs = |of: &&Value| of["role"] == "user";
    let said = [&line["message"], &line["payload"]]
        .into_iter()
        .find(theirs)?;
    if line["isSidechain"] == true || line["isMeta"] == true {
        return None;
    }
    let words = match &said["content"] {
        Value::String(words) => words.clone(),
        Value::Array(parts) => {
            let parts = parts.iter().filter_map(|part| part["text"].as_str());
            parts
                .filter(|part| !part.trim_start().starts_with(['<', '#']))
                .collect::<Vec<_>>()
                .join(" ")
        }
        _ => return None,
    };
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    (!words.is_empty() && !words.starts_with(['<', '#'])).then_some(words)
}

/// The files at a place, the one changed last first.
fn newest(home: &Path, place: &str) -> Vec<(PathBuf, SystemTime)> {
    let mut found = vec![home.to_path_buf()];
    for part in place.split('/') {
        found = found
            .iter()
            .flat_map(|folder| match part.split_once('*') {
                None => vec![folder.join(part)],
                Some((_, end)) => fs::read_dir(folder)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|entry| entry.file_name().to_string_lossy().ends_with(end))
                    .map(|entry| entry.path())
                    .collect(),
            })
            .collect();
    }
    let mut found: Vec<(PathBuf, SystemTime)> = found
        .into_iter()
        .filter_map(|path| {
            let file = fs::metadata(&path).ok().filter(|file| file.is_file())?;
            Some((path, file.modified().ok()?))
        })
        .collect();
    found.sort_by(|one, other| other.1.cmp(&one.1).then_with(|| one.0.cmp(&other.0)));
    found
}

fn read(path: &Path, most: u64) -> String {
    let mut bytes = Vec::new();
    let file = File::open(path).and_then(|file| file.take(most).read_to_end(&mut bytes));
    match file {
        Ok(_) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }
}

fn day(at: SystemTime) -> String {
    let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let at = crate::local(UnixMillis(since.as_millis() as u64)).to_string();
    at[..10].to_owned()
}
