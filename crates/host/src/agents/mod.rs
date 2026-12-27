//! Coding assistants installed on this computer: which are there and whether
//! each is the genuine signed program. Nothing is started, installed or read
//! from a profile, so whether somebody is signed in, has allowance left or may
//! use it stays unknown until a later step asks.
mod codex;

use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Seek};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    Codex,
    ClaudeCode,
    Antigravity,
    OpenCode,
}

struct Adapter {
    product: Product,
    /// Part of the connection id: never change it.
    name: &'static str,
    /// The Apple Team ID and signing identifier of the genuine program.
    team: &'static str,
    signing: &'static str,
    /// Where its installers put it. "~/" is the person's home folder. The
    /// search path is never walked.
    places: &'static [&'static str],
}

const ADAPTERS: [Adapter; 4] = [
    codex::CODEX,
    Adapter {
        product: Product::ClaudeCode,
        name: "claude-code",
        team: "Q6L2SF6YDW",
        signing: "com.anthropic.claude-code",
        places: &["~/.local/bin/claude"],
    },
    Adapter {
        product: Product::Antigravity,
        name: "antigravity",
        team: "EQHXZ8M8AV",
        signing: "cli",
        places: &["~/.local/bin/agy"],
    },
    Adapter {
        product: Product::OpenCode,
        name: "opencode",
        team: "5NZ4Q7NXJ4",
        signing: "opencode",
        places: &["~/.opencode/bin/opencode", "/opt/homebrew/bin/opencode"],
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The genuine program.
    Detected,
    /// Something is in its place that macOS does not confirm to be it.
    Unrecognised,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Installation {
    pub product: Product,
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

/// Every installation in the known places. `root` is "/" outside of tests.
pub fn discover(home: &Path, root: &Path, signatures: &dyn Signatures) -> Vec<Installation> {
    let mut found: Vec<Installation> = Vec::new();
    if !cfg!(target_os = "macos") {
        return found;
    }
    for adapter in &ADAPTERS {
        for known in adapter.places {
            let place = match known.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None => root.join(known.trim_start_matches('/')),
            };
            let Some(path) = program(&place) else {
                continue;
            };
            // Two ways to one file are one installation, with one allowance.
            if found.iter().any(|other| other.path == path) {
                continue;
            }
            let fingerprint = signatures.cdhash(&path, &requirement(adapter));
            found.push(Installation {
                product: adapter.product,
                id: id(adapter, known),
                version: version(&path),
                state: match fingerprint {
                    Some(_) => State::Detected,
                    None => State::Unrecognised,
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
    let adapter = ADAPTERS.iter().find(|a| a.product == installation.product);
    let (Some(adapter), Some(fingerprint)) = (adapter, &installation.fingerprint) else {
        return false;
    };
    program(&installation.place).as_ref() == Some(&installation.path)
        && signatures
            .cdhash(&installation.path, &requirement(adapter))
            .as_ref()
            == Some(fingerprint)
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

fn requirement(adapter: &Adapter) -> String {
    format!(
        "anchor apple generic and identifier \"{}\" and certificate leaf[subject.OU] = \"{}\"",
        adapter.signing, adapter.team
    )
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
