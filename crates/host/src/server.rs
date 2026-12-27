use crate::agent;
use crate::brains::{Connect, Connection};
use crate::frames::{Frame, Input};
use crate::tools::Toolbox;
use crate::workspace::{Workspace, open_workspace_with_brain};
use nix::sys::signal::{Signal, kill};
use nix::unistd::{Pid, Uid};
use sandy_core::ports::{Clock, UnixMillis};
use sandy_core::protocol::{PROTOCOL, RefusalCode, Reply};
use sandy_core::protocol_chat::BrainState;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self};
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
        )
    }
}

pub enum Outcome {
    Stopped,
    AlreadyRunning(PathBuf),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Desktop,
    HeadlessTrial,
}

fn matching_uid(peer: u32, owner: u32) -> bool {
    peer == owner
}
#[cfg(target_os = "macos")]
fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    nix::unistd::getpeereid(stream)
        .map(|(uid, _)| uid.as_raw())
        .map_err(io::Error::other)
}
#[cfg(target_os = "linux")]
fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    nix::sys::socket::getsockopt(stream, nix::sys::socket::sockopt::PeerCredentials)
        .map(|cred| cred.uid())
        .map_err(io::Error::other)
}
fn default_runtime() -> PathBuf {
    #[cfg(target_os = "linux")]
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join("sandy");
    }
    std::env::temp_dir().join(format!("sandy-{}", Uid::current().as_raw()))
}
/// Where the host of this workspace listens, in a directory only this user can enter.
fn socket_path(workspace: &Path, runtime: &Path) -> io::Result<PathBuf> {
    match fs::DirBuilder::new().mode(0o700).create(runtime) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let meta = fs::symlink_metadata(runtime)?;
    if !meta.is_dir() || meta.uid() != Uid::current().as_raw() || meta.mode() & 0o077 != 0 {
        return Err(io::Error::other(
            "runtime directory must be private and owned by the current user",
        ));
    }
    let meta = fs::metadata(workspace)?;
    let path = runtime.join(format!("{:x}-{:x}.sock", meta.dev(), meta.ino()));
    use std::os::unix::ffi::OsStrExt;
    if path.as_os_str().as_bytes().len() >= 104 {
        return Err(io::Error::other("socket path is too long"));
    }
    Ok(path)
}
/// The same place, cleared of the socket a killed host left there.
fn endpoint(workspace: &Path, runtime: &Path) -> io::Result<PathBuf> {
    let path = socket_path(workspace, runtime)?;
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_socket() && meta.uid() == Uid::current().as_raw() => {
            fs::remove_file(&path)?
        }
        Ok(_) => return Err(io::Error::other("endpoint is not an owned socket")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok(path)
}
use std::os::unix::fs::DirBuilderExt;
struct Endpoint(PathBuf);
impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// How long the program goes on with no app connected and nothing left to do.
const IDLE: Duration = Duration::from_secs(60);

/// Where this program's file lies, and which file that is.
fn own_file() -> io::Result<(PathBuf, u64, u64)> {
    let path = std::env::current_exe()?;
    let meta = fs::metadata(&path)?;
    Ok((path, meta.dev(), meta.ino()))
}

/// Deleted or replaced, as when the app was dragged to the Bin or updated.
fn file_is_gone((path, dev, ino): &(PathBuf, u64, u64)) -> bool {
    !fs::metadata(path).is_ok_and(|meta| (meta.dev(), meta.ino()) == (*dev, *ino))
}

/// Whether work goes on here with nobody there: a sign-in in the browser, or a
/// job. What cannot be read counts as work.
fn busy(workspace: &Workspace) -> bool {
    matches!(workspace.brain().state(), BrainState::SigningIn { .. })
        || matches!(workspace.reviewer.state(), BrainState::SigningIn { .. })
        || workspace.store.goes_on().unwrap_or(true)
        || workspace.store.planned().unwrap_or(true)
}

/// Which program this is, and when it was built. A rebuilt or updated one
/// differs and is later.
fn build() -> io::Result<(String, u64)> {
    let path = std::env::current_exe()?;
    let digest = Sha256::digest(fs::read(&path)?)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let built = fs::metadata(&path)?
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    Ok((digest, built))
}

/// What the holder of the workspace wrote about itself in host.lock.
pub(crate) fn holder(workspace: &Path) -> Value {
    fs::read(workspace.join("host.lock"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Stops the holder of the workspace when it is an older program. The held lock
/// shows that it still runs. An older one never stops a newer one, or two open
/// apps would stop each other's program for ever.
fn stop_older_build(holder: &Value, (digest, built): &(String, u64)) -> bool {
    holder["build"]
        .as_str()
        .is_some_and(|other| other != digest)
        && holder["built"].as_u64().unwrap_or(0) < *built
        && stop(holder)
}

/// Asks the holder of the workspace to end. Only while the lock is held is its
/// process still that program.
pub(crate) fn stop(holder: &Value) -> bool {
    holder["pid"]
        .as_i64()
        .and_then(|pid| i32::try_from(pid).ok())
        // Never 0 or below, which would signal whole groups of processes.
        .filter(|pid| *pid > 1)
        .is_some_and(|pid| kill(Pid::from_raw(pid), Signal::SIGTERM).is_ok())
}

fn listen(path: &Path) -> io::Result<UnixListener> {
    let listener = UnixListener::bind(path)
        .map_err(|e| io::Error::new(e.kind(), format!("cannot bind private socket: {e}")))?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Closes the workspace and waits for the loop, however serving ends.
struct WorkLoop {
    workspace: Arc<Workspace>,
    threads: Vec<thread::JoinHandle<()>>,
    /// The program's own first reading of a picture.
    #[cfg(target_os = "macos")]
    first_reading: Option<thread::JoinHandle<()>>,
}
impl Drop for WorkLoop {
    fn drop(&mut self) {
        self.workspace.close();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        #[cfg(target_os = "macos")]
        if let Some(thread) = self.first_reading.take() {
            let _ = thread.join();
        }
    }
}

pub fn serve(
    workspace_path: &Path,
    runtime_path: Option<&Path>,
    deadline: Duration,
    mode: Mode,
) -> io::Result<Outcome> {
    serve_with_connection(
        workspace_path,
        runtime_path,
        deadline,
        &Connection::open,
        mode,
    )
}

/// Test binaries can supply a loopback connection for either lifetime.
#[doc(hidden)]
pub fn serve_with_connection(
    workspace_path: &Path,
    runtime_path: Option<&Path>,
    deadline: Duration,
    connect: &Connect<'_>,
    mode: Mode,
) -> io::Result<Outcome> {
    let runtime = runtime_path
        .map(Path::to_path_buf)
        .unwrap_or_else(default_runtime);
    let program = own_file()?;
    let desktop_build = match mode {
        Mode::Desktop => Some(build()?),
        Mode::HeadlessTrial => None,
    };
    // Tests wait less.
    let idle = std::env::var("SANDY_IDLE_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(IDLE, Duration::from_millis);
    let open = || open_workspace_with_brain(workspace_path, SystemClock, connect);
    let held = |error: &io::Error| error.kind() == io::ErrorKind::WouldBlock;
    let mut opened = open();
    if opened.as_ref().is_err_and(held)
        && let Some(build) = &desktop_build
        && stop_older_build(&holder(workspace_path), build)
    {
        let until = Instant::now() + Duration::from_secs(10);
        while opened.as_ref().is_err_and(held) && Instant::now() < until {
            thread::sleep(Duration::from_millis(50));
            opened = open();
        }
    }
    let workspace = match opened {
        Ok(workspace) => Arc::new(workspace),
        Err(error) if held(&error) => {
            // The holder knows where it listens. It may not have said yet.
            let path = match holder(workspace_path)["endpoint"].as_str() {
                Some(path) => path.into(),
                None => socket_path(workspace_path, &runtime)?,
            };
            return Ok(Outcome::AlreadyRunning(path));
        }
        Err(error) => return Err(error),
    };
    let path = endpoint(workspace_path, &runtime)?;
    let mut listener = listen(&path)?;
    let _endpoint = Endpoint(path.clone());
    let holder = match desktop_build {
        Some((digest, built)) => {
            json!({"pid": std::process::id(), "build": digest, "built": built, "endpoint": path})
        }
        // Only the supervisor stops this process. Even an older desktop or
        // restore command must not find a PID it can signal to take the lock.
        None => json!({"headlessTrial": true, "endpoint": path}),
    };
    fs::write(workspace_path.join("host.lock"), holder.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&stop))?;
    signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&stop))?;
    // Failure to open a trial phone list must leave the desktop usable.
    #[cfg(feature = "phone-loopback")]
    let _link = crate::link::start(&workspace, workspace_path).ok();
    let endpoint_json = serde_json::to_string(&path)?;
    println!(
        "{{\"status\":\"ready\",\"protocol\":{{\"major\":{},\"minor\":{}}},\"endpoint\":{endpoint_json}}}",
        PROTOCOL.major, PROTOCOL.minor
    );
    io::stdout().flush()?;
    let shared = Arc::new((agent::Hands::default(), Toolbox::new()));
    #[cfg(target_os = "macos")]
    let reading = Arc::clone(&workspace);
    let work = WorkLoop {
        #[cfg(target_os = "macos")]
        first_reading: Some(thread::spawn(move || {
            crate::tools::warm_up(&crate::workspace::Closing(&reading));
        })),
        workspace: Arc::clone(&workspace),
        threads: (0..agent::WORKERS)
            .map(|_| {
                let (workspace, shared) = (Arc::clone(&workspace), Arc::clone(&shared));
                thread::spawn(move || {
                    agent::run(&workspace, workspace.brain(), &shared.1, &shared.0);
                })
            })
            .collect(),
    };
    let active = Arc::new(AtomicUsize::new(0));
    let mut workers = Vec::new();
    let mut used = Instant::now();
    let mut looked = used;
    while !stop.load(Ordering::SeqCst) {
        if work.threads.iter().any(|thread| thread.is_finished()) {
            return Err(io::Error::other("the work loop stopped"));
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if peer_uid(&stream).is_ok_and(|uid| matching_uid(uid, Uid::current().as_raw()))
                    && active.load(Ordering::SeqCst) < 16
                {
                    active.fetch_add(1, Ordering::SeqCst);
                    let (workspace, stop, active) = (
                        Arc::clone(&workspace),
                        Arc::clone(&stop),
                        Arc::clone(&active),
                    );
                    workers.push(thread::spawn(move || {
                        let _ = connection(stream, &workspace, &stop, deadline);
                        active.fetch_sub(1, Ordering::SeqCst);
                    }));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                // Nobody can reach a socket whose file is gone.
                if !path.exists() {
                    let again =
                        socket_path(workspace_path, &runtime).and_then(|path| listen(&path));
                    if let Ok(again) = again {
                        listener = again;
                    }
                }
                thread::sleep(Duration::from_millis(10))
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
        workers.retain(|worker| !worker.is_finished());
        if active.load(Ordering::SeqCst) > 0 {
            used = Instant::now();
        }
        // At once: the reader and the maker went with it, and work done without
        // them would be stored as a failure.
        if file_is_gone(&program) {
            stop.store(true, Ordering::SeqCst);
        }
        if mode == Mode::Desktop && looked.elapsed() >= Duration::from_secs(1) {
            looked = Instant::now();
            #[cfg(feature = "phone-loopback")]
            if workspace
                .phones
                .get()
                .is_some_and(|p| p.busy(workspace.clock.now()))
            {
                used = Instant::now();
            }
            if used.elapsed() >= idle && !busy(&workspace) {
                stop.store(true, Ordering::SeqCst);
            }
        }
    }
    // Before the connections are waited for, so that no job begins meanwhile.
    workspace.close();
    drop(listener);
    for worker in workers {
        let _ = worker.join();
    }
    drop(work);
    drop(_endpoint);
    Ok(Outcome::Stopped)
}
fn refuse(stream: &mut UnixStream) -> io::Result<()> {
    send(stream, &Reply::refused(RefusalCode::InvalidRequest))
}
// Linux resets a peer whose unread bytes are discarded on close, which would lose the refusal.
fn refuse_and_drain(stream: &mut UnixStream) -> io::Result<()> {
    refuse(stream)?;
    let mut buffer = [0; 8192];
    let until = Instant::now() + Duration::from_millis(500);
    while Instant::now() < until && stream.read(&mut buffer)? > 0 {}
    Ok(())
}
fn send(stream: &mut UnixStream, reply: &Reply) -> io::Result<()> {
    // In one write: a long chat piece by piece would take thousands.
    let mut line = serde_json::to_vec(reply)?;
    line.push(b'\n');
    stream.write_all(&line)
}
fn connection(
    mut stream: UnixStream,
    workspace: &Workspace,
    stop: &AtomicBool,
    deadline: Duration,
) -> io::Result<()> {
    // macOS hands the listener's non-blocking mode to accepted sockets, which would spin on idle clients.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_millis(100)))?;
    stream.set_write_timeout(Some(Duration::from_millis(500)))?;
    let mut frame = Frame::default();
    let mut started = None;
    let mut buffer = [0; 8192];
    'connection: while !stop.load(Ordering::SeqCst) {
        if started.is_some_and(|time: Instant| time.elapsed() >= deadline) {
            let _ = refuse(&mut stream);
            break;
        }
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                for byte in &buffer[..read] {
                    match frame.push(*byte) {
                        Input::Pending => {
                            started.get_or_insert_with(Instant::now);
                        }
                        Input::Complete(bytes) => {
                            let reply = match workspace.local_session() {
                                Ok(session) => workspace.submit(&session, &bytes),
                                Err(code) => Reply::refused(code),
                            };
                            if workspace.closed() && matches!(reply, Reply::Refused { .. }) {
                                break 'connection;
                            }
                            send(&mut stream, &reply)?;
                            started = None;
                        }
                        Input::Invalid => {
                            refuse_and_drain(&mut stream)?;
                            break 'connection;
                        }
                    }
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn rejects_peer_with_different_uid() {
        assert!(!super::matching_uid(100, 101));
    }
}
