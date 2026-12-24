//! The test process is the phone; `t10a-host` runs as a second process.

use iroh::SecretKey;
use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use t10a_spike::*;

struct Host {
    child: Child,
    at: SocketAddr,
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn(dir: &Path, secret: &SecretKey, phone: &SecretKey) -> Host {
    let mut child = Command::new(env!("CARGO_BIN_EXE_t10a-host"))
        .arg(dir)
        .arg(phone.public().to_string())
        .env("T10A_HOST_SECRET", hex(&secret.to_bytes()))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let at = line
        .trim()
        .strip_prefix("listening ")
        .unwrap()
        .parse()
        .unwrap();
    assert!(matches!(at, SocketAddr::V4(a) if a.ip().is_loopback()));
    Host { child, at }
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn payload() -> Vec<u8> {
    let mut state = 0x9e3779b97f4a7c15u64;
    (0..64 * 1024 * 1024)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_keys_are_refused() {
    let (dir, host_key, phone) = (
        scratch("keys"),
        SecretKey::generate(),
        SecretKey::generate(),
    );
    let host = spawn(&dir, &host_key, &phone);

    // A device the host never paired.
    let stranger = Client::connect(SecretKey::generate(), host_key.public(), host.at).await;
    let error = format!("{:#}", stranger.err().expect("stranger was served"));
    assert!(
        error.contains("refused") || error.contains("unknown device"),
        "{error}"
    );

    // A host whose key is not the one in the invitation.
    let other = SecretKey::generate().public();
    assert!(
        Client::connect(phone.clone(), other, host.at)
            .await
            .is_err()
    );

    assert!(!dir.join("receipts.log").exists());
    Client::connect(phone, host_key.public(), host.at)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_is_processed_while_a_transfer_runs() {
    let (dir, host_key, phone) = (
        scratch("stop"),
        SecretKey::generate(),
        SecretKey::generate(),
    );
    let host = spawn(&dir, &host_key, &phone);
    let mut client = Client::connect(phone, host_key.public(), host.at)
        .await
        .unwrap();
    let data = payload();
    let total = data.len();
    let conn = client.conn.clone();
    let (progress, mut seen) = tokio::sync::watch::channel(0usize);
    let started = Instant::now();
    let upload = tokio::spawn(async move {
        let (mut send, mut recv, from) = open_transfer(&conn, "large", &data).await.unwrap();
        assert_eq!(from, 0);
        let mut most = 0;
        send_range(&mut send, &mut recv, &data, from, total, |at, in_flight| {
            most = most.max(in_flight + 1);
            progress.send_replace(at);
        })
        .await
        .unwrap();
        assert_eq!(read_frame(&mut recv).await.unwrap(), "complete");
        (most, started.elapsed())
    });
    let mut delays = Vec::new();
    for n in 1..=5 {
        let target = n * total / 8;
        seen.wait_for(|at| *at >= target).await.unwrap();
        let before = *seen.borrow();
        let sent = Instant::now();
        let receipt = client.command(&format!("stop-{n}"), "stop").await.unwrap();
        delays.push(sent.elapsed());
        let after = *seen.borrow();
        assert_eq!(receipt, format!("stop-{n} stop applied-{n}"));
        assert!(
            after < total,
            "stop waited for the upload: {before} -> {after}"
        );
        println!(
            "stop-{n}: {:?} with upload at {before} -> {after} of {total}",
            delays[n - 1]
        );
    }
    let (most, elapsed) = upload.await.unwrap();
    assert!(most <= WINDOW);
    println!("64 MiB in {elapsed:?}; max chunks in flight {most} of {WINDOW}");
    println!("max stop delay {:?}", delays.iter().max().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn resumes_after_a_drop_in_the_middle_of_a_chunk() {
    let (dir, host_key, phone) = (
        scratch("resume"),
        SecretKey::generate(),
        SecretKey::generate(),
    );
    let data = payload();
    let total = data.len();

    // First loss: the phone's connection goes away halfway through a chunk.
    let host = spawn(&dir, &host_key, &phone);
    let client = Client::connect(phone.clone(), host_key.public(), host.at)
        .await
        .unwrap();
    let (mut send, mut recv, from) = open_transfer(&client.conn, "large", &data).await.unwrap();
    let first = send_range(&mut send, &mut recv, &data, from, 100 * CHUNK, |_, _| {})
        .await
        .unwrap();
    half_chunk(&mut send, &data, first).await;
    client.conn.close(3u8.into(), b"link lost");
    client.endpoint.close().await;

    // Second loss: the host process is killed halfway through a chunk, then restarted.
    let client = Client::connect(phone.clone(), host_key.public(), host.at)
        .await
        .unwrap();
    let (mut send, mut recv, from) = open_transfer(&client.conn, "large", &data).await.unwrap();
    assert_eq!(from, first);
    let second = send_range(&mut send, &mut recv, &data, from, 300 * CHUNK, |_, _| {})
        .await
        .unwrap();
    half_chunk(&mut send, &data, second).await;
    drop(host);

    let host = spawn(&dir, &host_key, &phone);
    let client = Client::connect(phone, host_key.public(), host.at)
        .await
        .unwrap();
    let (mut send, mut recv, from) = open_transfer(&client.conn, "large", &data).await.unwrap();
    assert_eq!(from, second);
    println!("dropped at {first} and {second}; resumed at those verified offsets");
    send_range(&mut send, &mut recv, &data, from, total, |_, _| {})
        .await
        .unwrap();
    assert_eq!(read_frame(&mut recv).await.unwrap(), "complete");
    assert_eq!(std::fs::read(dir.join("large.part")).unwrap(), data);
}

async fn half_chunk(send: &mut iroh::endpoint::SendStream, data: &[u8], at: usize) {
    let chunk = &data[at..at + CHUNK];
    write_chunk_header(send, at, chunk).await.unwrap();
    send.write_all(&chunk[..CHUNK / 2]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_reply_returns_the_same_receipt() {
    let (dir, host_key, phone) = (
        scratch("receipt"),
        SecretKey::generate(),
        SecretKey::generate(),
    );
    let host = spawn(&dir, &host_key, &phone);
    let mut client = Client::connect(phone.clone(), host_key.public(), host.at)
        .await
        .unwrap();
    assert!(client.command("c1", "stop drop-reply").await.is_err());
    let committed = std::fs::read_to_string(dir.join("receipts.log")).unwrap();
    drop(host);

    let host = spawn(&dir, &host_key, &phone);
    let mut client = Client::connect(phone, host_key.public(), host.at)
        .await
        .unwrap();
    for _ in 0..2 {
        assert_eq!(
            client.command("c1", "stop").await.unwrap(),
            "c1 stop applied-1"
        );
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("receipts.log")).unwrap(),
        committed
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torn_receipt_is_never_returned() {
    let (dir, host_key, phone) = (
        scratch("torn"),
        SecretKey::generate(),
        SecretKey::generate(),
    );
    // The host stopped while it was writing the second record.
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("receipts.log"), "c1 stop applied-1\nc2 st").unwrap();
    let host = spawn(&dir, &host_key, &phone);
    let mut client = Client::connect(phone, host_key.public(), host.at)
        .await
        .unwrap();
    for (id, receipt) in [
        ("c2", "c2 stop applied-2"),
        ("c3", "c3 stop applied-3"),
        ("c1", "c1 stop applied-1"),
        ("c2", "c2 stop applied-2"),
    ] {
        assert_eq!(client.command(id, "stop").await.unwrap(), receipt);
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("receipts.log")).unwrap(),
        "c1 stop applied-1\nc2 stop applied-2\nc3 stop applied-3\n"
    );
}
