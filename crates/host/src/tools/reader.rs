//! The Swift helper `sandy-reader`, which lies beside the program that runs.
use serde_json::Value;
use std::path::Path;

#[cfg(not(target_os = "macos"))]
pub(super) fn ask(
    _: &str,
    _: &Path,
    _: Option<u64>,
    _: &dyn sandy_core::ports::Cancellation,
) -> Result<Value, String> {
    Err("Reading this kind of file is not available on this computer yet.".into())
}

#[cfg(target_os = "macos")]
pub(super) use mac::ask;
#[cfg(target_os = "macos")]
pub(crate) use mac::warm_up;

#[cfg(target_os = "macos")]
mod mac {
    use super::super::confine::{End, Run, private_folder, run};
    use super::{Path, Value};
    use sandy_core::ports::Cancellation;
    use std::ffi::OsStr;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    const PROFILE: &str = include_str!("reader.sb");
    /// A white square of 64 dots: the picture the program reads for itself.
    const BLANK: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x40\0\0\0\x40\x08\0\0\0\0\x8f\x02\x2e\x02\0\0\0\x29IDATx\xda\xed\xccA\x11\0\0\x0c\x02\x20\xfb\x97\xd6\x10\xfb\xed\x20\0\xe9Q\x04\x02\x81@\x20\x10\x08\x04\x02\x81@\x20\x10\x7c\x0f\x06\xa7\x0b\xf0\xe2\xaa\xf0\x0c2\0\0\0\0IEND\xaeB\x60\x82";
    /// How many readings somebody waits for are under way.
    static READING: AtomicUsize = AtomicUsize::new(0);

    struct Reading;
    impl Drop for Reading {
        fn drop(&mut self) {
            READING.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Stops the program's own reading when it must, or when somebody waits for
    /// one: two first readings at once can both fail.
    struct GivingWay<'a> {
        stop: &'a dyn Cancellation,
        gave: AtomicBool,
    }
    impl Cancellation for GivingWay<'_> {
        fn cancelled(&self) -> bool {
            if READING.load(Ordering::SeqCst) > 0 {
                self.gave.store(true, Ordering::SeqCst);
            }
            self.gave.load(Ordering::SeqCst) || self.stop.cancelled()
        }
    }

    fn beside() -> Option<PathBuf> {
        let program = std::env::current_exe().ok()?.canonicalize().ok()?;
        let folder = program.parent()?;
        // In an app it lies in Contents/Helpers. Beside the program in
        // Contents/MacOS, macOS takes it for the app and text recognition fails.
        let in_app = folder.parent()?.join("Helpers/sandy-reader");
        Some(if in_app.is_file() {
            in_app
        } else {
            folder.join("sandy-reader")
        })
    }

    /// One question about one file.
    pub(in super::super) fn ask(
        question: &str,
        file: &Path,
        page: Option<u64>,
        stop: &dyn Cancellation,
    ) -> Result<Value, String> {
        READING.fetch_add(1, Ordering::SeqCst);
        let _reading = Reading;
        asked(question, file, page, false, stop)
    }

    fn unreadable(of: &Value) -> bool {
        of["unreadable"] == true
            || of["pages"]
                .as_array()
                .is_some_and(|pages| pages.iter().any(unreadable))
    }

    fn asked(
        question: &str,
        file: &Path,
        page: Option<u64>,
        own: bool,
        stop: &dyn Cancellation,
    ) -> Result<Value, String> {
        let answer = once(question, file, page, false, own, stop)?;
        if unreadable(&answer) {
            return Ok(once(question, file, page, true, own, stop).unwrap_or(answer));
        }
        Ok(answer)
    }

    /// The first text recognition after an installation makes macOS build its
    /// model, which can take longer than a reading may. So the program reads a
    /// picture of its own, once for each version of the reader. It gives way to
    /// every reading somebody waits for, and is tried again after it. While other
    /// programs keep the neural engine busy it can fail, and is tried again too.
    pub(crate) fn warm_up(stop: &dyn Cancellation) {
        // Not in the first moments, which belong to the start.
        let mut wait = 30;
        let mut tries = 5;
        loop {
            for _ in 0..wait {
                if stop.cancelled() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            wait = 5;
            let turn = GivingWay {
                stop,
                gave: AtomicBool::new(false),
            };
            if turn.cancelled() {
                continue;
            }
            let read = first_reading(&turn);
            if stop.cancelled() {
                return;
            }
            if !turn.gave.load(Ordering::SeqCst) {
                let Err(why) = read else { return };
                eprintln!("sandy-host: the first reading did not work: {why}");
                tries -= 1;
                if tries == 0 {
                    return;
                }
                wait = 300;
            }
        }
    }

    fn first_reading(stop: &dyn Cancellation) -> Result<(), String> {
        let program = beside().ok_or("Sandy's reader is missing.")?;
        let version = program
            .metadata()
            .and_then(|found| Ok((found.len(), found.modified()?)))
            .map_err(|e| e.to_string())?;
        let version = format!("{version:?}");
        let cache = private_folder("sandy-reader").map_err(|e| e.to_string())?;
        let done = cache.join("warmed");
        if std::fs::read_to_string(&done).is_ok_and(|read| read == version) {
            return Ok(());
        }
        let picture = cache.join("warm.png");
        std::fs::write(&picture, BLANK).map_err(|e| e.to_string())?;
        if unreadable(&asked("picture", &picture, None, true, stop)?) {
            return Err("text recognition does not work".into());
        }
        std::fs::write(done, version).map_err(|e| e.to_string())
    }

    /// `any_card` lets text recognition use any graphics card, which is slow.
    /// `own` is the program's own reading: nobody waits for it.
    fn once(
        question: &str,
        file: &Path,
        page: Option<u64>,
        any_card: bool,
        own: bool,
        stop: &dyn Cancellation,
    ) -> Result<Value, String> {
        let program = beside()
            .filter(|p| p.is_file())
            .ok_or("Sandy's reader is missing on this computer.")?;
        let folder = program.parent().ok_or("Sandy's reader is missing.")?;
        // Where text recognition keeps its compiled models.
        let cache = private_folder("sandy-reader").map_err(|e| e.to_string())?;
        // The sandbox knows a file by its real path only.
        let file = file.canonicalize().map_err(|e| e.to_string())?;
        let page = page.map(|p| p.to_string());
        let mut command = vec![program.as_os_str(), OsStr::new(question), file.as_os_str()];
        command.extend(page.as_deref().map(OsStr::new));
        let mut params = vec![
            ("PROGRAM", program.as_path()),
            ("BESIDE", folder),
            ("INPUT", &file),
            ("CACHE", &cache),
        ];
        if any_card {
            params.push(("ANY_CARD", Path::new("yes")));
        }
        let ran = run(
            Run {
                profile: PROFILE,
                params: &params,
                command: &command,
                folder: &cache,
                env: &[
                    ("HOME", &cache),
                    ("CFFIXED_USER_HOME", &cache),
                    ("TMPDIR", &cache),
                ],
                // Somebody waits for one page; a whole file may take longer.
                limit: Duration::from_secs(match question {
                    _ if own => 600,
                    "page" => 30,
                    _ => 120,
                }),
                nice: if own { 10 } else { 0 },
                keep: 8_000_000,
                whole: 0,
            },
            stop,
        )
        .map_err(|e| format!("Sandy's reader could not be started: {e}"))?;
        match ran.end {
            End::Code(0) => serde_json::from_slice(&ran.output.shown)
                .map_err(|_| "Sandy's reader gave no answer.".into()),
            End::TimedOut => Err("Reading it took too long.".into()),
            End::Stopped => Err("Stopped.".into()),
            _ => {
                let said = String::from_utf8_lossy(&ran.errors.shown);
                let why = said.lines().last().unwrap_or("It could not be read.");
                Err(why.to_string())
            }
        }
    }
}
