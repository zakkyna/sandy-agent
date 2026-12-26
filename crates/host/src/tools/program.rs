//! The tool `run_program`: a script of the brain, confined to the job folder.
use super::confine::{End, Printed, Run, mark, run};
use super::{Job, drafts};
use sandy_core::agent::{Outcome, RAN_WELL, TIMED_OUT};
use sandy_core::ports::Cancellation;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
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
/// The most of one long output that is saved.
const SAVED: usize = 5_000_000;
/// A shell's exit code when it found no program of the name.
const NOT_FOUND: i32 = 127;
/// How macOS begins when a name such as python3 or git is only there to ask for
/// the developer tools, which a script cannot use.
const PLACEHOLDER: [&str; 2] = ["xcode-select: ", "xcrun: error"];
const NOT_HERE: &str = "That program is not on this Mac and cannot be installed here. Use javascript, or the programs named in the tool.";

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
            nice: 0,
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
            whole: SAVED,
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
    let errors = String::from_utf8_lossy(&ran.errors.shown);
    let missing = matches!(ran.end, End::Code(NOT_FOUND))
        || PLACEHOLDER.iter().any(|said| errors.contains(said));
    let mut text = format!(
        "{end}\nstdout:\n{}\nstderr:\n{}\ndrafts now in out/: {}",
        printed(job, &ran.output),
        printed(job, &ran.errors),
        list(&drafts(&out).into_keys().collect::<Vec<_>>()),
    );
    if !removed.is_empty() {
        text.push_str(&format!(
            "\nRemoved from out/, because a link is not a file: {}",
            list(&removed)
        ));
    }
    if missing {
        text.push('\n');
        text.push_str(NOT_HERE);
    }
    Ok(Outcome::Done {
        text,
        pictures: Vec::new(),
        made,
        unread: Vec::new(),
        web: None,
    })
}

/// One output as the model is shown it. What is left out is saved in work/.
fn printed(job: &Job, printed: &Printed) -> String {
    let mut text = String::from_utf8_lossy(&printed.shown).into_owned();
    if printed.left_out > 0 {
        text.push_str(&format!(
            "\n{} of {} bytes left out",
            grouped(printed.left_out),
            grouped(printed.bytes)
        ));
        if let Ok(name) = save(job, &printed.whole) {
            let saved = printed.whole.len() as u64;
            text.push_str(&if saved < printed.bytes {
                format!("; its first {} bytes are in {name}", grouped(saved))
            } else {
                format!("; all of it is in {name}")
            });
        }
    }
    text
}

/// Writes under the next free name in work/. A name that is taken, also by a
/// link a script put there, is never written through.
fn save(job: &Job, bytes: &[u8]) -> io::Result<String> {
    let work = job.folder_in("work").map_err(io::Error::other)?;
    for number in 1..1000 {
        let name = format!("output-{number}.txt");
        match fs::File::create_new(work.join(&name)) {
            Ok(mut file) => return file.write_all(bytes).map(|()| format!("work/{name}")),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// 1234567 as "1,234,567".
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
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
