//! Running a program inside a Seatbelt sandbox, and ending all of it.
use nix::libc;
use nix::sys::signal::{Signal, kill, killpg};
use nix::unistd::Pid;
use sandy_core::ports::Cancellation;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::ffi::{CString, c_char, c_int};
use std::fs::{self, DirBuilder};
use std::io::{self, Read};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

unsafe extern "C" {
    /// From libsystem_sandbox: 0 when the process may do this, 1 when not.
    fn sandbox_check(pid: libc::pid_t, operation: *const c_char, filter: c_int, ...) -> c_int;
}
const FILTER_PATH: c_int = 1;
const NO_REPORT: c_int = 0x4000_0000;

pub(super) struct Run<'a> {
    pub profile: &'a str,
    pub params: &'a [(&'a str, &'a Path)],
    pub command: &'a [&'a std::ffi::OsStr],
    pub folder: &'a Path,
    pub env: &'a [(&'a str, &'a Path)],
    pub limit: Duration,
    /// How much of each output is kept: this much of its start and of its end.
    pub keep: usize,
    /// How much of each output is kept from its start on as well, for a file.
    pub whole: usize,
    /// How much lower than the program its priority is; 0 for the same.
    pub nice: i32,
}

pub(super) enum End {
    Code(i32),
    Signal(i32),
    TimedOut,
    Stopped,
}

/// What a program wrote to one of its outputs.
#[derive(Default)]
pub(super) struct Printed {
    /// Its start and its end, with "[...]" between when something was left out.
    pub shown: Vec<u8>,
    /// How many bytes it was, and how many of them `shown` leaves out.
    pub bytes: u64,
    pub left_out: u64,
    /// Its first `Run::whole` bytes.
    pub whole: Vec<u8>,
}

pub(super) struct Ran {
    pub end: End,
    pub output: Printed,
    pub errors: Printed,
}

/// A folder of Sandy's own in the temporary directory. No script can reach it.
pub(super) fn private_folder(name: &str) -> io::Result<PathBuf> {
    let folder = std::env::temp_dir().join(name);
    let _ = DirBuilder::new().mode(0o700).create(&folder);
    let found = fs::symlink_metadata(&folder)?;
    if !found.is_dir() || found.uid() != nix::unistd::geteuid().as_raw() {
        return Err(io::Error::other("Sandy's own folder is not safe to use"));
    }
    folder.canonicalize()
}

/// A file that only the processes of this folder's sandbox may read. The same
/// folder gives the same mark, so leftovers of a killed program are found again.
/// It and its twin must exist, or the question about them means nothing.
pub(super) fn mark(folder: &Path) -> io::Result<PathBuf> {
    let digest = Sha256::digest(folder.as_os_str().as_encoded_bytes());
    let hex: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    let mark = private_folder("sandy-marks")?.join(hex);
    fs::write(&mark, "")?;
    fs::write(twin(&mark), "")?;
    Ok(mark)
}

fn twin(mark: &Path) -> PathBuf {
    mark.with_extension("not")
}

fn may_read(pid: libc::pid_t, path: &CString) -> bool {
    // SAFETY: both strings are NUL terminated and outlive the call.
    unsafe {
        sandbox_check(
            pid,
            c"file-read-data".as_ptr(),
            FILTER_PATH | NO_REPORT,
            path.as_ptr(),
        ) == 0
    }
}

/// Every running process, the newest ones first.
fn running() -> Vec<libc::pid_t> {
    let mut pids = vec![0 as libc::pid_t; 16_384];
    let bytes = c_int::try_from(std::mem::size_of_val(pids.as_slice())).unwrap_or(c_int::MAX);
    // SAFETY: the buffer is writable and `bytes` is its size.
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    pids.truncate(usize::try_from(count).unwrap_or(0));
    pids.retain(|&pid| pid > 1);
    pids
}

/// Ends everything that runs under this mark, also what left its process group
/// or started a session of its own: the sandbox stays with every descendant.
/// False when something still runs after all that.
pub(super) fn sweep(mark: &Path) -> bool {
    let name = |path: &Path| CString::new(path.as_os_str().as_encoded_bytes());
    let (Ok(ours), Ok(other)) = (name(mark), name(&twin(mark))) else {
        return false;
    };
    let started = Instant::now();
    // Looked at once: what runs under no mark of ours is not asked about again,
    // so that a round is quick enough to catch a copy that just started.
    let (mut others, mut stopped) = (HashSet::new(), HashSet::new());
    // Full looks in a row that found nothing. One proves nothing: a copy can end
    // after it was listed while the one it started is not listed yet.
    let mut empty = 0;
    loop {
        let (mut new, everyone) = (false, others.is_empty());
        for pid in running() {
            if others.contains(&pid) || stopped.contains(&pid) {
                continue;
            }
            // A process without a sandbox may read both files, so it never
            // matches. The twin is asked about first: a process can get a sandbox
            // between the two questions and never loses it, so this order cannot
            // take one that is just being confined for one of ours.
            if !may_read(pid, &other) && may_read(pid, &ours) {
                // Stopped at once, so that it starts nothing meanwhile.
                let _ = kill(Pid::from_raw(pid), Signal::SIGSTOP);
                stopped.insert(pid);
                new = true;
            } else {
                others.insert(pid);
            }
        }
        let late = started.elapsed() > Duration::from_secs(5);
        if new && !late {
            continue;
        }
        // Nothing is left that is not stopped, so all of them can go.
        for &pid in &stopped {
            let _ = kill(Pid::from_raw(pid), Signal::SIGKILL);
        }
        if late {
            return false;
        }
        empty = if everyone && stopped.is_empty() {
            empty + 1
        } else {
            0
        };
        if empty == 3 {
            return true;
        }
        // The last word is said after a look at every process.
        others.clear();
        stopped.clear();
        thread::sleep(Duration::from_millis(5));
    }
}

fn capture(
    mut from: impl Read + Send + 'static,
    keep: usize,
    most: usize,
) -> mpsc::Receiver<Printed> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let (mut head, mut tail, mut cut) = (Vec::new(), Vec::new(), false);
        let (mut bytes, mut whole) = (0, Vec::new());
        let mut piece = [0; 65_536];
        while let Ok(n @ 1..) = from.read(&mut piece) {
            bytes += n as u64;
            whole.extend_from_slice(&piece[..n.min(most - whole.len())]);
            let first = n.min(keep - head.len());
            head.extend_from_slice(&piece[..first]);
            tail.extend_from_slice(&piece[first..n]);
            if tail.len() > keep {
                cut = true;
                tail.drain(..tail.len() - keep);
            }
        }
        let left_out = bytes - (head.len() + tail.len()) as u64;
        if cut {
            head.extend_from_slice(b"\n[...]\n");
        }
        head.append(&mut tail);
        let _ = send.send(Printed {
            shown: head,
            bytes,
            left_out,
            whole,
        });
    });
    receive
}

pub(super) fn run(job: Run, stop: &dyn Cancellation) -> io::Result<Ran> {
    let mut command = Command::new("/usr/bin/sandbox-exec");
    for (name, value) in job.params {
        let mut pair = std::ffi::OsString::from(format!("{name}="));
        pair.push(value);
        command.arg("-D").arg(pair);
    }
    command
        .arg("-p")
        .arg(job.profile)
        .args(job.command)
        .current_dir(job.folder)
        .env_clear()
        .envs(job.env.iter().copied())
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "en_US.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = command.spawn()?;
    let group = Pid::from_raw(child.id() as i32);
    if job.nice != 0 {
        // SAFETY: changes the priority of the child just started, nothing else.
        unsafe { libc::setpriority(libc::PRIO_PROCESS, child.id(), job.nice) };
    }
    let output = child.stdout.take().map(|o| capture(o, job.keep, job.whole));
    let errors = child.stderr.take().map(|o| capture(o, job.keep, job.whole));
    let started = Instant::now();
    let end = loop {
        if let Some(status) = child.try_wait()? {
            break match status.signal() {
                Some(signal) => End::Signal(signal),
                None => End::Code(status.code().unwrap_or(-1)),
            };
        }
        if stop.cancelled() {
            break End::Stopped;
        }
        if started.elapsed() >= job.limit {
            break End::TimedOut;
        }
        thread::sleep(Duration::from_millis(15));
    };
    let _ = killpg(group, Signal::SIGKILL);
    let _ = child.wait();
    if let Some((_, mark)) = job.params.iter().find(|(name, _)| *name == "MARK")
        && !sweep(mark)
    {
        return Err(io::Error::other("a program it started could not be ended"));
    }
    let read = |from: Option<mpsc::Receiver<Printed>>| {
        from.and_then(|r| r.recv_timeout(Duration::from_secs(5)).ok())
            .unwrap_or_default()
    };
    Ok(Ran {
        end,
        output: read(output),
        errors: read(errors),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    // Fault: a script of one job ends while the reader of another starts. The
    // search for leftovers took the starting reader for one and killed it, so
    // that a PDF could not be read, without a word why.
    #[test]
    fn ending_leftovers_spares_a_program_that_is_just_being_confined() {
        let folder = tempfile::tempdir().unwrap();
        let mark = mark(folder.path()).unwrap();
        let marks = mark.parent().unwrap();
        let profile =
            format!("(version 1)(allow default)(deny file-read-data (subpath {marks:?}))");
        let done = AtomicBool::new(false);
        let killed = thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::SeqCst) {
                    sweep(&mark);
                }
            });
            let starting: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        (0..1000)
                            .filter(|_| {
                                let status = Command::new("/usr/bin/sandbox-exec")
                                    .args(["-p", &profile, "/usr/bin/true"])
                                    .status()
                                    .unwrap();
                                !status.success()
                            })
                            .count()
                    })
                })
                .collect();
            let killed: usize = starting.into_iter().map(|t| t.join().unwrap()).sum();
            done.store(true, Ordering::SeqCst);
            killed
        });
        assert_eq!(killed, 0, "of 8000");
    }
}
