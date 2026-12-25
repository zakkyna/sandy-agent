//! The tool `run_program`: a script of the brain, confined to the job folder.
use super::confine::{End, Run, mark, run};
use super::{Job, drafts};
use sandy_core::agent::{Outcome, RAN_WELL, TIMED_OUT};
use sandy_core::ports::Cancellation;
use std::ffi::OsStr;
use std::fs;
use std::time::Duration;

const PROFILE: &str = include_str!("program.sb");
/// The most drafts one answer names.
const NAMED: usize = 50;
const LIMIT: Duration = Duration::from_secs(120);
/// The shell for scripts. /bin/sh and bash write a here-document to /tmp, which
/// a script cannot; zsh writes it where TMPPREFIX says, and run as sh it
/// behaves closest to what models write.
const SHELL: &[&str] = &[
    "/bin/zsh",
    "--emulate",
    "sh",
    // [[ x =~ (y) ]] and {a,b} as in bash.
    "+o",
    "shglob",
    "+o",
    "ignorebraces",
    "-o",
    "bashrematch",
    // No start-up file, also none the script wrote in an earlier call.
    "-o",
    "norcs",
];
/// 200 MB in the 1024 byte blocks of `ulimit -f`.
const LIMITS: &str = "ulimit -f 195312 && ulimit -t 120 && exec \"$@\"";

pub(super) fn run_program(
    job: &Job,
    language: &str,
    code: &str,
    stop: &dyn Cancellation,
) -> Result<Outcome, String> {
    let (interpreter, extension): (&[&str], _) = match language {
        "javascript" => (&["/usr/bin/osascript", "-l", "JavaScript"], "js"),
        "shell" => (SHELL, "sh"),
        _ => return Err("language is \"javascript\" or \"shell\".".into()),
    };
    let work = job.folder_in("work")?;
    let out = job.folder_in("out")?;
    let mark = mark(&job.root).map_err(|e| format!("The sandbox could not be prepared: {e}"))?;
    let script = work.join(format!("script.{extension}"));
    let _ = fs::remove_file(&script);
    fs::write(&script, code).map_err(|e| format!("The script could not be saved: {e}"))?;
    let temporary = work.join("zsh");
    let before = drafts(&out);
    let mut command: Vec<&OsStr> = ["/bin/sh", "-c", LIMITS, "sh"].map(OsStr::new).to_vec();
    command.extend(interpreter.iter().map(OsStr::new));
    command.push(script.as_os_str());
    let ran = run(
        Run {
            profile: PROFILE,
            params: &[
                ("JOB", &job.root),
                ("WORK", &work),
                ("OUT", &out),
                ("MARK", &mark),
            ],
            command: &command,
            folder: &job.root,
            env: &[
                ("HOME", &work),
                ("TMPDIR", &work),
                ("TMPPREFIX", &temporary),
            ],
            limit: LIMIT,
            keep: 4000,
        },
        stop,
    )
    .map_err(|e| format!("The script could not be run: {e}"))?;
    let removed = super::remove_links(&out);
    let made: Vec<String> = drafts(&out)
        .into_iter()
        .filter(|(name, seen)| before.get(name) != Some(seen))
        .map(|(name, _)| name)
        .take(NAMED)
        .collect();
    let end = match ran.end {
        End::Code(0) => RAN_WELL.trim_end().into(),
        End::Code(code) => format!("exit: {code}"),
        // The limit of processor time: a script on several cores reaches it first.
        End::Signal(nix::libc::SIGXCPU) => TIMED_OUT.into(),
        End::Signal(signal) => format!("ended by signal {signal} (a limit was reached)"),
        End::TimedOut => TIMED_OUT.into(),
        End::Stopped => "stopped".into(),
    };
    let mut text = format!(
        "{end}\nstdout:\n{}\nstderr:\n{}\ndrafts now in out/: {}",
        String::from_utf8_lossy(&ran.output),
        String::from_utf8_lossy(&ran.errors),
        list(&drafts(&out).into_keys().collect::<Vec<_>>()),
    );
    if !removed.is_empty() {
        text.push_str(&format!(
            "\nRemoved from out/, because a link is not a file: {}",
            list(&removed)
        ));
    }
    Ok(Outcome::Done {
        text,
        pictures: Vec::new(),
        made,
        unread: Vec::new(),
    })
}

fn list(names: &[String]) -> String {
    if names.is_empty() {
        "none".into()
    } else if names.len() > NAMED {
        format!(
            "{} and {} more",
            names[..NAMED].join(", "),
            names.len() - NAMED
        )
    } else {
        names.join(", ")
    }
}
