use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};

#[path = "common/upload.rs"]
mod upload;

#[path = "common/maker.rs"]
mod maker;
#[path = "common/process.rs"]
mod process;

#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

#[test]
fn smoke_reports_an_empty_general_view() {
    let output = Command::new(env!("CARGO_BIN_EXE_sandy-host"))
        .arg("--smoke")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        r#"{"status":"ok","protocol":{"major":1,"minor":0},"channel":"general","counts":{"turns":0}}"#
    );
}

struct Host(Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
const PROGRAM: &str = env!("CARGO_BIN_EXE_sandy-host");
/// What a program that must not serve says and exits with. One that serves
/// anyway is stopped, so that the test fails instead of waiting for ever.
fn refused(command: &mut Command) -> std::process::Output {
    let mut child = Host(command.stdout(Stdio::piped()).spawn().unwrap());
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            std::time::Instant::now() < until,
            "the program kept serving"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let mut stdout = Vec::new();
    child
        .0
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut stdout)
        .unwrap();
    std::process::Output {
        status,
        stdout,
        stderr: Vec::new(),
    }
}

fn serve(program: &str, workspace: &std::path::Path, runtime: &std::path::Path) -> Command {
    let mut command = Command::new(program);
    command
        .args(["serve", "--workspace"])
        .arg(workspace)
        .arg("--runtime-dir")
        .arg(runtime);
    command
}
fn start(workspace: &std::path::Path, runtime: &std::path::Path) -> (Host, String) {
    start_program(PROGRAM, workspace, runtime)
}
fn start_program(
    program: &str,
    workspace: &std::path::Path,
    runtime: &std::path::Path,
) -> (Host, String) {
    start_command(&mut serve(program, workspace, runtime))
}
fn start_command(command: &mut Command) -> (Host, String) {
    let mut child = command.stdout(Stdio::piped()).spawn().unwrap();
    let stdout = child.stdout.take().unwrap();
    let child = Host(child);
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    assert!(!line.is_empty(), "host must serve clients");
    let value: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(value["status"], "ready");
    (child, value["endpoint"].as_str().unwrap().to_owned())
}

// Misuse, U23: an installed host inherits the addresses of a development
// server. Nothing, including the first message, may go to that local proxy.
#[test]
fn smoke_the_program_ignores_inherited_provider_addresses() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let trap = maker::Maker::serve(|_| maker::Reply::Json(503, serde_json::json!({})));
    let (_host, path) = start_command(
        serve(PROGRAM, workspace.path(), runtime.path())
            .env("SANDY_BRAIN_URL", &trap.url)
            .env("SANDY_OPENROUTER_URL", &trap.url),
    );
    let brain = &chat(&path)["brain"];
    assert_eq!(brain["state"], "missing");
    assert!(brain["ways"].get("chatgpt").is_none());
    let control = |command: &str, with: Option<&str>| {
        exchange(
            &path,
            &serde_json::json!({
                "protocol":{"major":1,"minor":0},"operation":"ControlBrain",
                "authorityGeneration":"1","control":command,"with":with,
            }),
        )
    };
    assert_eq!(
        control("sign_in", Some("chatgpt"))["brain"]["state"],
        "missing"
    );
    assert_eq!(control("sign_in", Some("test"))["code"], "invalid_request");
    // Generate the address only. No browser or remote service is opened.
    let address = control("sign_in", Some("openrouter"));
    assert!(
        address["brain"]["address"]
            .as_str()
            .is_some_and(|url| !url.starts_with(&trap.url))
    );
    assert_eq!(control("cancel", None)["brain"]["state"], "missing");
    exchange(&path, &upload::message("one", "Synthetic request", None));
    worked(&path, 1);
    assert_eq!(trap.requests().len(), 0);
}

fn query(socket: &str) -> Value {
    let mut stream = UnixStream::connect(socket).unwrap();
    stream.write_all(b"{\"protocol\":{\"major\":1,\"minor\":0},\"operation\":\"GetChat\",\"channelId\":\"general\"}\n").unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}
#[test]
fn serves_a_second_client_after_the_first_leaves() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = tempfile::tempdir_in("/tmp").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(runtime.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let (_host, socket) = start(workspace.path(), runtime.path());
    assert_eq!(query(&socket)["chat"]["channelId"], "general");
    assert_eq!(query(&socket)["chat"]["channelId"], "general");
}

fn private_runtime() -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    dir
}
fn request(view: &str) -> Vec<u8> {
    format!("{{\"protocol\":{{\"major\":1,\"minor\":0}},\"operation\":\"GetChat\",\"channelId\":\"{view}\"}}\n").into_bytes()
}
fn read_reply(reader: &mut BufReader<UnixStream>) -> Value {
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}
fn terminate(host: &mut Host, signal: &str) {
    assert!(
        Command::new("kill")
            .args([signal, &host.0.id().to_string()])
            .status()
            .unwrap()
            .success()
    );
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        if let Some(status) = host.0.try_wait().unwrap() {
            if matches!(signal, "-TERM" | "-INT") {
                assert!(status.success());
            }
            break;
        }
        assert!(
            std::time::Instant::now() < until,
            "host did not exit in time"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
#[test]
fn reassembles_split_characters_and_joined_frames() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (_host, path) = start(workspace.path(), runtime.path());
    let mut stream = UnixStream::connect(path).unwrap();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    for byte in request("é") {
        stream.write_all(&[byte]).unwrap();
    }
    // A channel id is ASCII, so the name is refused. The next replies show that
    // the split frame was read whole and the connection lives.
    assert_eq!(read_reply(&mut reader)["code"], "invalid_request");
    stream
        .write_all(&[request("general"), request("general")].concat())
        .unwrap();
    assert_eq!(read_reply(&mut reader)["chat"]["channelId"], "general");
    assert_eq!(read_reply(&mut reader)["chat"]["channelId"], "general");
}
#[test]
fn refuses_bad_frames_without_harming_other_clients() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (_host, path) = start(workspace.path(), runtime.path());
    let mut stream = UnixStream::connect(&path).unwrap();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    stream.write_all(b"{bad}\n").unwrap();
    assert_eq!(read_reply(&mut reader)["code"], "invalid_request");
    stream.write_all(&request("general")).unwrap();
    assert_eq!(read_reply(&mut reader)["chat"]["channelId"], "general");
    for data in [
        vec![255, b'\n'],
        vec![b'a'; 65537],
        vec![b'a'; 300_000],
        vec![b'{'],
    ] {
        let mut client = UnixStream::connect(&path).unwrap();
        client
            .set_read_timeout(Some(std::time::Duration::from_secs(7)))
            .unwrap();
        client.write_all(&data).unwrap();
        let mut reader = BufReader::new(client);
        assert_eq!(read_reply(&mut reader)["code"], "invalid_request");
        let mut line = String::new();
        assert_eq!(reader.read_line(&mut line).unwrap(), 0);
        assert_eq!(query(&path)["chat"]["channelId"], "general");
    }
}
#[test]
fn a_second_host_cannot_take_the_workspace() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start(workspace.path(), runtime.path());
    let output = refused(&mut serve(PROGRAM, workspace.path(), runtime.path()));
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(query(&path)["chat"]["channelId"], "general");
    terminate(&mut host, "-KILL");
    assert!(std::path::Path::new(&path).exists());
    let (_next, path2) = start(workspace.path(), runtime.path());
    assert_eq!(path, path2);
    assert_eq!(query(&path2)["chat"]["channelId"], "general");
}
#[test]
fn stops_cleanly_and_reopens() {
    let workspace = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start(workspace.path(), runtime.path());
    let (_other_host, other_path) = start(other.path(), runtime.path());
    assert_ne!(path, other_path);
    let _idle = UnixStream::connect(&path).unwrap();
    terminate(&mut host, "-TERM");
    assert!(!std::path::Path::new(&path).exists());
    assert_eq!(query(&other_path)["chat"]["channelId"], "general");
    let (_next, path) = start(workspace.path(), runtime.path());
    assert_eq!(query(&path)["chat"]["channelId"], "general");
}
#[test]
fn keeps_the_endpoint_private() {
    use std::os::unix::fs::PermissionsExt;
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (host, path) = start(workspace.path(), runtime.path());
    assert_eq!(
        std::fs::metadata(runtime.path())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    if let Ok(output) = Command::new("lsof")
        .args(["-nP", "-a", "-p", &host.0.id().to_string(), "-i"])
        .output()
    {
        assert!(output.stdout.is_empty(), "host has a network listener");
    }
    let public = tempfile::tempdir_in("/tmp").unwrap();
    std::fs::set_permissions(public.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    let other = tempfile::tempdir().unwrap();
    let output = refused(&mut serve(PROGRAM, other.path(), public.path()));
    assert!(!output.status.success());
}

#[test]
fn keeps_committed_work_across_a_killed_host() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start(workspace.path(), runtime.path());
    let send = |path: &str, value: &Value| {
        let mut stream = UnixStream::connect(path).unwrap();
        serde_json::to_writer(&mut stream, value).unwrap();
        stream.write_all(b"\n").unwrap();
        read_reply(&mut BufReader::new(stream))
    };
    let request = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"SubmitMessage","commandId":"socket-command","authorityGeneration":"1","channelId":"general","clientMessageId":"socket-message","draft":{"draftId":"draft","revision":"1"},"parts":[{"kind":"text","text":"persist me","marks":[]}]});
    let first = send(&path, &request);
    assert_eq!(first["status"], "ok");
    terminate(&mut host, "-KILL");
    let (_host, path) = start(workspace.path(), runtime.path());
    let receipt = send(
        &path,
        &serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":"socket-command"}),
    );
    assert_eq!(receipt, first);
    assert_eq!(send(&path, &request), first);
    let view = send(
        &path,
        &serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"}),
    );
    assert_eq!(view["chat"]["turns"].as_array().unwrap().len(), 1);
    assert_eq!(view["chat"]["turns"][0]["parts"], request["parts"]);
}

const BAKERY: &[u8] = b"product,price (Rp)\nbanana bread,45000\n";

fn exchange(socket: &str, value: &Value) -> Value {
    let mut stream = UnixStream::connect(socket).unwrap();
    serde_json::to_writer(&mut stream, value).unwrap();
    stream.write_all(b"\n").unwrap();
    read_reply(&mut BufReader::new(stream))
}
fn put(socket: &str, item: &str, bytes: &[u8], offset: usize, end: usize) -> Value {
    exchange(socket, &upload::put(item, bytes, offset, end))
}
fn chat(socket: &str) -> Value {
    query(socket)["chat"].clone()
}

/// Waits until the loop has said that it needs a brain for this many jobs.
fn worked(socket: &str, jobs: usize) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let chat = chat(socket);
        let turns = chat["turns"].as_array().unwrap();
        let done = turns
            .iter()
            .filter(|turn| turn["work"]["trouble"]["code"] == "needs_brain")
            .count();
        if done == jobs {
            break;
        }
        assert!(std::time::Instant::now() < until, "{chat}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

// Fault: the program is told to end while it works, or while it has nothing to do.
#[test]
fn stops_in_time_while_work_is_waiting_or_running() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start(workspace.path(), runtime.path());
    exchange(&path, &upload::message("one", "Hello", None));
    exchange(&path, &upload::message("two", "Again", None));
    terminate(&mut host, "-TERM");
    assert!(!std::path::Path::new(&path).exists());
    let (mut host, path) = start(workspace.path(), runtime.path());
    worked(&path, 2);
    std::thread::sleep(std::time::Duration::from_millis(500));
    terminate(&mut host, "-TERM");
    assert!(!std::path::Path::new(&path).exists());
}

// Use: a person opens Sandy a second time while it runs.
#[test]
fn already_running_names_the_endpoint() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (_host, path) = start(workspace.path(), runtime.path());
    let output = refused(&mut serve(PROGRAM, workspace.path(), runtime.path()));
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        format!(r#"{{"status":"already_running","endpoint":"{path}"}}"#)
    );
    assert_eq!(query(&path)["chat"]["channelId"], "general");
}

/// A copy that differs from the built program, as a newer version would. It is
/// written by another process, so Linux does not find it still open when run.
fn another_build(directory: &std::path::Path, mark: &str) -> String {
    copy_program(PROGRAM.as_ref(), directory, mark)
}
fn copy_program(program: &std::path::Path, directory: &std::path::Path, mark: &str) -> String {
    let path = directory.join(mark);
    let script = r#"cp "$1" "$2" && printf %s "$3" >> "$2""#;
    let status = Command::new("sh")
        .args(["-c", script, "sh"])
        .arg(program)
        .arg(&path)
        .arg(mark)
        .status()
        .unwrap();
    assert!(status.success());
    path.into_os_string().into_string().unwrap()
}

// Use: a person opens a newer Sandy while the older one still runs.
#[test]
fn a_newer_program_takes_over_the_workspace() {
    let programs = tempfile::tempdir().unwrap();
    let old = another_build(programs.path(), "old");
    let new = another_build(programs.path(), "new");
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start_program(&old, workspace.path(), runtime.path());
    let sent = exchange(&path, &upload::message("one", "Hello", None));
    assert_eq!(sent["status"], "ok", "{sent}");
    let (_next, path) = start_program(&new, workspace.path(), runtime.path());
    assert!(host.0.wait().unwrap().success(), "the older host stops");
    worked(&path, 1);
    let same = refused(&mut serve(&new, workspace.path(), runtime.path()));
    assert_eq!(
        same.status.code(),
        Some(3),
        "the same build is not replaced"
    );
}

// Fault: two windows of different builds are open on one workspace.
#[test]
fn an_older_program_does_not_take_over() {
    let programs = tempfile::tempdir().unwrap();
    let old = another_build(programs.path(), "old");
    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(86_400))
        .unwrap();
    let new = another_build(programs.path(), "new");
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start_program(&new, workspace.path(), runtime.path());
    let output = refused(&mut serve(&old, workspace.path(), runtime.path()));
    assert_eq!(output.status.code(), Some(3));
    assert!(host.0.try_wait().unwrap().is_none(), "the newer host stays");
    assert_eq!(query(&path)["chat"]["channelId"], "general");
}

// Fault: the app is opened again from a shell with another temporary directory.
#[test]
fn already_running_names_the_socket_the_holder_listens_on() {
    let workspace = tempfile::tempdir().unwrap();
    let (first, second) = (private_runtime(), private_runtime());
    let (_host, path) = start(workspace.path(), first.path());
    let output = refused(&mut serve(PROGRAM, workspace.path(), second.path()));
    let line: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(line["endpoint"], path.as_str());
}

// Fault: the socket file is removed while the program goes on.
#[test]
fn a_removed_socket_comes_back() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (_host, path) = start(workspace.path(), runtime.path());
    std::fs::remove_file(&path).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while UnixStream::connect(&path).is_err() {
        assert!(std::time::Instant::now() < until, "nobody listens");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(query(&path)["chat"]["channelId"], "general");
}

// Misuse: another user of a shared folder names a process of this person in
// host.lock and holds the lock, so that Sandy would stop it.
#[test]
fn a_workspace_others_can_write_is_refused_before_anything_is_stopped() {
    use std::os::unix::fs::PermissionsExt;
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let mut bystander = Host(Command::new("sleep").arg("60").spawn().unwrap());
    let lock = workspace.path().join("host.lock");
    let named = serde_json::json!({"pid": bystander.0.id(), "build": "x"});
    std::fs::write(&lock, named.to_string()).unwrap();
    let held = std::fs::File::options().write(true).open(&lock).unwrap();
    held.try_lock().unwrap();
    let open_to_all = |path: &std::path::Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap()
    };
    for (folder, file) in [(0o777, 0o600), (0o700, 0o666)] {
        open_to_all(workspace.path(), folder);
        open_to_all(&lock, file);
        let output = refused(&mut serve(PROGRAM, workspace.path(), runtime.path()));
        assert_eq!(output.status.code(), Some(1), "{folder:o} {file:o}");
        assert!(bystander.0.try_wait().unwrap().is_none(), "left alone");
    }
}

// Fault: whatever read the program's output is gone, and it goes on working.
#[test]
fn the_host_survives_a_closed_reader() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let mut child = serve(PROGRAM, workspace.path(), runtime.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    drop(child.stderr.take());
    let mut host = Host(child);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    drop(reader);
    let ready: Value = serde_json::from_str(&line).unwrap();
    let path = ready["endpoint"].as_str().unwrap().to_owned();
    put(&path, "bakery", BAKERY, 0, BAKERY.len());
    exchange(&path, &upload::message("one", "Hello", None));
    worked(&path, 1);
    assert!(host.0.try_wait().unwrap().is_none());
}

/// Waits until the program ends by itself, and says that it ended well.
fn ended(host: &mut Host) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Some(status) = host.0.try_wait().unwrap() {
            assert!(status.success());
            return;
        }
        assert!(std::time::Instant::now() < until, "the program went on");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn answer() -> maker::Reply {
    let item = serde_json::json!({"type":"message","role":"assistant",
        "content":[{"type":"output_text","text":"Banana bread costs Rp45000."}]});
    maker::Reply::Events(maker::events(&[item], 1, 1))
}

/// Starts a program that asks the pretend AI, and after `idle` with nobody there
/// ends.
fn start_asking(
    program: &std::path::Path,
    workspace: &std::path::Path,
    runtime: &std::path::Path,
    ai: &maker::Maker,
    idle: &str,
) -> (Host, String) {
    let (child, socket) = process::start(
        Command::new(program).env("SANDY_IDLE_MS", idle),
        workspace,
        runtime,
        sandy_host::brains::Simulation::Local,
        &ai.url,
    );
    (Host(child), socket)
}

fn asked(ai: &maker::Maker, times: usize) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while ai.requests().len() < times {
        assert!(std::time::Instant::now() < until, "the AI was not asked");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn finished(socket: &str) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while chat(socket)["turns"][0]["work"]["state"] != "finished" {
        assert!(std::time::Instant::now() < until, "{}", chat(socket));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

// Fault: the app is dragged to the Bin, or replaced, while a job runs.
#[test]
fn a_program_whose_file_is_removed_ends_and_the_job_goes_on_later() {
    let programs = tempfile::tempdir().unwrap();
    let program = copy_program(
        &std::env::current_exe().unwrap(),
        programs.path(),
        "installed",
    );
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (left, gone) = std::sync::mpsc::channel();
    let first = std::sync::atomic::AtomicBool::new(true);
    let ai = maker::Maker::serve(move |_| {
        if first.swap(false, std::sync::atomic::Ordering::SeqCst) {
            maker::Reply::Hold(Vec::new(), left.clone())
        } else {
            answer()
        }
    });
    let (mut host, path) = start_asking(
        program.as_ref(),
        workspace.path(),
        runtime.path(),
        &ai,
        "600000",
    );
    exchange(&path, &upload::message("one", "Hello", None));
    asked(&ai, 1);
    std::fs::remove_file(&program).unwrap();
    ended(&mut host);
    gone.recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    assert_eq!(ai.requests().len(), 1, "nothing more is asked");
    let (_next, path) = start_asking(
        &std::env::current_exe().unwrap(),
        workspace.path(),
        runtime.path(),
        &ai,
        "600000",
    );
    finished(&path);
    assert_eq!(ai.requests().len(), 2);
}

// Fault: the same. The reader and the maker go with the app, so work done in the
// meantime would be stored as a failure.
#[test]
fn a_program_whose_file_is_removed_ends_at_once() {
    let programs = tempfile::tempdir().unwrap();
    let program = copy_program(
        &std::env::current_exe().unwrap(),
        programs.path(),
        "installed",
    );
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let ai = maker::Maker::serve(|_| answer());
    let (mut host, _path) = start_asking(
        program.as_ref(),
        workspace.path(),
        runtime.path(),
        &ai,
        "600000",
    );
    // Just past a second, so that a look made once a second is a long way off.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let removed = std::time::Instant::now();
    std::fs::remove_file(&program).unwrap();
    ended(&mut host);
    let took = removed.elapsed();
    // Looked for once a second it takes about 950 ms. A busy computer has
    // taken more than 500 ms for the look at once.
    assert!(took < std::time::Duration::from_millis(800), "{took:?}");
}

// Fault: from the third look on 27 December 2026. What was sent while Sandy was
// being replaced was said to be not accepted, and did not go by itself any more.
#[test]
fn an_ending_program_refuses_nothing() {
    for replace in [true, false] {
        let programs = tempfile::tempdir().unwrap();
        let program = another_build(programs.path(), "installed");
        let workspace = tempfile::tempdir().unwrap();
        let runtime = private_runtime();
        let (mut host, path) = start_program(&program, workspace.path(), runtime.path());
        let senders: Vec<_> = (0..8)
            .map(|_| {
                let mut stream = UnixStream::connect(&path).unwrap();
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                stream.write_all(&request("general")).unwrap();
                assert_eq!(read_reply(&mut reader)["chat"]["channelId"], "general");
                std::thread::spawn(move || {
                    while stream.write_all(&request("general")).is_ok() {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 {
                            break;
                        }
                        let reply: Value = serde_json::from_str(&line).unwrap();
                        assert_eq!(reply["chat"]["channelId"], "general", "{reply}");
                    }
                })
            })
            .collect();
        if replace {
            let replacement = another_build(programs.path(), "replacement");
            std::fs::rename(replacement, &program).unwrap();
        } else {
            assert!(
                Command::new("kill")
                    .args(["-TERM", &host.0.id().to_string()])
                    .status()
                    .unwrap()
                    .success()
            );
        }
        ended(&mut host);
        for sender in senders {
            sender.join().unwrap();
        }
    }
}

// Use, U28 / Fault, U29: a private service can receive work after a quiet
// interval. Its receipt and result survive both a clean stop and a crash.
#[test]
fn headless_trial_keeps_the_file_and_receipt_across_restarts() {
    use std::os::unix::fs::PermissionsExt;
    let workspace = tempfile::tempdir().unwrap();
    let desktop = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let ai = maker::Maker::start([
        prepared::call(
            "write",
            "write_file",
            serde_json::json!({"name":"fruit.txt","text":"Pear"}),
        ),
        prepared::say("Here."),
    ]);
    let mut trial = serve(PROGRAM, workspace.path(), runtime.path());
    trial
        .arg("--headless-trial")
        .env("SANDY_IDLE_MS", "100")
        .env("SANDY_BRAIN_URL", &ai.url);
    // Only the test host can use a loopback model. Restart with the shipped
    // binary to check recovery and the inherited address independently.
    let (child, path) = process::start_as(
        Command::new(std::env::current_exe().unwrap()).env("SANDY_IDLE_MS", "100"),
        workspace.path(),
        runtime.path(),
        sandy_host::brains::Simulation::Local,
        &ai.url,
        sandy_host::server::Mode::HeadlessTrial,
    );
    let mut service = Host(child);
    let (mut app, other) =
        start_command(serve(PROGRAM, desktop.path(), runtime.path()).env("SANDY_IDLE_MS", "100"));
    ended(&mut app);
    assert!(!std::path::Path::new(&other).exists());
    assert!(service.0.try_wait().unwrap().is_none());
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let message = upload::message("fruit", "Put Pear in a text file.", None);
    let receipt = exchange(&path, &message);
    assert_eq!(receipt["status"], "ok");
    finished(&path);
    let file = chat(&path)["turns"][0]["reply"]["files"][0]["fileId"].clone();
    let read = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ReadFile","fileId":file,"offset":0,"length":256});
    let proof = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":"fruit"});
    for signal in ["-TERM", "-KILL"] {
        let _reader = UnixStream::connect(&path).unwrap();
        terminate(&mut service, signal);
        assert_eq!(std::path::Path::new(&path).exists(), signal == "-KILL");
        let (next, reopened) = start_command(&mut trial);
        service = next;
        assert_eq!(reopened, path);
        assert_eq!(chat(&path)["brain"]["state"], "missing");
        assert_eq!(exchange(&path, &proof), receipt);
        assert_eq!(exchange(&path, &message), receipt);
        assert_eq!(chat(&path)["turns"].as_array().unwrap().len(), 1);
        assert_eq!(exchange(&path, &read)["data"], upload::base64(b"Pear"));
    }
    // Misuse, U23: even after the idle interval, a new request must not
    // use the inherited address. Only the original file is replayable.
    let (mut app, _) =
        start_command(serve(PROGRAM, desktop.path(), runtime.path()).env("SANDY_IDLE_MS", "100"));
    ended(&mut app);
    assert!(service.0.try_wait().unwrap().is_none());
    let next = upload::message("other", "Start a new request.", None);
    assert_eq!(exchange(&path, &next)["status"], "ok");
    worked(&path, 1);
    terminate(&mut service, "-INT");
    assert!(!std::path::Path::new(&path).exists());
    assert_eq!(ai.requests().len(), 2);
}

// Misuse, U26: a duplicate service, even a newer one, cannot take control.
#[test]
fn headless_trial_never_takes_over_or_loses_ownership_to_a_new_build() {
    let programs = tempfile::tempdir().unwrap();
    let old = another_build(programs.path(), "old");
    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(86_400))
        .unwrap();
    let new = another_build(programs.path(), "new");
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let other = private_runtime();
    let command = |program: &str| serve(program, workspace.path(), other.path());
    let check = |candidate: &mut Command, path: &str| {
        let output = refused(candidate);
        assert_eq!(output.status.code(), Some(3));
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(response["status"], "already_running");
        assert_eq!(response["endpoint"], path);
        assert_eq!(query(path)["chat"]["channelId"], "general");
    };
    let (mut app, path) = start_program(&old, workspace.path(), runtime.path());
    check(command(&new).arg("--headless-trial"), &path);
    terminate(&mut app, "-TERM");
    let (mut service, path) =
        start_command(serve(&old, workspace.path(), runtime.path()).arg("--headless-trial"));
    check(command(&old).arg("--headless-trial"), &path);
    check(command(&new).arg("--headless-trial"), &path);
    check(&mut command(&new), &path);
    terminate(&mut service, "-TERM");
}

// Use: a person quits the app and nothing is left to do.
#[test]
fn ends_when_the_app_is_closed_and_nothing_is_left_to_do() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let ai = maker::Maker::serve(|_| answer());
    let (mut host, path) = start_asking(
        &std::env::current_exe().unwrap(),
        workspace.path(),
        runtime.path(),
        &ai,
        "300",
    );
    let app = UnixStream::connect(&path).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2500));
    assert!(host.0.try_wait().unwrap().is_none(), "the app is open");
    drop(app);
    ended(&mut host);
    assert!(!std::path::Path::new(&path).exists());
}

// Use: a person quits the app while Sandy still works for them.
#[test]
fn finishes_the_job_before_it_ends_with_the_app_closed() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let ai = maker::Maker::serve(|_| {
        let maker::Reply::Events(events) = answer() else {
            unreachable!()
        };
        maker::Reply::Paced(events, std::time::Duration::from_millis(1500))
    });
    let (mut host, path) = start_asking(
        &std::env::current_exe().unwrap(),
        workspace.path(),
        runtime.path(),
        &ai,
        "300",
    );
    exchange(&path, &upload::message("one", "Hello", None));
    asked(&ai, 1);
    std::thread::sleep(std::time::Duration::from_millis(2000));
    assert!(host.0.try_wait().unwrap().is_none(), "the job still runs");
    ended(&mut host);
    let (_next, path) = start(workspace.path(), runtime.path());
    assert_eq!(chat(&path)["turns"][0]["work"]["state"], "finished");
}

// Fault: restore stops a connected host, and the next host opens the restored chat.
#[test]
fn restore_stops_connected_host_and_next_host_opens_chat() {
    use sandy_core::ports::{Clock, UnixMillis};
    struct ClockNow;
    impl Clock for ClockNow {
        fn now(&self) -> UnixMillis {
            UnixMillis(1)
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    drop(sandy_host::workspace::open_workspace(&source, ClockNow).unwrap());
    let db = rusqlite::Connection::open(source.join("state/workspace.db")).unwrap();
    db.execute("INSERT INTO messages(id,workspace_id,channel_id,actor,client_message_id,fingerprint,parts,created) SELECT 'm',id,'general','a','m','f','[{\"kind\":\"text\",\"text\":\"restored\",\"marks\":[]}]',1 FROM workspace", []).unwrap();
    drop(db);
    let archive = tmp.path().join("backup");
    let output = Command::new(PROGRAM)
        .arg("backup")
        .arg("--workspace")
        .arg(&source)
        .arg("--to")
        .arg(&archive)
        .output()
        .unwrap();
    assert!(output.status.success());
    let destination = tmp.path().join("destination");
    let runtime = tmp.path().join("runtime");
    let (mut host, endpoint) = start(&destination, &runtime);
    let _connected = UnixStream::connect(endpoint).unwrap();
    let output = Command::new(PROGRAM)
        .arg("restore")
        .arg("--workspace")
        .arg(&destination)
        .arg("--from")
        .arg(&archive)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(host.0.wait().unwrap().success());
    let (_new_host, endpoint) = start(&destination, &runtime);
    let result = query(&endpoint);
    assert_eq!(result["chat"]["turns"][0]["parts"][0]["text"], "restored");
}

// Fault, U28: closing the app must not stop an active schedule.
#[test]
fn an_active_schedule_keeps_the_program_running() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let ai = maker::Maker::serve(|_| answer());
    let (mut host, path) = start_asking(
        &std::env::current_exe().unwrap(),
        workspace.path(),
        runtime.path(),
        &ai,
        "300",
    );
    let app = UnixStream::connect(&path).unwrap();
    let db = rusqlite::Connection::open(workspace.path().join("state/workspace.db")).unwrap();
    db.execute("INSERT INTO schedules(id,channel_id,message_id,actor,text,at,days,turned_on,next) VALUES('sch_test','general','msg_test','owner','Teach me a word.','07:00','daily',1,'9999-12-31T07:00')", []).unwrap();
    drop(db);
    drop(app);
    std::thread::sleep(std::time::Duration::from_millis(2500));
    assert!(host.0.try_wait().unwrap().is_none());
    let reply = exchange(
        &path,
        &serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ControlSchedule","authorityGeneration":"1","scheduleId":"sch_test","control":"off"}),
    );
    assert_eq!(reply["status"], "ok");
    ended(&mut host);
}
