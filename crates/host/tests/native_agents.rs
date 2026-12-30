//! Installed coding assistants: found and recognised, never started. The files
//! are stand-ins the test made itself in a folder of its own.
#![cfg(target_os = "macos")]

use sandy_core::protocol_chat::Assistant;
use sandy_host::agents::{Codesign, Installation, Signatures, State, discover, still_same};
use std::cell::RefCell;
use std::fs::{self, File, FileTimes};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// A computer of the test's own: `home` for the person, `root` for the rest.
struct Mac {
    folder: tempfile::TempDir,
}

impl Mac {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
        }
    }

    fn base(&self) -> PathBuf {
        self.folder.path().canonicalize().unwrap()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.base().join(name)
    }

    /// A program that leaves a marker when somebody starts it.
    fn program(&self, name: &str, says: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let marker = self.path("started");
        fs::write(
            &path,
            format!("#!/bin/sh\n# {says}\n: > '{}'\n", marker.display()),
        )
        .unwrap();
        mode(&path, 0o755);
        path
    }

    fn link(&self, name: &str, to: &Path) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        symlink(to, path).unwrap();
    }

    fn found(&self, signatures: &dyn Signatures) -> Vec<Installation> {
        discover(&self.path("home"), &self.path("root"), signatures, None)
    }

    fn files(&self) -> Vec<PathBuf> {
        let (mut all, mut folders) = (Vec::new(), vec![self.base()]);
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_dir() {
                    folders.push(entry.path());
                }
                all.push(entry.path());
            }
        }
        all.sort();
        all
    }
}

fn mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Stands in for macOS: a file that says `genuine <hash>` is signed with it.
#[derive(Default)]
struct Signed(RefCell<Vec<PathBuf>>);

impl Signatures for Signed {
    fn cdhash(&self, file: &Path, _requirement: &str) -> Option<String> {
        self.0.borrow_mut().push(file.to_path_buf());
        let text = fs::read_to_string(file).ok()?;
        let hash = text.lines().nth(1)?.strip_prefix("# genuine ")?;
        Some(hash.to_string())
    }
}

const CASK: &str = "root/opt/homebrew/Caskroom/codex/0.9.1/codex-aarch64-apple-darwin";
const CLAUDE: &str = "home/.local/share/claude/versions/2.1.0";

// Owner: the person's assistants are shown without spending anything of theirs.
#[test]
fn discovery_does_not_start_work() {
    let mac = Mac::new();
    let cask = mac.program(CASK, "genuine aa11");
    mac.link("root/opt/homebrew/bin/codex", &cask);
    mac.program("root/usr/local/bin/codex", "genuine bb22");
    // Signed out or not is not asked: it is only there.
    let claude = mac.program(CLAUDE, "genuine cc33");
    mac.link("home/.local/bin/claude", &claude);
    mac.program("home/.grok/bin/grok", "somebody else's program");

    fs::create_dir_all(mac.path("home/.codex")).unwrap();
    fs::write(mac.path("home/.codex/auth.json"), "secret").unwrap();
    mode(&mac.path("home/.codex/auth.json"), 0o000);
    // Read before it was written, so that a read would move the access time.
    let trap = mac.path("home/.claude.json");
    fs::write(&trap, "secret").unwrap();
    let before = SystemTime::now() - Duration::from_secs(86_400);
    File::options()
        .write(true)
        .open(&trap)
        .unwrap()
        .set_times(FileTimes::new().set_accessed(before))
        .unwrap();
    let files = mac.files();

    let signed = Signed::default();
    let found = mac.found(&signed);

    let seen: Vec<_> = found
        .iter()
        .map(|i| {
            (
                i.product,
                i.state,
                i.fingerprint.as_deref(),
                i.version.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (
                Assistant::Chatgpt,
                State::Detected,
                Some("aa11"),
                Some("0.9.1")
            ),
            (Assistant::Chatgpt, State::Detected, Some("bb22"), None),
            (
                Assistant::Claude,
                State::Detected,
                Some("cc33"),
                Some("2.1.0")
            ),
            (Assistant::Grok, State::Unrecognised, None, None),
        ]
    );
    assert_ne!(found[0].id, found[1].id);
    assert_eq!(found[0].id, mac.found(&signed)[0].id);
    assert!(!mac.path("started").exists(), "a program was started");
    assert_eq!(mac.files(), files, "something was installed or written");
    assert_eq!(fs::metadata(&trap).unwrap().accessed().unwrap(), before);
    for asked in signed.0.borrow().iter() {
        assert!(!asked.to_str().unwrap().contains("/.codex/"));
    }
}

// Owner: one installation reached two ways is not two balances.
#[test]
fn two_links_to_one_file_are_one_installation() {
    let mac = Mac::new();
    let cask = mac.program(CASK, "genuine aa11");
    mac.link("root/opt/homebrew/bin/codex", &cask);
    mac.link("root/usr/local/bin/codex", &cask);
    assert_eq!(mac.found(&Signed::default()).len(), 1);
}

// Misuse: something that others can change, or that is no program, is put in
// the place of an assistant.
#[test]
fn unsafe_or_broken_places_are_not_offered() {
    let mac = Mac::new();
    mode(
        &mac.program("root/usr/local/bin/codex", "genuine aa11"),
        0o777,
    );
    mode(
        &mac.program("home/.local/bin/claude", "genuine bb22"),
        0o775,
    );
    mode(&mac.program("home/.grok/bin/grok", "genuine cc33"), 0o644);
    fs::create_dir_all(mac.path("home/.local/bin/agy")).unwrap();
    mac.link("root/opt/homebrew/bin/codex", &mac.path("gone"));
    let turn = mac.path("root/opt/homebrew/bin/grok");
    mac.link("root/opt/homebrew/bin/grok", &turn);
    let signed = Signed::default();
    assert_eq!(mac.found(&signed), []);
    assert_eq!(*signed.0.borrow(), Vec::<PathBuf>::new());
}

// Fault: an assistant updates or is removed while Sandy remembers it.
#[test]
fn a_changed_installation_is_no_longer_the_same() {
    let mac = Mac::new();
    let claude = mac.program(CLAUDE, "genuine aa11");
    mac.link("home/.local/bin/claude", &claude);
    let signed = Signed::default();
    let was = mac.found(&signed).remove(0);
    assert!(still_same(&was, &signed));

    mac.program(CLAUDE, "genuine bb22");
    assert!(!still_same(&was, &signed), "replaced");
    mac.program(CLAUDE, "genuine aa11");
    mode(&claude, 0o777);
    assert!(!still_same(&was, &signed), "open to others");
    mode(&claude, 0o755);

    let newer = mac.program("home/.local/share/claude/versions/2.2.0", "genuine cc33");
    fs::remove_file(mac.path("home/.local/bin/claude")).unwrap();
    mac.link("home/.local/bin/claude", &newer);
    assert!(!still_same(&was, &signed), "upgraded, the old file is kept");
    let now = mac.found(&signed).remove(0);
    assert_eq!(now.id, was.id, "an update is the same assistant");
    assert_ne!(now.fingerprint, was.fingerprint);

    fs::remove_file(mac.path("home/.local/bin/claude")).unwrap();
    assert!(!still_same(&was, &signed), "removed");
}

// Fault: the signature tool of the computer hangs, fails or answers nonsense.
#[test]
fn an_unclear_answer_is_not_genuine() {
    let mac = Mac::new();
    mac.program("root/usr/local/bin/codex", "genuine aa11");
    let good = "echo CDHash=00112233445566778899aabbccddeeff00112233 >&2";
    for (name, body, genuine) in [
        ("good", good.to_string(), true),
        ("slow", format!("{good}\nexec /bin/sleep 30"), false),
        ("failing", format!("{good}\nexit 1"), false),
        ("garbled", "echo CDHash=not-a-hash >&2".to_string(), false),
        ("silent", String::new(), false),
    ] {
        let tool = mac.path(name);
        fs::write(&tool, format!("#!/bin/sh\n{body}\n")).unwrap();
        mode(&tool, 0o755);
        let started = Instant::now();
        let found = mac.found(&Codesign::with(tool, Duration::from_secs(1)));
        assert_eq!(found[0].state == State::Detected, genuine, "{name}");
        assert!(started.elapsed() < Duration::from_secs(10), "{name}");
    }
}

// Misuse: a changed program is passed off as the genuine one. Asked of the real
// macOS, about a program of the system.
#[test]
fn macos_refuses_a_changed_program() {
    let ours = r#"identifier "com.apple.true" and anchor apple"#;
    let codesign = Codesign::default();
    let system = Path::new("/usr/bin/true");
    assert!(codesign.cdhash(system, ours).is_some());
    let other = r#"identifier "com.apple.false" and anchor apple"#;
    assert_eq!(codesign.cdhash(system, other), None);

    let mac = Mac::new();
    let copy = mac.path("true");
    fs::copy(system, &copy).unwrap();
    assert!(codesign.cdhash(&copy, ours).is_some());
    let mut bytes = fs::read(&copy).unwrap();
    // A byte of the code of each architecture it has.
    for at in code_starts(&bytes) {
        bytes[at + 0x1000] ^= 1;
    }
    fs::write(&copy, bytes).unwrap();
    assert_eq!(codesign.cdhash(&copy, ours), None);
}

/// Where each architecture of a universal program begins.
fn code_starts(bytes: &[u8]) -> Vec<usize> {
    let word = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    if word(0) != 0xcafe_babe {
        return vec![0];
    }
    (0..word(4) as usize)
        .map(|n| word(16 + n * 20) as usize)
        .collect()
}
