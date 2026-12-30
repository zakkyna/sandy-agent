//! AI programs installed on this computer: which are there, whether each is the
//! genuine program, and how one step is asked of it. Finding starts nothing and
//! reads nothing from a profile.
mod ask;
mod catalog;
mod recall;

pub(crate) use ask::Served;
pub use ask::{Answer, Asked, ask, probe, research, researches, work};
use catalog::{ADAPTERS, Adapter, SignIn};
pub use recall::kept;
use sandy_core::protocol_chat::Assistant;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Seek};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Every program Sandy knows, in the order it is shown.
pub fn known() -> Vec<Assistant> {
    let mut known: Vec<Assistant> = Vec::new();
    for adapter in &ADAPTERS {
        if !known.contains(&adapter.assistant) {
            known.push(adapter.assistant);
        }
    }
    known
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The genuine program, or a script in its place that only the person or the
    /// system can change.
    Detected,
    /// Something is in its place that macOS does not confirm to be it.
    Unrecognised,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installation {
    pub product: Assistant,
    /// The same for the same product in the same known place, also after an update.
    pub id: String,
    /// The real file, all links resolved.
    pub path: PathBuf,
    /// Its code directory hash; only the genuine program has one here.
    pub fingerprint: Option<String>,
    /// As its folder names it; unknown otherwise.
    pub version: Option<String>,
    pub state: State,
    /// The known place that led to the file.
    place: PathBuf,
    /// Its name in the catalogue.
    name: &'static str,
}

/// What is opened for the person to sign in.
pub enum Door {
    /// The program with its words, for a Terminal window.
    Terminal(PathBuf, &'static [&'static str]),
    App(PathBuf),
}

pub fn door(installation: &Installation) -> Option<Door> {
    let adapter = ADAPTERS
        .iter()
        .find(|adapter| adapter.name == installation.name)?;
    let app = |path: &Path| {
        path.ancestors()
            .filter(|part| part.extension().is_some_and(|end| end == "app"))
            .last()
            .map(Path::to_path_buf)
    };
    Some(match adapter.sign_in {
        SignIn::Here(words) => Door::Terminal(installation.path.clone(), words),
        SignIn::Beside(name, words) => {
            Door::Terminal(program(&installation.place.with_file_name(name))?, words)
        }
        SignIn::Window => Door::App(app(&installation.path)?),
    })
}

/// The maker's command that installs it, and then the program with the words of
/// its sign-in.
pub fn installer(
    one: Assistant,
    home: &Path,
) -> Option<(&'static str, PathBuf, &'static [&'static str])> {
    let (install, sign_in) = ADAPTERS
        .iter()
        .filter(|adapter| adapter.assistant == one)
        .find_map(|adapter| Some((adapter.install.as_ref()?, &adapter.sign_in)))?;
    let place = home.join(install.place.strip_prefix("~/")?);
    Some(match sign_in {
        SignIn::Here(words) => (install.command, place, words),
        SignIn::Beside(name, words) => (install.command, place.with_file_name(name), words),
        SignIn::Window => return None,
    })
}

/// Whether a file is signed as required, asked without running it.
pub trait Signatures {
    /// The code directory hash of a file that meets the requirement.
    fn cdhash(&self, file: &Path, requirement: &str) -> Option<String>;
}

/// The signature tool of macOS.
pub struct Codesign {
    program: PathBuf,
    limit: Duration,
}

impl Default for Codesign {
    fn default() -> Self {
        Self::with("/usr/bin/codesign".into(), Duration::from_secs(30))
    }
}

impl Codesign {
    pub fn with(program: PathBuf, limit: Duration) -> Self {
        Self { program, limit }
    }

    /// What it printed to its error output, when it ended well and in time.
    fn run(&self, options: &[&str], file: &Path) -> Option<String> {
        // A file rather than a pipe: nothing to drain while waiting.
        let mut said = tempfile::tempfile().ok()?;
        let mut child = Command::new(&self.program)
            .args(options)
            .arg(file)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(said.try_clone().ok()?)
            .spawn()
            .ok()?;
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() < self.limit => {
                    thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        };
        let mut text = String::new();
        said.rewind().ok()?;
        said.take(64 * 1024).read_to_string(&mut text).ok()?;
        status.success().then_some(text)
    }
}

impl Signatures for Codesign {
    fn cdhash(&self, file: &Path, requirement: &str) -> Option<String> {
        let requirement = format!("={requirement}");
        self.run(&["--verify", "--strict", "-R", &requirement], file)?;
        let shown = self.run(&["-d", "-vvv"], file)?;
        let hash = shown
            .lines()
            .find_map(|line| line.strip_prefix("CDHash="))?;
        (hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hash.to_string())
    }
}

/// Every installation in the known places, or only those of `one`. `root` is "/"
/// outside of tests.
pub fn discover(
    home: &Path,
    root: &Path,
    signatures: &dyn Signatures,
    one: Option<Assistant>,
) -> Vec<Installation> {
    let mut found: Vec<Installation> = Vec::new();
    if !cfg!(target_os = "macos") {
        return found;
    }
    for adapter in &ADAPTERS {
        if one.is_some_and(|one| one != adapter.assistant) {
            continue;
        }
        for (known, place) in places(adapter, home, root) {
            let Some(path) = program(&place) else {
                continue;
            };
            // Two ways to one file are one installation, with one allowance.
            if found.iter().any(|other| other.path == path) {
                continue;
            }
            let needed = requirement(adapter);
            let fingerprint = needed
                .as_ref()
                .and_then(|needed| signatures.cdhash(&path, needed));
            found.push(Installation {
                product: adapter.assistant,
                name: adapter.name,
                id: id(adapter, &known),
                version: version(&path),
                state: if needed.is_none() || fingerprint.is_some() {
                    State::Detected
                } else {
                    State::Unrecognised
                },
                fingerprint,
                path,
                place,
            });
        }
    }
    found
}

/// Asked right before a later use: false after an upgrade, a replacement or a
/// removal, and for what was never recognised.
pub fn still_same(installation: &Installation, signatures: &dyn Signatures) -> bool {
    let Some(adapter) = adapter(installation) else {
        return false;
    };
    installation.state == State::Detected
        && program(&installation.place).as_ref() == Some(&installation.path)
        && requirement(adapter).is_none_or(|needed| {
            let now = signatures.cdhash(&installation.path, &needed);
            now.is_some() && now == installation.fingerprint
        })
}

fn adapter(installation: &Installation) -> Option<&'static Adapter> {
    ADAPTERS.iter().find(|a| a.name == installation.name)
}

/// The known places of a program, each with the name it goes by in its id.
fn places(adapter: &Adapter, home: &Path, root: &Path) -> Vec<(String, PathBuf)> {
    let mut places: Vec<(String, PathBuf)> = adapter
        .places
        .iter()
        .map(|known| {
            let place = match known.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None => root.join(known.trim_start_matches('/')),
            };
            ((*known).to_owned(), place)
        })
        .collect();
    // Where Node's own installer of programs puts one, a folder a version.
    if let Some(command) = adapter.npm {
        for folder in node_folders(home, root) {
            let place = folder.join(command);
            places.push((place.to_string_lossy().into_owned(), place));
        }
    }
    places
}

/// Folders with a Node of the person's own, the newest first.
fn node_folders(home: &Path, root: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for (parent, starts) in [
        (root.join("opt/homebrew/opt"), "node"),
        (root.join("usr/local/opt"), "node"),
        (home.join(".nvm/versions/node"), "v"),
    ] {
        let mut here: Vec<(Vec<u64>, PathBuf)> = fs::read_dir(parent)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let version = name.strip_prefix(starts)?;
                let numbers = version
                    .split(['.', '@'])
                    .filter_map(|n| n.parse().ok())
                    .collect();
                Some((numbers, entry.path().join("bin")))
            })
            .collect();
        here.sort_by(|a, b| b.0.cmp(&a.0));
        folders.extend(here.into_iter().map(|(_, folder)| folder));
    }
    folders
}

/// The real file behind a place, when it is a program that only the person or
/// the system can change.
fn program(place: &Path) -> Option<PathBuf> {
    let path = place.canonicalize().ok()?;
    let file = fs::metadata(&path).ok()?;
    let owner = file.uid() == 0 || file.uid() == nix::unistd::geteuid().as_raw();
    (file.is_file() && owner && file.mode() & 0o111 != 0 && file.mode() & 0o022 == 0)
        .then_some(path)
}

/// None for a program that comes as a script, which macOS cannot vouch for.
fn requirement(adapter: &Adapter) -> Option<String> {
    adapter.signed.map(|(team, signing)| {
        format!(
            "anchor apple generic and identifier \"{signing}\" and certificate leaf[subject.OU] = \"{team}\""
        )
    })
}

fn id(adapter: &Adapter, known: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(adapter.name);
    digest.update([0]);
    digest.update(known);
    digest.finalize()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `.../versions/<version>` or `.../Caskroom/<name>/<version>/...`.
fn version(path: &Path) -> Option<String> {
    let parts: Vec<&str> = path.iter().filter_map(|part| part.to_str()).collect();
    let after = |folder: &str, skip: usize| {
        let at = parts.iter().position(|part| *part == folder)?;
        parts.get(at + skip).copied()
    };
    let version = after("versions", 1).or_else(|| after("Caskroom", 2))?;
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    (version.contains('.') && version.split('.').all(number)).then(|| version.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fault: a program that is installed where nobody looks for it is never found.
    #[test]
    fn what_is_installed_is_found_again() {
        for adapter in &ADAPTERS {
            if let Some(install) = &adapter.install {
                assert!(adapter.places.contains(&install.place), "{}", adapter.name);
                assert!(installer(adapter.assistant, Path::new("/home")).is_some());
            }
        }
    }
}
