use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};

#[path = "common/upload.rs"]
mod upload;

#[test]
fn smoke_reports_an_empty_general_view() {
    let output = Command::new(env!("CARGO_BIN_EXE_sandy-host"))
        .arg("--smoke")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        r#"{"status":"ok","protocol":{"major":1,"minor":0},"view":"general","counts":{"results":0,"questions":0,"work":0}}"#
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
    let mut child = serve(program, workspace, runtime)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let child = Host(child);
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    assert!(!line.is_empty(), "host must serve clients");
    let value: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(value["status"], "ready");
    (child, value["endpoint"].as_str().unwrap().to_owned())
}
fn query(socket: &str) -> Value {
    let mut stream = UnixStream::connect(socket).unwrap();
    stream.write_all(b"{\"protocol\":{\"major\":1,\"minor\":0},\"operation\":\"GetOverview\",\"viewRef\":\"general\"}\n").unwrap();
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
    assert_eq!(query(&socket)["view"]["viewRef"], "general");
    assert_eq!(query(&socket)["view"]["viewRef"], "general");
}

fn private_runtime() -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    dir
}
fn request(view: &str) -> Vec<u8> {
    format!("{{\"protocol\":{{\"major\":1,\"minor\":0}},\"operation\":\"GetOverview\",\"viewRef\":\"{view}\"}}\n").into_bytes()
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
            if signal == "-TERM" {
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
    assert_eq!(read_reply(&mut reader)["code"], "unavailable");
    stream
        .write_all(&[request("general"), request("general")].concat())
        .unwrap();
    assert_eq!(read_reply(&mut reader)["view"]["viewRef"], "general");
    assert_eq!(read_reply(&mut reader)["view"]["viewRef"], "general");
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
    assert_eq!(read_reply(&mut reader)["view"]["viewRef"], "general");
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
        assert_eq!(query(&path)["view"]["viewRef"], "general");
    }
}
#[test]
fn a_second_host_cannot_take_the_workspace() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start(workspace.path(), runtime.path());
    let output = refused(&mut serve(PROGRAM, workspace.path(), runtime.path()));
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(query(&path)["view"]["viewRef"], "general");
    terminate(&mut host, "-KILL");
    assert!(std::path::Path::new(&path).exists());
    let (_next, path2) = start(workspace.path(), runtime.path());
    assert_eq!(path, path2);
    assert_eq!(query(&path2)["view"]["viewRef"], "general");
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
    assert_eq!(query(&other_path)["view"]["viewRef"], "general");
    let (_next, path) = start(workspace.path(), runtime.path());
    assert_eq!(query(&path)["view"]["viewRef"], "general");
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
        &serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"GetOverview","viewRef":"general"}),
    );
    assert_eq!(view["view"]["messages"].as_array().unwrap().len(), 1);
    assert_eq!(view["view"]["messages"][0]["parts"], request["parts"]);
}

const BAKERY: &[u8] = include_bytes!("../../../tests/fixtures/menu/bakery.csv");

fn exchange(socket: &str, value: &Value) -> Value {
    let mut stream = UnixStream::connect(socket).unwrap();
    serde_json::to_writer(&mut stream, value).unwrap();
    stream.write_all(b"\n").unwrap();
    read_reply(&mut BufReader::new(stream))
}
fn decode(data: &str) -> Vec<u8> {
    let (mut out, mut n, mut bits) = (Vec::new(), 0u32, 0);
    for c in data.bytes().filter(|c| *c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        n = (n << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    out
}
fn put(socket: &str, item: &str, bytes: &[u8], offset: usize, end: usize) -> Value {
    exchange(socket, &upload::put(item, bytes, offset, end))
}
fn overview(socket: &str) -> Value {
    query(socket)["view"].clone()
}

#[test]
fn a_file_and_one_sentence_become_a_checked_pdf_that_survives_a_restart() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start(workspace.path(), runtime.path());
    let half = BAKERY.len() / 2;
    let first = put(&path, "bakery", BAKERY, 0, half);
    assert_eq!(first["status"], "ok", "{first}");
    assert_eq!(first["input"]["state"], "pending");
    assert_eq!(
        put(&path, "bakery", BAKERY, half, BAKERY.len())["input"]["state"],
        "available"
    );
    let sent = exchange(
        &path,
        &upload::message(
            "change",
            "Change banana bread to 48,000",
            Some(("bakery", BAKERY)),
        ),
    );
    assert_eq!(sent["status"], "ok", "{sent}");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let result = loop {
        let view = overview(&path);
        let results = view["results"].as_array().unwrap();
        if results.len() == 1 && results[0]["status"] == "checked" {
            break results[0].clone();
        }
        assert!(std::time::Instant::now() < until, "no checked file: {view}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    terminate(&mut host, "-KILL");
    let (_host, path) = start(workspace.path(), runtime.path());
    let target = |operation: &str| serde_json::json!({"protocol":{"major":1,"minor":0},"operation":operation,"resultId":result["resultId"],"version":result["version"]});
    let opened = exchange(&path, &target("OpenResult"));
    assert_eq!(opened["result"]["status"], "checked", "{opened}");
    let mut bytes = Vec::new();
    loop {
        let mut request = target("ReadArtifact");
        request["offset"] = bytes.len().into();
        request["length"] = 4096.into();
        let chunk = decode(exchange(&path, &request)["data"].as_str().unwrap());
        let done = chunk.len() < 4096;
        bytes.extend(chunk);
        if done {
            break;
        }
    }
    let document = sandy_host::files::inspect_pdf::inspect_pdf(&bytes).unwrap();
    let rows = format!("{:?}", document.rows);
    let at = |amount: &str| rows.find(amount).unwrap_or_else(|| panic!("{rows}"));
    assert!(at("Rp48.000") < at("Rp30.000") && at("Rp30.000") < at("Rp18.000"));
    assert_eq!(
        BAKERY,
        std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/menu/bakery.csv"
        ))
        .unwrap()
    );
}

#[test]
fn the_first_screen_example_works_over_the_socket() {
    let expenses = include_bytes!("../../../tests/fixtures/expenses/december.csv");
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start(workspace.path(), runtime.path());
    put(&path, "december", expenses, 0, expenses.len());
    let ready = |path: &str, version: &str| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            let view = overview(path);
            let card = &view["results"][0];
            if card["version"] == version && card["state"] == "checked" {
                break card.clone();
            }
            assert!(std::time::Instant::now() < until, "no checked file: {view}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    exchange(
        &path,
        &upload::message(
            "tidy",
            "Tidy up this month's expenses from my file",
            Some(("december", expenses)),
        ),
    );
    let first = ready(&path, "1");
    assert_eq!(first["total"], "Rp2.685.000", "{first}");
    let picture = exchange(
        &path,
        &serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ReadArtifact","resultId":first["resultId"],"version":"1","page":1,"offset":0,"length":8}),
    );
    assert_eq!(
        decode(picture["data"].as_str().unwrap()),
        b"\x89PNG\r\n\x1a\n"
    );
    exchange(
        &path,
        &upload::message("correct", "Change internet to 300,000", None),
    );
    assert_eq!(ready(&path, "2")["total"], "Rp2.610.000");
    terminate(&mut host, "-KILL");
    let (_host, path) = start(workspace.path(), runtime.path());
    let opened = exchange(
        &path,
        &serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"OpenResult","resultId":first["resultId"],"version":"2"}),
    );
    assert_eq!(opened["result"]["state"], "checked", "{opened}");
    assert_eq!(opened["result"]["total"], "Rp2.610.000", "{opened}");
}

// U24: the sentences a person would type, over the socket.
#[test]
fn the_way_a_person_writes_it_makes_the_list_and_changes_a_price() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (_host, path) = start(workspace.path(), runtime.path());
    put(&path, "bakery", BAKERY, 0, BAKERY.len());
    let ready = |version: &str| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            let view = overview(&path);
            let card = &view["results"][0];
            if card["version"] == version && card["state"] == "checked" {
                break card.clone();
            }
            assert!(std::time::Instant::now() < until, "no checked file: {view}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    exchange(
        &path,
        &upload::message(
            "make",
            "tolong buatkan PDF daftar harga ini dong",
            Some(("bakery", BAKERY)),
        ),
    );
    let first = ready("1");
    assert_eq!(first["changes"], serde_json::json!([]), "{first}");
    assert!(first.get("total").is_none(), "{first}");
    exchange(
        &path,
        &upload::message("correct", "banana bread jadi 48rb", None),
    );
    assert_eq!(ready("2")["changes"][0]["after"], "Rp48.000");
}

// Use: the same price is sent again, then put back to what the file says.
#[test]
fn a_price_that_is_already_so_changes_nothing() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (_host, path) = start(workspace.path(), runtime.path());
    put(&path, "bakery", BAKERY, 0, BAKERY.len());
    let until = |done: &dyn Fn(&Value) -> bool| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            let view = overview(&path);
            if done(&view) {
                break view;
            }
            assert!(std::time::Instant::now() < until, "not reached: {view}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    let ready = |version: &str| {
        until(&|view| {
            let card = &view["results"][0];
            card["version"] == version && card["state"] == "checked"
        })["results"][0]
            .clone()
    };
    let say = |id: &str, text: &str, file: bool| {
        let file = file.then_some(("bakery", BAKERY));
        exchange(&path, &upload::message(id, text, file));
    };
    say("make", "Make the menu PDF", true);
    ready("1");
    say("first", "banana bread jadi 48rb", false);
    ready("2");
    say("again", "banana bread jadi 48rb", false);
    let view = until(&|view| {
        view["replies"]
            .as_array()
            .is_some_and(|all| !all.is_empty())
    });
    assert_eq!(view["replies"][0]["code"], "already", "{view}");
    assert_eq!(view["replies"][0]["name"], "banana bread", "{view}");
    assert_eq!(view["replies"][0]["amount"], "Rp48.000", "{view}");
    assert_eq!(view["results"].as_array().unwrap().len(), 1, "{view}");
    assert_eq!(view["results"][0]["version"], "2", "{view}");
    assert_eq!(view["results"][0]["state"], "checked", "{view}");

    // One of two is already so. The other one is changed and checked.
    say(
        "two",
        "banana bread jadi 48rb dan brownies jadi 32rb",
        false,
    );
    let changed = ready("3");
    assert_eq!(changed["changes"].as_array().unwrap().len(), 1, "{changed}");
    assert_eq!(changed["changes"][0]["after"], "Rp32.000", "{changed}");

    // The file still says 45,000. The list the person has does not.
    say("back", "banana bread jadi 45rb", false);
    assert_eq!(ready("4")["changes"][0]["after"], "Rp45.000");
}

#[test]
fn stops_in_time_while_work_is_waiting_or_running() {
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start(workspace.path(), runtime.path());
    put(&path, "bakery", BAKERY, 0, BAKERY.len());
    // One request waits for an answer, the next is taken up as the host stops.
    exchange(
        &path,
        &upload::message(
            "unknown-item",
            "Change banana cake to 48,000",
            Some(("bakery", BAKERY)),
        ),
    );
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while overview(&path)["work"][0]["state"] != "waiting" {
        assert!(std::time::Instant::now() < until, "{}", overview(&path));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    exchange(
        &path,
        &upload::message(
            "change",
            "Change banana bread to 48,000",
            Some(("bakery", BAKERY)),
        ),
    );
    terminate(&mut host, "-TERM");
    assert!(!std::path::Path::new(&path).exists());
    // And once the loop has nothing left to do.
    let (mut host, path) = start(workspace.path(), runtime.path());
    while overview(&path)["results"][0]["status"] != "checked" {
        assert!(std::time::Instant::now() < until, "{}", overview(&path));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    terminate(&mut host, "-TERM");
    assert!(!std::path::Path::new(&path).exists());
}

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
    assert_eq!(query(&path)["view"]["viewRef"], "general");
}

/// A copy that differs from the built program, as a newer version would. It is
/// written by another process, so Linux does not find it still open when run.
fn another_build(directory: &std::path::Path, mark: &str) -> String {
    let path = directory.join(mark);
    let script = r#"cp "$1" "$2" && printf %s "$3" >> "$2""#;
    let status = Command::new("sh")
        .args(["-c", script, "sh", PROGRAM])
        .arg(&path)
        .arg(mark)
        .status()
        .unwrap();
    assert!(status.success());
    path.into_os_string().into_string().unwrap()
}

#[test]
fn a_newer_program_takes_over_the_workspace() {
    let programs = tempfile::tempdir().unwrap();
    let old = another_build(programs.path(), "old");
    let new = another_build(programs.path(), "new");
    let workspace = tempfile::tempdir().unwrap();
    let runtime = private_runtime();
    let (mut host, path) = start_program(&old, workspace.path(), runtime.path());
    put(&path, "bakery", BAKERY, 0, BAKERY.len());
    let sent = exchange(
        &path,
        &upload::message(
            "change",
            "Change banana bread to 48,000",
            Some(("bakery", BAKERY)),
        ),
    );
    assert_eq!(sent["status"], "ok", "{sent}");
    let (_next, path) = start_program(&new, workspace.path(), runtime.path());
    assert!(host.0.wait().unwrap().success(), "the older host stops");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let view = overview(&path);
        let results = view["results"].as_array().unwrap();
        if results.len() == 1 && results[0]["status"] == "checked" {
            break;
        }
        assert!(std::time::Instant::now() < until, "no checked file: {view}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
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
    assert_eq!(query(&path)["view"]["viewRef"], "general");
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
    assert_eq!(query(&path)["view"]["viewRef"], "general");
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
    exchange(
        &path,
        &upload::message(
            "change",
            "Change banana bread to 48,000",
            Some(("bakery", BAKERY)),
        ),
    );
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while overview(&path)["results"][0]["status"] != "checked" {
        assert!(std::time::Instant::now() < until, "{}", overview(&path));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(host.0.try_wait().unwrap().is_none());
}
