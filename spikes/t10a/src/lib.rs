//! T10a spike: one bounded control stream and one transfer stream over iroh, peers pinned by key.
//! Loopback only: relay, address lookup and port mapping are all off.

mod ffi;

use anyhow::{Context, Result, ensure};
use iroh::endpoint::{Connection, QuicTransportConfig, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, PublicKey, RelayMode, SecretKey};
use sha2::{Digest, Sha256};
use std::net::SocketAddr;

pub const ALPN: &[u8] = b"sandy/t10a/0";
pub const CHUNK: usize = 64 * 1024;
/// Chunks the sender may have outstanding before it waits for a verified offset (512 KiB).
pub const WINDOW: usize = 8;
pub const FRAME_CAP: usize = 4096;

pub async fn endpoint(secret: SecretKey) -> Result<Endpoint> {
    let transport = QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(2u8.into())
        .stream_receive_window((1024u32 * 1024).into())
        .build();
    Ok(Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Disabled)
        .clear_address_lookup()
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")?
        .secret_key(secret)
        .alpns(vec![ALPN.to_vec()])
        .transport_config(transport)
        .bind()
        .await?)
}

pub async fn write_frame(send: &mut SendStream, text: &str) -> Result<()> {
    ensure!(text.len() <= FRAME_CAP, "frame too large");
    send.write_all(&(text.len() as u16).to_be_bytes()).await?;
    send.write_all(text.as_bytes()).await?;
    Ok(())
}

pub async fn read_frame(recv: &mut RecvStream) -> Result<String> {
    let mut len = [0; 2];
    recv.read_exact(&mut len).await?;
    let len = u16::from_be_bytes(len) as usize;
    ensure!(len <= FRAME_CAP, "frame too large");
    let mut body = vec![0; len];
    recv.read_exact(&mut body).await?;
    Ok(String::from_utf8(body)?)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// The phone side. `host` is the key pinned from the invitation; TLS fails for any other key.
pub struct Client {
    pub endpoint: Endpoint,
    pub conn: Connection,
    control: (SendStream, RecvStream),
}

impl Client {
    pub async fn connect(secret: SecretKey, host: PublicKey, at: SocketAddr) -> Result<Self> {
        let endpoint = endpoint(secret).await?;
        let conn = endpoint
            .connect(EndpointAddr::new(host).with_ip_addr(at), ALPN)
            .await?;
        let mut control = conn.open_bi().await?;
        control.0.set_priority(1)?;
        write_frame(&mut control.0, "control").await?;
        // A host that refuses our key closes the connection instead of answering.
        let hello = read_frame(&mut control.1).await.context("refused")?;
        ensure!(hello == "ready", "unexpected greeting");
        Ok(Self {
            endpoint,
            conn,
            control,
        })
    }

    /// Sends a command under a caller-chosen ID and returns the host's receipt.
    pub async fn command(&mut self, id: &str, verb: &str) -> Result<String> {
        write_frame(&mut self.control.0, &format!("{id} {verb}")).await?;
        read_frame(&mut self.control.1).await
    }
}

/// Opens the transfer stream and returns the offset the host has verified, after checking
/// that the host's prefix matches our bytes.
pub async fn open_transfer(
    conn: &Connection,
    name: &str,
    data: &[u8],
) -> Result<(SendStream, RecvStream, usize)> {
    let (mut send, mut recv) = conn.open_bi().await?;
    write_frame(&mut send, "transfer").await?;
    write_frame(
        &mut send,
        &format!("{name} {} {}", data.len(), hex(&sha(data))),
    )
    .await?;
    let reply = read_frame(&mut recv).await?;
    let (offset, prefix) = reply.split_once(' ').context("bad offset reply")?;
    let offset: usize = offset.parse()?;
    ensure!(
        offset <= data.len() && hex(&sha(&data[..offset])) == prefix,
        "prefix mismatch"
    );
    Ok((send, recv, offset))
}

pub async fn write_chunk_header(send: &mut SendStream, offset: usize, chunk: &[u8]) -> Result<()> {
    send.write_all(&(offset as u64).to_be_bytes()).await?;
    send.write_all(&(chunk.len() as u32).to_be_bytes()).await?;
    send.write_all(&sha(chunk)).await?;
    Ok(())
}

/// Sends from `from` up to `until`, never more than WINDOW chunks unacknowledged.
/// `on_ack` sees every verified offset and the number of chunks still in flight.
pub async fn send_range(
    send: &mut SendStream,
    recv: &mut RecvStream,
    data: &[u8],
    from: usize,
    until: usize,
    mut on_ack: impl FnMut(usize, usize),
) -> Result<usize> {
    let (mut sent, mut acked, mut in_flight) = (from, from, 0);
    while acked < until {
        while sent < until && in_flight < WINDOW {
            let chunk = &data[sent..(sent + CHUNK).min(data.len())];
            write_chunk_header(send, sent, chunk).await?;
            send.write_all(chunk).await?;
            sent += chunk.len();
            in_flight += 1;
        }
        acked = read_frame(recv).await?.parse()?;
        in_flight -= 1;
        on_ack(acked, in_flight);
    }
    Ok(acked)
}
