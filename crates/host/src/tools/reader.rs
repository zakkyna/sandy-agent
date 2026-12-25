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
mod mac {
    use super::super::confine::{End, Run, private_folder, run};
    use super::{Path, Value};
    use sandy_core::ports::Cancellation;
    use std::ffi::OsStr;
    use std::path::PathBuf;
    use std::time::Duration;

    const PROFILE: &str = include_str!("reader.sb");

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
        let answer = once(question, file, page, false, stop)?;
        let unreadable = |of: &Value| of["unreadable"] == true;
        let pages = answer["pages"].as_array();
        if unreadable(&answer) || pages.is_some_and(|pages| pages.iter().any(unreadable)) {
            return Ok(once(question, file, page, true, stop).unwrap_or(answer));
        }
        Ok(answer)
    }

    /// `any_card` lets text recognition use any graphics card, which is slow.
    fn once(
        question: &str,
        file: &Path,
        page: Option<u64>,
        any_card: bool,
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
                limit: Duration::from_secs(if question == "page" { 30 } else { 120 }),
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
