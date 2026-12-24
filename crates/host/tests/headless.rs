use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};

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
fn start(workspace: &std::path::Path, runtime: &std::path::Path) -> (Host, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sandy-host"))
        .args(["serve", "--workspace"])
        .arg(workspace)
        .arg("--runtime-dir")
        .arg(runtime)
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
    let output = Command::new(env!("CARGO_BIN_EXE_sandy-host"))
        .args(["serve", "--workspace"])
        .arg(workspace.path())
        .arg("--runtime-dir")
        .arg(runtime.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        r#"{"status":"already_running"}"#
    );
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
    let output = Command::new(env!("CARGO_BIN_EXE_sandy-host"))
        .args(["serve", "--workspace"])
        .arg(other.path())
        .arg("--runtime-dir")
        .arg(public.path())
        .output()
        .unwrap();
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
