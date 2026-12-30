//! T10b. A synthetic phone uses the same real workspace as the computer.
use sandy_core::protocol::{PROTOCOL, RefusalCode, Reply, decode_request};
use serde_json::{Value, json};

fn cases() -> Vec<Value> {
    serde_json::from_str(include_str!(
        "../../../protocol/fixtures/phone-exchanges.json"
    ))
    .unwrap()
}

// Owner, U25: only the computer manages pairing.
#[test]
fn the_computer_can_request_an_invitation() {
    for case in cases() {
        let request = case["request"].to_string();
        assert!(
            decode_request(request.as_bytes()).is_ok(),
            "{}",
            case["name"]
        );
        let reply: Reply = serde_json::from_value(case["reply"].clone()).unwrap();
        assert_eq!(serde_json::to_value(reply).unwrap(), case["reply"]);
    }
}

// Misuse, U11: ambiguous phone, injected authority or expired protocol.
#[test]
fn never_infer_which_device_to_confirm_or_disconnect() {
    for bad in [
        json!({"control":"confirm"}),
        json!({"control":"confirm","askingId":""}),
        json!({"control":"open_code","phoneId":null}),
        json!({"control":"decline","askingId":"abc","phoneId":"x"}),
        json!({"control":"disconnect","askingId":"abc"}),
        json!({"control":"disconnect","phoneId":"x","device":"local"}),
        json!({"control":"open_code","actor":"owner"}),
    ] {
        let mut request =
            json!({"protocol":PROTOCOL,"operation":"ControlPhones","authorityGeneration":"1"});
        request
            .as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        assert_eq!(
            decode_request(request.to_string().as_bytes()),
            Err(RefusalCode::InvalidRequest)
        );
    }
}

// Owner: the normal build does not open a phone listener.
#[cfg(not(feature = "phone-loopback"))]
#[test]
fn phone_management_stays_off_in_a_normal_build() {
    use sandy_core::ports::{Clock, Session, UnixMillis};
    struct Now;
    impl Clock for Now {
        fn now(&self) -> UnixMillis {
            UnixMillis(1)
        }
    }
    let folder = tempfile::tempdir().unwrap();
    let workspace = sandy_host::workspace::open_workspace(folder.path(), Now).unwrap();
    for case in cases() {
        assert_eq!(
            workspace.submit(&Session::owner(), case["request"].to_string().as_bytes()),
            Reply::refused(RefusalCode::UnsupportedOperation)
        );
    }
    assert!(!folder.path().join("phones").exists());
}

#[cfg(feature = "phone-loopback")]
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[cfg(feature = "phone-loopback")]
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

#[cfg(feature = "phone-loopback")]
mod linked {
    use super::*;
    use desk::upload;
    use iroh::endpoint::{Connection, ConnectionError, RecvStream, presets};
    use iroh::{Endpoint, EndpointAddr, RelayMode, SecretKey};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;
    use tempfile::TempDir;
    use tokio::time::timeout;

    struct Host {
        child: Child,
        socket: String,
        _runtime: TempDir,
    }
    impl Drop for Host {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
    impl Host {
        fn start(root: &Path) -> Self {
            let runtime = tempfile::tempdir_in("/tmp").unwrap();
            std::fs::set_permissions(runtime.path(), std::fs::Permissions::from_mode(0o700))
                .unwrap();
            let mut child = Command::new(env!("CARGO_BIN_EXE_sandy-host"))
                .arg("serve")
                .arg("--workspace")
                .arg(root)
                .arg("--runtime-dir")
                .arg(runtime.path())
                .env_remove("SANDY_BRAIN_URL")
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut line = String::new();
            BufReader::new(child.stdout.take().unwrap())
                .read_line(&mut line)
                .unwrap();
            let ready: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(ready["status"], "ready");
            Self {
                child,
                socket: ready["endpoint"].as_str().unwrap().into(),
                _runtime: runtime,
            }
        }
        fn send(&self, request: &Value) -> Value {
            let mut stream = UnixStream::connect(&self.socket).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            writeln!(stream, "{request}").unwrap();
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).unwrap();
            serde_json::from_str(&line).unwrap()
        }
        fn phones(&self) -> Value {
            let view = self.send(&json!({"protocol":PROTOCOL,"operation":"GetPhones"}));
            assert_eq!(view["status"], "ok");
            view["phones"].clone()
        }
        fn control(&self, command: &str, field: Option<(&str, &str)>) -> Value {
            let mut request = json!({"protocol":PROTOCOL,"operation":"ControlPhones","authorityGeneration":"1","control":command});
            if let Some((key, value)) = field {
                request[key] = value.into();
            }
            self.send(&request)
        }
    }

    // Owner, U25: no phone or code is accepted until the person asks.
    #[test]
    fn opens_only_on_the_computer_and_an_open_code_dies_on_restart() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("workspace");
        let host = Host::start(&root);
        assert_eq!(host.phones(), json!({"devices":[],"gone":[]}));
        let mut request = cases()[1]["request"].clone();
        request["authorityGeneration"] = "old".into();
        assert_eq!(host.send(&request)["code"], "expired");
        assert!(host.phones().get("code").is_none());
        let opened = host.control("open_code", None);
        assert!(opened["phones"]["code"]["ticket"].is_string());
        assert!(opened["phones"]["code"]["expires"].is_u64());
        drop(host);
        let host = Host::start(&root);
        assert!(host.phones().get("code").is_none());
    }

    const WAIT: Duration = Duration::from_secs(8);
    fn chat() -> Value {
        json!({"protocol":PROTOCOL,"operation":"GetChat","channelId":"general"})
    }
    /// The chat of the computer without what a phone is never offered.
    fn phone_view(host: &Host) -> Value {
        let mut reply = host.send(&chat());
        let brain = reply["chat"]["brain"].as_object_mut().unwrap();
        assert!(brain.remove("guestOffer").is_some());
        // Nor which programs are on the computer.
        let programs = brain.remove("assistants");
        assert_eq!(programs.is_some(), cfg!(target_os = "macos"));
        reply
    }
    fn invite(host: &Host) -> Value {
        let opened = host.control("open_code", None);
        assert_eq!(opened["status"], "ok");
        let ticket = opened["phones"]["code"]["ticket"].as_str().unwrap();
        let payload: Value = serde_json::from_str(ticket).unwrap();
        assert_eq!(payload["link"], 1);
        assert_eq!(payload.as_object().unwrap().len(), 4);
        payload
    }
    async fn connect(secret: &SecretKey, ticket: &Value) -> (Endpoint, Connection) {
        let endpoint = Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Disabled)
            .clear_address_lookup()
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .unwrap()
            .secret_key(secret.clone())
            .bind()
            .await
            .unwrap();
        let id = ticket["host"].as_str().unwrap().parse().unwrap();
        let port = u16::try_from(ticket["port"].as_u64().unwrap()).unwrap();
        let address = EndpointAddr::new(id).with_ip_addr(([127, 0, 0, 1], port).into());
        let conn = timeout(WAIT, endpoint.connect(address, b"sandy/phone/1"))
            .await
            .unwrap()
            .unwrap();
        (endpoint, conn)
    }
    async fn send(conn: &Connection, request: &Value) -> RecvStream {
        send_bytes(conn, request.to_string().as_bytes()).await
    }
    async fn send_bytes(conn: &Connection, request: &[u8]) -> RecvStream {
        let (mut output, input) = timeout(WAIT, conn.open_bi()).await.unwrap().unwrap();
        output.write_all(request).await.unwrap();
        output.finish().unwrap();
        input
    }
    async fn read(mut input: RecvStream) -> Value {
        let bytes = timeout(WAIT, input.read_to_end(1024 * 1024))
            .await
            .unwrap()
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }
    async fn exchange(conn: &Connection, request: &Value) -> Value {
        read(send(conn, request).await).await
    }
    async fn ask(conn: &Connection, ticket: &Value) -> (Value, RecvStream) {
        let reply = send(
            conn,
            &json!({"link":1,"name":"My phone","code":ticket["code"]}),
        )
        .await;
        challenge(reply).await
    }
    async fn challenge(mut reply: RecvStream) -> (Value, RecvStream) {
        let mut data = Vec::new();
        timeout(WAIT, async {
            while data.len() < 256 {
                let mut b = [0];
                reply.read_exact(&mut b).await.unwrap();
                if b[0] == b'\n' {
                    break;
                }
                data.push(b[0]);
            }
        })
        .await
        .unwrap();
        (serde_json::from_slice(&data).unwrap(), reply)
    }
    async fn pair(host: &Host, key: &SecretKey, ticket: &Value) -> (Endpoint, Connection, String) {
        let (endpoint, conn) = connect(key, ticket).await;
        let (question, reply) = ask(&conn, ticket).await;
        let view = host.phones();
        let asking = &view["asking"];
        assert_eq!(question["number"], asking["number"]);
        assert_eq!(asking["number"].as_str().unwrap().len(), 4);
        assert_eq!(asking["name"], "My phone");
        assert!(view.get("code").is_none());
        assert_eq!(
            host.control("confirm", Some(("askingId", "older")))["code"],
            "conflict"
        );
        let press = Some(("askingId", asking["askingId"].as_str().unwrap()));
        let confirmed = host.control("confirm", press);
        let id = question["phoneId"].as_str().unwrap().to_owned();
        assert_eq!(confirmed["phones"]["devices"][0]["phoneId"], id);
        assert_eq!(read(reply).await["phoneId"], id);
        assert_eq!(host.control("confirm", press)["code"], "conflict");
        (endpoint, conn, id)
    }

    // Use, U25 / Fault, U16: the Flutter trial sends real phone frames through
    // this test process. Only the owner socket of this disposable host is
    // advertised. The test never accepts a host address or key from stdin.
    #[tokio::test]
    #[ignore = "stdio peer for app/test/phone_loopback.dart"]
    async fn flutter_trial() {
        use desk::{Bench, Desk};
        use prepared::{Prepared, call, say};
        use sandy_host::agent::run_until_idle;

        // Separate test traffic from the Rust test runner's own output.
        fn emit(value: Value) {
            println!("\nsandy-test {value}");
            std::io::stdout().flush().unwrap();
        }
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if line.len() > 65536 || tx.blocking_send(line).is_err() {
                    return;
                }
            }
        });
        let key = SecretKey::generate();
        let mut desk = Desk::new();
        desk.ask("Make a list of fruit", &[]);
        let mut pinned = None;
        for text in ["Apple", "Apple, pear"] {
            let make = Prepared::new([
                call(
                    "write",
                    "write_file",
                    json!({"name":"fruit.txt", "text":text}),
                ),
                say("Here."),
            ]);
            run_until_idle(desk.workspace(), &make, &Bench::default());
            desk.close();
            let host = Host::start(&desk.root());
            emit(json!({"owner":host.socket}));
            let first = pinned.is_none();
            if first {
                // Flutter opens the invitation through its desktop SocketHost.
                assert_eq!(
                    timeout(WAIT, rx.recv()).await.unwrap().as_deref(),
                    Some("open")
                );
            }
            let route = pinned.get_or_insert_with(|| {
                let ticket: Value =
                    serde_json::from_str(host.phones()["code"]["ticket"].as_str().unwrap())
                        .unwrap();
                json!({"host":ticket["host"],"port":ticket["port"]})
            });
            let (endpoint, conn) = connect(&key, route).await;
            emit(json!({"host":conn.remote_id().to_string(),"port":route["port"]}));
            let hello = timeout(WAIT, rx.recv()).await.unwrap().unwrap();
            let mut input = send_bytes(&conn, hello.as_bytes()).await;
            if first {
                let (digits, rest) = challenge(input).await;
                emit(digits);
                input = rest;
            }
            emit(read(input).await);
            loop {
                tokio::select! {
                    reason = conn.closed() => {
                        let ConnectionError::ApplicationClosed(close) = reason else {
                            panic!("expected application close");
                        };
                        emit(json!({"closed":close.error_code.into_inner()}));
                        assert!(!first && conn.open_bi().await.is_err());
                        endpoint.close().await;
                        return;
                    }
                    line = timeout(WAIT, rx.recv()) => {
                        let line = line.unwrap().unwrap();
                        // An empty line simulates losing the first connection.
                        if line.is_empty() {
                            assert!(first);
                            break;
                        }
                        emit(read(send_bytes(&conn, line.as_bytes()).await).await);
                    }
                }
            }
            drop(host);
            endpoint.close().await;
            desk.reopen();
        }
        panic!("phone was never disconnected by the owner");
    }

    // Owner, U25: a request with a lost reply is looked up instead of submitted twice.
    // Misuse, U11: the same phone cannot take over local controls or reconnect after removal.
    #[tokio::test]
    async fn a_confirmed_phone_uses_the_real_chat_and_loses_access_at_disconnect() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("workspace");
        let host = Host::start(&root);
        let ticket = invite(&host);
        let key = SecretKey::generate();
        let (endpoint, conn, id) = pair(&host, &key, &ticket).await;
        assert_eq!(exchange(&conn, &chat()).await, phone_view(&host));
        // The guest route needs a yes at the computer, so a phone cannot use it.
        let mut guest = upload::message("guest", "Hello", None);
        // SHA-256 of "Hello".
        guest["guest"] = json!({"offer":host.send(&chat())["chat"]["brain"]["guestOffer"],"digest":"sha256:185f8db32271fe25f561a6fc938b2e264306ec304eda518007d1764826381969"});
        assert_eq!(exchange(&conn, &guest).await["code"], "invalid_request");
        assert_eq!(host.send(&chat())["chat"]["turns"], json!([]));
        for request in [
            json!({"protocol":PROTOCOL,"operation":"ControlSchedule","authorityGeneration":"1","scheduleId":"sch_1","control":"on"}),
            json!({"protocol":PROTOCOL,"operation":"ControlWay","authorityGeneration":"1","wayId":"way_1","control":"keep","seen":"r1"}),
        ] {
            assert_eq!(exchange(&conn, &request).await["code"], "unavailable");
        }
        for request in [
            cases()[0]["request"].clone(),
            cases()[1]["request"].clone(),
            json!({"protocol":PROTOCOL,"operation":"ControlBrain","authorityGeneration":"1","control":"sign_in","with":"openrouter"}),
            json!({"protocol":PROTOCOL,"operation":"ControlBrain","authorityGeneration":"1","control":"open_sign_in","assistants":["grok"]}),
            json!({"protocol":PROTOCOL,"operation":"ControlBrain","authorityGeneration":"1","control":"install","assistants":["grok"]}),
            json!({"protocol":PROTOCOL,"operation":"Backup"}),
            json!({"protocol":PROTOCOL,"operation":"Restore"}),
            json!({"protocol":PROTOCOL,"operation":"GetChat","channelId":"another"}),
        ] {
            assert_eq!(exchange(&conn, &request).await["status"], "refused");
        }
        let request = upload::message("only-once", "Hello", None);
        let lost = send(&conn, &request).await;
        let receipt = json!({"protocol":PROTOCOL,"operation":"GetReceipt","commandId":"only-once"});
        let accepted = timeout(WAIT, async {
            loop {
                let found = host.send(&receipt);
                if found["status"] == "ok" {
                    break found;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        drop(lost);
        drop(host);
        endpoint.close().await;
        let host = Host::start(&root);
        let (endpoint, conn) = connect(&key, &ticket).await;
        let resume = json!({"link":1,"phoneId":id});
        assert_eq!(exchange(&conn, &resume).await["phoneId"], id);
        assert_eq!(exchange(&conn, &receipt).await, accepted);
        assert_eq!(exchange(&conn, &request).await, accepted);
        assert_eq!(
            host.send(&chat())["chat"]["turns"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let revoked = host.control("disconnect", Some(("phoneId", &id)));
        assert_eq!(revoked["phones"]["gone"][0]["phoneId"], id);
        assert_closed(&conn, 1).await;
        assert!(conn.open_bi().await.is_err());
        endpoint.close().await;
        let next = invite(&host);
        assert_eq!(
            next["port"], ticket["port"],
            "offline phone lost its pinned route"
        );
        let (_endpoint, conn) = connect(&key, &ticket).await;
        let mut input = send(&conn, &resume).await;
        let answer = timeout(WAIT, input.read_to_end(128)).await.unwrap();
        assert!(answer.is_err(), "a removed phone got an answer: {answer:?}");
        assert_closed(&conn, 1).await;
        assert!(host.phones()["devices"].as_array().unwrap().is_empty());
    }

    async fn assert_closed(conn: &Connection, code: u8) {
        let reason = timeout(WAIT, conn.closed()).await.unwrap();
        assert!(
            matches!(reason,ConnectionError::ApplicationClosed(ref close) if close.error_code==code.into()),
            "wrong close code, expected {code}: {reason:?}"
        );
    }

    // Misuse, U11: consent must not release commands queued ahead of confirmation.
    #[tokio::test]
    async fn no_request_can_wait_in_the_pairing_handshake() {
        let folder = tempfile::tempdir().unwrap();
        let host = Host::start(&folder.path().join("workspace"));
        let ticket = invite(&host);
        let (_endpoint, conn) = connect(&SecretKey::generate(), &ticket).await;
        let (_, reply) = ask(&conn, &ticket).await;
        let view = host.phones();
        let id = view["asking"]["askingId"].as_str().unwrap();
        let _early = send(&conn, &upload::message("early", "Not yet", None)).await;
        assert!(
            timeout(Duration::from_secs(3), conn.closed()).await.is_ok(),
            "pre-confirmation command stayed queued"
        );
        assert_eq!(
            host.control("confirm", Some(("askingId", id)))["code"],
            "conflict"
        );
        assert!(
            host.send(&chat())["chat"]["turns"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        drop(reply);
    }

    // Misuse, U11: another device cannot use the same invitation or the ID of a confirmed phone.
    #[tokio::test]
    async fn matching_the_invitation_or_id_alone_never_connects_a_second_phone() {
        let folder = tempfile::tempdir().unwrap();
        let host = Host::start(&folder.path().join("workspace"));
        let ticket = invite(&host);
        let (_first, conn, id) = pair(&host, &SecretKey::generate(), &ticket).await;
        let key = SecretKey::generate();
        let (_other, other) = connect(&key, &ticket).await;
        let _reply = send(
            &other,
            &json!({"link":1,"name":"My phone","code":ticket["code"]}),
        )
        .await;
        assert_closed(&other, 2).await;
        let (_other, other) = connect(&key, &ticket).await;
        let _reply = send(&other, &json!({"link":1,"phoneId":id})).await;
        assert_closed(&other, 1).await;
        let second = invite(&host);
        let (_other, other) = connect(&key, &second).await;
        let _reply = send(&other, &json!({"link":1,"name":"My phone","code":"wrong"})).await;
        assert_closed(&other, 2).await;
        assert!(host.phones().get("code").is_none());
        let fresh = invite(&host);
        let (_other, other) = connect(&key, &fresh).await;
        let (_, reply) = ask(&other, &fresh).await;
        let waiting = host.phones();
        let press = Some(("askingId", waiting["asking"]["askingId"].as_str().unwrap()));
        assert_eq!(host.control("decline", press)["status"], "ok");
        assert_closed(&other, 3).await;
        drop(reply);
        assert_eq!(host.control("confirm", press)["code"], "conflict");
        assert_eq!(host.phones()["devices"].as_array().unwrap().len(), 1);
        assert_eq!(exchange(&conn, &chat()).await["status"], "ok");
    }

    // Fault, U25: Stop and its receipt travel before the file stream finishes.
    #[tokio::test]
    async fn stop_overtakes_a_partial_upload_and_the_file_resumes_at_the_checked_offset() {
        let folder = tempfile::tempdir().unwrap();
        let host = Host::start(&folder.path().join("workspace"));
        let ticket = invite(&host);
        let key = SecretKey::generate();
        let (endpoint, conn, id) = pair(&host, &key, &ticket).await;
        const CHUNK: usize = 32768;
        let file = (0..32 * CHUNK).map(|i| (i % 251) as u8).collect::<Vec<_>>();
        let request = upload::message("check-file", "Read the file", Some(("item", &file)));
        assert_eq!(exchange(&conn, &request).await["status"], "ok");
        let first = upload::put("item", &file, 0, CHUNK);
        assert_eq!(exchange(&conn, &first).await["input"]["received"], CHUNK);
        let next = upload::put("item", &file, CHUNK, 2 * CHUNK).to_string();
        let (mut half, _reply) = conn.open_bi().await.unwrap();
        half.write_all(&next.as_bytes()[..CHUNK]).await.unwrap();
        let work = &host.send(&chat())["chat"]["turns"][0]["work"];
        let stop = json!({"protocol":PROTOCOL,"operation":"ControlWork","authorityGeneration":"1","commandId":"stop","workId":work["workId"],"expectedRevision":work["revision"],"control":"stop"});
        let stopped = exchange(&conn, &stop).await;
        assert_eq!(stopped["status"], "ok");
        assert_eq!(
            host.send(&chat())["chat"]["turns"][0]["work"]["state"],
            "stopped"
        );
        endpoint.close().await;
        let (_endpoint, conn) = connect(&key, &ticket).await;
        assert_eq!(
            exchange(&conn, &json!({"link":1,"phoneId":id})).await["phoneId"],
            id
        );
        assert_eq!(exchange(&conn, &stop).await, stopped);
        assert_eq!(exchange(&conn, &first).await["input"]["received"], CHUNK);
        for at in (CHUNK..file.len()).step_by(CHUNK) {
            let put = upload::put("item", &file, at, at + CHUNK);
            let reply = exchange(&conn, &put).await;
            assert_eq!(reply["input"]["received"], at + CHUNK);
            if at + CHUNK == file.len() {
                assert_eq!(reply["input"]["state"], "available");
            }
        }
        let read = json!({"protocol":PROTOCOL,"operation":"ReadFile","fileId":"item","version":"1","offset":0,"length":CHUNK});
        assert_eq!(
            exchange(&conn, &read).await["data"],
            upload::base64(&file[..CHUNK])
        );
        assert_eq!(
            host.send(&chat())["chat"]["turns"][0]["work"]["state"],
            "stopped"
        );
    }

    // Fault, U18 / Misuse, U11: restoring a chat carries no phone access,
    // including a grant removed since the backup and a newer one still active.
    #[tokio::test]
    async fn a_restore_keeps_no_grant_and_never_revives_a_removed_phone() {
        restore_after_removal(SecretKey::generate(), SecretKey::generate()).await;
    }

    // Misuse, U11 / Fault, U18: even when the same phone was explicitly
    // paired again, restoring an older chat must invalidate both grants.
    #[tokio::test]
    async fn a_restore_rejects_both_grants_of_a_phone_paired_again() {
        let key = SecretKey::generate();
        restore_after_removal(key.clone(), key).await;
    }

    async fn restore_after_removal(old: SecretKey, current: SecretKey) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("workspace");
        let host = Host::start(&root);
        let first = invite(&host);
        let (offline, _, id) = pair(&host, &old, &first).await;
        offline.close().await;
        let backup = folder.path().join("saved");
        sandy_host::backup::copy(&root, &backup, false).unwrap();
        let saved = zip::ZipArchive::new(std::fs::File::open(&backup).unwrap()).unwrap();
        assert!(
            !saved
                .file_names()
                .any(|name| name.unwrap().contains("phone"))
        );
        assert_eq!(
            host.control("disconnect", Some(("phoneId", &id)))["status"],
            "ok"
        );
        let second_ticket = invite(&host);
        let (renewed, _, second) = pair(&host, &current, &second_ticket).await;
        assert_ne!(id, second);
        renewed.close().await;
        let (stale, conn) = connect(&old, &first).await;
        let _reply = send(&conn, &json!({"link":1,"phoneId":id})).await;
        assert_closed(&conn, 1).await;
        stale.close().await;
        let (_second, conn) = connect(&current, &second_ticket).await;
        let resume = json!({"link":1,"phoneId":second});
        assert_eq!(exchange(&conn, &resume).await["phoneId"], second);
        assert_eq!(exchange(&conn, &chat()).await, phone_view(&host));
        drop(host);
        sandy_host::restore::restore(&root, &backup, None).unwrap();
        let host = Host::start(&root);
        let view = host.phones();
        assert_eq!(view["devices"], json!([]));
        assert_eq!(view["gone"].as_array().unwrap().len(), 2);
        assert_eq!(host.control("open_code", None)["code"], "expired");
        let mut open = cases()[1]["request"].clone();
        open["authorityGeneration"] = host.send(&chat())["chat"]["authorityGeneration"].clone();
        let view = host.send(&open);
        let next: Value =
            serde_json::from_str(view["phones"]["code"]["ticket"].as_str().unwrap()).unwrap();
        for (key, id, original) in [(&old, id, first), (&current, second, second_ticket)] {
            // A removed phone only knows its original computer, never a later invitation.
            assert!(
                original["host"] == next["host"] && original["port"] == next["port"],
                "the old phone cannot reach the computer to learn that it was removed"
            );
            let (_other, other) = connect(key, &original).await;
            let _reply = send(&other, &json!({"link":1,"phoneId":id})).await;
            assert_closed(&other, 1).await;
        }
    }

    // Owner, U25 / Use, U01: open the actual file on the phone, revise it
    // through the same chat, answer a question and open both versions.
    #[tokio::test]
    async fn a_phone_can_see_the_result_and_revise_it_after_reconnecting() {
        use desk::{Bench, Desk};
        use prepared::{Prepared, call, say};
        use sandy_host::agent::run_until_idle;
        let mut desk = Desk::new();
        let tools = Bench::default();
        let make = |text: &str| {
            Prepared::new([
                call(
                    "write",
                    "write_file",
                    json!({"name":"list.txt","text":text}),
                ),
                say("Here."),
            ])
        };
        desk.ask("A list", &[]);
        run_until_idle(desk.workspace(), &make("short"), &tools);
        let old = desk.turn(0)["reply"]["files"][0].clone();
        desk.close();
        let host = Host::start(&desk.root());
        let ticket = invite(&host);
        let key = SecretKey::generate();
        let (endpoint, conn, id) = pair(&host, &key, &ticket).await;
        let file = |item: &Value| json!({"protocol":PROTOCOL,"operation":"ReadFile","fileId":item["fileId"],"offset":0,"length":1024});
        assert_eq!(
            exchange(&conn, &file(&old)).await["data"],
            upload::base64(b"short")
        );
        assert_eq!(
            exchange(&conn, &upload::message("revise", "Make it longer", None)).await["status"],
            "ok"
        );
        drop(host);
        endpoint.close().await;
        desk.reopen();
        run_until_idle(desk.workspace(), &make("longer"), &tools);
        let new = desk.turn(1)["reply"]["files"][0].clone();
        assert_eq!(new["version"], 2);
        desk.ask("Check a source", &[]);
        let search = Prepared::new([call(
            "search",
            "search_web",
            json!({"words":"list example"}),
        )]);
        run_until_idle(desk.workspace(), &search, &tools);
        let answer = desk.answer_to(2, 0, "no");
        desk.close();
        let host = Host::start(&desk.root());
        let (_endpoint, conn) = connect(&key, &ticket).await;
        assert_eq!(
            exchange(&conn, &json!({"link":1,"phoneId":id})).await["phoneId"],
            id
        );
        let view = exchange(&conn, &chat()).await;
        assert_eq!(
            view["chat"]["turns"][2]["work"]["questions"][0]["questionId"],
            answer["questionId"]
        );
        let answered = exchange(&conn, &answer).await;
        assert_eq!(answered["status"], "ok");
        assert_eq!(host.send(&answer), answered);
        assert_eq!(
            exchange(&conn, &file(&new)).await["data"],
            upload::base64(b"longer")
        );
        assert_eq!(
            exchange(&conn, &file(&old)).await["data"],
            upload::base64(b"short")
        );
    }
}
