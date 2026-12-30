//! An opt-in loopback endpoint. One bidirectional stream per command, so the
//! control stream need not wait for another chunk of a file.
use crate::phones::{CONFIRM_WITHIN, Phones};
use crate::workspace::Workspace;
use iroh::endpoint::{Connection, QuicTransportConfig, RecvStream, SendStream, presets};
use iroh::{Endpoint, RelayMode, SecretKey};
use serde::Deserialize;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::Semaphore;
use tokio::time::timeout;

const ALPN: &[u8] = b"sandy/phone/1";
const READ: Duration = Duration::from_secs(5);
const WRITE: Duration = Duration::from_secs(10);
pub(crate) const REMOVED: u8 = 1;
const BAD_CODE: u8 = 2;
const DECLINED: u8 = 3;
pub(crate) const UNAVAILABLE: u8 = 4;

/// No socket until the computer opens an invitation or has a connected phone.
pub(crate) fn start(workspace: &Arc<Workspace>, root: &Path) -> io::Result<Runtime> {
    let runtime = Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let phones = Phones::new(workspace, root.join("phones"), runtime.handle().clone())?;
    let _ = workspace.phones.set(phones);
    if let Some(phones) = workspace.phones.get() {
        phones.resume();
    }
    Ok(runtime)
}

pub(crate) async fn endpoint(secret: &SecretKey, port: u16) -> io::Result<Endpoint> {
    let transport = QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(2u8.into())
        .max_concurrent_uni_streams(0u8.into())
        .stream_receive_window(65537u32.into())
        .keep_alive_interval(Duration::from_secs(5))
        .build();
    let endpoint = Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Disabled)
        .clear_address_lookup()
        .clear_ip_transports()
        .bind_addr(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
        .map_err(io::Error::other)?
        .secret_key(secret.clone())
        .alpns(vec![ALPN.to_vec()])
        .transport_config(transport)
        .bind()
        .await
        .map_err(io::Error::other)?;
    let sockets = endpoint.bound_sockets();
    if !matches!(sockets.as_slice(), [at] if at.ip().is_loopback() && (port == 0 || at.port() == port))
    {
        endpoint.close().await;
        return Err(io::Error::other("no private phone endpoint"));
    }
    Ok(endpoint)
}

pub(crate) async fn accept(endpoint: Endpoint, workspace: Weak<Workspace>) {
    let slots = Arc::new(Semaphore::new(12));
    while let Some(incoming) = endpoint.accept().await {
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            incoming.refuse();
            continue;
        };
        let workspace = workspace.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let Ok(Ok(conn)) = timeout(READ, incoming).await else {
                return;
            };
            let Ok(Ok((mut send, recv))) = timeout(READ, conn.accept_bi()).await else {
                conn.close(UNAVAILABLE.into(), b"");
                return;
            };
            // Dropping `send` ends the answer. Close first, so that a refused phone
            // hears the reason and never an empty answer.
            match hello(&workspace, &conn, &mut send, recv).await {
                Ok(id) => commands(workspace, conn, id).await,
                Err(code) => conn.close(code.into(), b""),
            }
        });
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Hello {
    link: u8,
    code: Option<String>,
    name: Option<String>,
    phone_id: Option<String>,
}

async fn line(send: &mut SendStream, value: serde_json::Value) -> Result<(), u8> {
    timeout(WRITE, send.write_all(format!("{value}\n").as_bytes()))
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)
}

async fn hello(
    workspace: &Weak<Workspace>,
    conn: &Connection,
    send: &mut SendStream,
    mut recv: RecvStream,
) -> Result<String, u8> {
    let bytes = timeout(READ, recv.read_to_end(1024))
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?;
    let Hello {
        link: 1,
        code,
        name,
        phone_id,
    } = serde_json::from_slice(&bytes).map_err(|_| BAD_CODE)?
    else {
        return Err(BAD_CODE);
    };
    let desk = workspace.upgrade().ok_or(UNAVAILABLE)?;
    let phones = desk.phones.get().ok_or(UNAVAILABLE)?;
    let id = match (code, name, phone_id) {
        (Some(code), Some(name), None) => {
            let (id, number, wait) = phones.ask(&desk, conn, &code, name).ok_or(BAD_CODE)?;
            line(send, serde_json::json!({"number":number,"phoneId":id})).await?;
            // No command or approval is allowed to wait for pairing.
            tokio::select! {
                biased;
                _ = conn.accept_bi() => return Err(BAD_CODE),
                _ = conn.closed() => return Err(UNAVAILABLE),
                result = timeout(CONFIRM_WITHIN, wait) =>
                    result.map_err(|_| BAD_CODE)?.map_err(|_| DECLINED)?,
            }
            id
        }
        (None, None, Some(id)) => id,
        _ => return Err(BAD_CODE),
    };
    if !phones.connect(conn, &id) {
        return Err(REMOVED);
    }
    line(send, serde_json::json!({"phoneId":id})).await?;
    send.finish().map_err(|_| UNAVAILABLE)?;
    Ok(id)
}

async fn commands(workspace: Weak<Workspace>, conn: Connection, id: String) {
    let slots = Arc::new(Semaphore::new(2));
    while let Ok((mut send, recv)) = conn.accept_bi().await {
        let Ok(slot) = slots.clone().acquire_owned().await else {
            return;
        };
        let (desk, connection, phone) = (workspace.clone(), conn.clone(), id.clone());
        tokio::spawn(async move {
            let _slot = slot;
            if exchange(desk, connection.clone(), phone, &mut send, recv)
                .await
                .is_none()
            {
                connection.close(UNAVAILABLE.into(), b"");
            }
        });
    }
}

async fn exchange(
    workspace: Weak<Workspace>,
    conn: Connection,
    id: String,
    send: &mut SendStream,
    mut recv: RecvStream,
) -> Option<()> {
    let bytes = timeout(READ, recv.read_to_end(65536)).await.ok()?.ok()?;
    let reply = tokio::task::spawn_blocking(move || {
        let desk = workspace.upgrade()?;
        let response = desk.phones.get()?.exchange(&desk, &conn, &id, &bytes)?;
        serde_json::to_vec(&response).ok()
    })
    .await
    .ok()??;
    timeout(WRITE, send.write_all(&reply)).await.ok()?.ok()?;
    send.finish().ok()
}
