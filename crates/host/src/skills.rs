//! The skills the person has for the AI programs on this computer: folders with a
//! `SKILL.md` that says how to do one kind of work. Sandy reads them where they are
//! and keeps a copy of those the person chooses. The original stays as it is.
use sandy_core::policy::address::invisible;
use std::fs;
use std::io::{self, Cursor, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use zip::write::SimpleFileOptions;

/// Where each program keeps the person's own, below their home folder. `.agents` is
/// the one several share.
const PLACES: [&str; 12] = [
    ".agents/skills",
    ".claude/skills",
    ".codex/skills",
    ".gemini/skills",
    ".copilot/skills",
    ".cursor/skills",
    ".qwen/skills",
    ".kimi/skills",
    ".grok/skills",
    ".kiro/skills",
    ".config/goose/skills",
    ".config/opencode/skills",
];
/// The words of a skill.
pub(crate) const WORDS: &str = "SKILL.md";
/// The most a skill can be: its words, its files, their number and how deep they lie.
const LONGEST: u64 = 200_000;
const LARGEST: u64 = 20_000_000;
const MOST: usize = 1_000;
const DEEPEST: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    /// What it is for, in its own words.
    pub about: String,
    pub folder: PathBuf,
    pub too_big: bool,
}

/// All of them by name. Of two with one name it is the one changed last.
pub fn find(home: &Path) -> Vec<Skill> {
    let mut found: Vec<(Skill, SystemTime)> = Vec::new();
    let own = PLACES.iter().flat_map(|place| within(&home.join(place)));
    for path in own.chain(synced(home)) {
        let called = path.file_name().unwrap_or_default().to_string_lossy();
        if called.starts_with('.') {
            continue;
        }
        // One folder is often a link to that of another program.
        let real = path.canonicalize().ok();
        let Some((skill, at)) = real.and_then(|real| read(&real, &called)) else {
            continue;
        };
        let same = |(one, _): &&mut (Skill, _)| one.name.eq_ignore_ascii_case(&skill.name);
        match found.iter_mut().find(same) {
            Some(one) if one.1 < at => *one = (skill, at),
            Some(_) => {}
            None => found.push((skill, at)),
        }
    }
    let mut all: Vec<_> = found.into_iter().map(|(skill, _)| skill).collect();
    all.sort_by_key(|skill| skill.name.to_lowercase());
    all
}

pub(crate) fn within(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

/// Those the person made on claude.ai, which Claude keeps here in a folder for each
/// account, with a list. The ones on it that Anthropic made are for Claude's own
/// tools.
fn synced(home: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for account in within(&home.join(".claude/skills/synced")) {
        let list = fs::read(account.join("manifest.json")).unwrap_or_default();
        let list: serde_json::Value = serde_json::from_slice(&list).unwrap_or_default();
        for one in list["skills"].as_array().into_iter().flatten() {
            let theirs = one["source"]
                .as_str()
                .is_some_and(|source| !source.starts_with("anthropic"));
            if let Some(name) = one["name"].as_str().filter(|name| can_be_named(name))
                && theirs
            {
                all.push(account.join(name));
            }
        }
    }
    all
}

fn read(folder: &Path, called: &str) -> Option<(Skill, SystemTime)> {
    let (name, about, at) = words(folder, called)?;
    let skill = Skill {
        name,
        about,
        too_big: files(folder).is_err(),
        folder: folder.into(),
    };
    Some((skill, at))
}

/// The name of the skill in this folder, what it is for and when that was written.
pub(crate) fn words(folder: &Path, called: &str) -> Option<(String, String, SystemTime)> {
    let words = folder.join(WORDS);
    let text = text(&words)?;
    let name = field(&text, "name").filter(|name| can_be_named(name));
    let name = name.or_else(|| can_be_named(called).then(|| called.into()))?;
    let about = field(&text, "description").filter(|about| !about.is_empty())?;
    Some((name, about, fs::metadata(words).ok()?.modified().ok()?))
}

/// What a file says, unless it is a link or too long.
pub(crate) fn text(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    let fits = meta.is_file() && meta.len() <= LONGEST;
    fits.then(|| fs::read_to_string(path).ok())?
}

/// It becomes the name of a folder.
pub(crate) fn can_be_named(name: &str) -> bool {
    let allowed = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.');
    !name.is_empty()
        && name.chars().count() <= 64
        && !name.starts_with(['.', ' '])
        && !name.ends_with(' ')
        && name.chars().all(allowed)
}

/// One field of the lines between the two `---` a skill begins with, as one line. A
/// value there is plain, in quotes, or goes on in the lines further in.
pub(crate) fn field(text: &str, key: &str) -> Option<String> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    (lines.next()?.trim_end() == "---").then_some(())?;
    let head: Vec<_> = lines
        .by_ref()
        .take_while(|l| l.trim_end() != "---")
        .collect();
    let at = head
        .iter()
        .position(|line| line.strip_prefix(key).is_some_and(|l| l.starts_with(':')))?;
    let first = head[at][key.len() + 1..].trim();
    let first = if first.starts_with(['>', '|']) {
        ""
    } else {
        first
    };
    let more = head[at + 1..]
        .iter()
        .take_while(|line| line.is_empty() || line.starts_with([' ', '\t']));
    let whole = std::iter::once(first)
        .chain(more.copied())
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ");
    let inside = |quote: char| {
        whole
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
    };
    let plain = match (inside('"'), inside('\'')) {
        (Some(words), _) => words.replace("\\\"", "\"").replace("\\\\", "\\"),
        (_, Some(words)) => words.replace("''", "'"),
        _ => whole,
    };
    Some(seen(&plain))
}

/// The words as the person would see them.
pub(crate) fn seen(words: &str) -> String {
    words.chars().filter(|c| !invisible(*c)).collect()
}

/// Its files with their paths in it. What is hidden stays behind, and so does a
/// link: it may lead anywhere. What npm fetched is for a program Sandy does not run.
pub(crate) fn files(folder: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let too_big = || io::Error::other("too big");
    let mut all = Vec::new();
    let mut size = 0;
    let mut open = vec![(String::new(), folder.to_path_buf(), 0)];
    while let Some((within, path, deep)) = open.pop() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = entry.file_name().into_string().unwrap_or_default();
            if name.is_empty()
                || name.starts_with('.')
                || name.contains('\\')
                || name == "node_modules"
            {
                continue;
            }
            let name = format!("{within}{name}");
            if kind.is_dir() {
                if deep == DEEPEST {
                    return Err(too_big());
                }
                open.push((format!("{name}/"), entry.path(), deep + 1));
            } else if kind.is_file() {
                size += entry.metadata()?.len();
                all.push((name, entry.path()));
            }
            if size > LARGEST || all.len() > MOST || open.len() > MOST {
                return Err(too_big());
            }
        }
    }
    all.sort();
    Ok(all)
}

pub fn pack(folder: &Path) -> io::Result<Vec<u8>> {
    let mut pack = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().unix_permissions(0o600);
    let mut left = LARGEST;
    for (name, path) in files(folder)? {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(path)?;
        pack.start_file(name, options)?;
        // It may grow while it is read.
        let read = io::copy(&mut file.take(left + 1), &mut pack)?;
        left = left
            .checked_sub(read)
            .ok_or_else(|| io::Error::other("too big"))?;
    }
    Ok(pack.finish()?.into_inner())
}

/// Lays the files out in the new folder `into`, for reading only, and tells their
/// paths in it. A pack may come from a backup that somebody else made.
pub(crate) fn unpack(pack: &[u8], into: &Path) -> io::Result<Vec<String>> {
    let broken = || io::Error::other("broken pack");
    let mut pack = zip::ZipArchive::new(Cursor::new(pack))?;
    let mut folders = fs::DirBuilder::new();
    folders.mode(0o700);
    folders.create(into)?;
    folders.recursive(true);
    if pack.len() > MOST {
        return Err(broken());
    }
    let mut left = LARGEST;
    let mut names = Vec::new();
    for at in 0..pack.len() {
        let entry = pack.by_index(at)?;
        let name = entry.name()?.to_string();
        let stays = |part: &str| !part.is_empty() && !part.starts_with('.') && !part.contains('\0');
        if !name.split('/').all(stays) {
            return Err(broken());
        }
        let path = into.join(&name);
        folders.create(path.parent().ok_or_else(broken)?)?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o400)
            .open(path)?;
        let read = io::copy(&mut entry.take(left + 1), &mut file)?;
        file.flush()?;
        left = left.checked_sub(read).ok_or_else(broken)?;
        names.push(name);
    }
    Ok(names)
}
