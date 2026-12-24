//! The smallest C entry point a Flutter app can call: two pinned endpoints exchange one byte
//! on loopback. It keeps the whole QUIC path linked, so the library size means something.

use crate::{ALPN, endpoint};
use iroh::{EndpointAddr, SecretKey};

async fn loopback() -> anyhow::Result<()> {
    let (host, phone) = (
        endpoint(SecretKey::generate()).await?,
        endpoint(SecretKey::generate()).await?,
    );
    let at = EndpointAddr::new(host.id()).with_ip_addr(host.bound_sockets()[0]);
    let accept = tokio::spawn(async move {
        let conn = host
            .accept()
            .await
            .ok_or_else(|| anyhow::anyhow!("closed"))?
            .await?;
        let (mut send, mut recv) = conn.accept_bi().await?;
        let mut byte = [0];
        recv.read_exact(&mut byte).await?;
        send.write_all(&byte).await?;
        send.finish()?;
        conn.closed().await;
        anyhow::Ok(())
    });
    let conn = phone.connect(at, ALPN).await?;
    let (mut send, mut recv) = conn.open_bi().await?;
    send.write_all(&[7]).await?;
    let mut byte = [0];
    recv.read_exact(&mut byte).await?;
    anyhow::ensure!(byte == [7], "wrong echo");
    conn.close(0u8.into(), b"done");
    accept.await?
}

/// Returns 0 when the exchange succeeds.
#[unsafe(no_mangle)]
pub extern "C" fn sandy_link_probe() -> i32 {
    let run = || tokio::runtime::Runtime::new()?.block_on(loopback());
    match run() {
        Ok(()) => 0,
        Err(_) => 1,
    }
}
