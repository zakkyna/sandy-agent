//! The computer side of the spike. Usage: t10a-host <state-dir> <allowed-phone-key>
//! The host secret key arrives as hex in T10A_HOST_SECRET (spike only, not a storage design).

use anyhow::{Context, Result, ensure};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::{PublicKey, SecretKey};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use t10a_spike::*;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().context("state dir")?);
    let allowed: PublicKey = args.next().context("allowed key")?.parse()?;
    let secret: SecretKey = std::env::var("T10A_HOST_SECRET")?.parse()?;
    fs::create_dir_all(&dir)?;
    let endpoint = endpoint(secret).await?;
    println!("listening {}", endpoint.bound_sockets()[0]);
    let receipts = Arc::new(Mutex::new(()));
    while let Some(incoming) = endpoint.accept().await {
        let (dir, receipts) = (dir.clone(), receipts.clone());
        tokio::spawn(async move {
            let conn = incoming.await?;
            if conn.remote_id() != allowed {
                eprintln!("refused {}", conn.remote_id());
                conn.close(1u8.into(), b"unknown device");
                return anyhow::Ok(());
            }
            while let Ok((send, mut recv)) = conn.accept_bi().await {
                let (dir, receipts, conn) = (dir.clone(), receipts.clone(), conn.clone());
                tokio::spawn(async move {
                    match read_frame(&mut recv).await?.as_str() {
                        "control" => control(conn, send, recv, &dir, &receipts).await,
                        "transfer" => transfer(send, recv, &dir).await,
                        _ => anyhow::bail!("unknown channel"),
                    }
                });
            }
            Ok(())
        });
    }
    Ok(())
}

/// Returns the stored receipt for `id`, or commits a new one. One line per applied command.
fn commit(dir: &Path, lock: &Mutex<()>, id: &str, verb: &str) -> Result<String> {
    let _guard = lock.lock().unwrap();
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(dir.join("receipts.log"))?;
    let mut log = Vec::new();
    file.read_to_end(&mut log)?;
    // A stop during a write leaves a line without its end. Nobody was told about it, so drop it.
    log.truncate(
        log.iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |end| end + 1),
    );
    file.set_len(log.len() as u64)?;
    let log = String::from_utf8(log)?;
    let known = log.lines().find(|l| l.split(' ').next() == Some(id));
    let line = known.map_or_else(
        || format!("{id} {verb} applied-{}", log.lines().count() + 1),
        str::to_string,
    );
    if known.is_none() {
        writeln!(file, "{line}")?;
    }
    // A record found after a restart may have missed its own sync.
    file.sync_all()?;
    Ok(line)
}

async fn control(
    conn: Connection,
    mut send: SendStream,
    mut recv: RecvStream,
    dir: &Path,
    lock: &Mutex<()>,
) -> Result<()> {
    send.set_priority(1)?;
    write_frame(&mut send, "ready").await?;
    loop {
        let frame = read_frame(&mut recv).await?;
        let mut words = frame.split(' ');
        let id = words.next().context("id")?;
        let verb = words.next().context("verb")?;
        let receipt = commit(dir, lock, id, verb)?;
        // Fault injection: the command is committed and the reply is lost.
        if words.next() == Some("drop-reply") {
            conn.close(2u8.into(), b"injected loss");
            return Ok(());
        }
        write_frame(&mut send, &receipt).await?;
    }
}

async fn transfer(mut send: SendStream, mut recv: RecvStream, dir: &Path) -> Result<()> {
    let header = read_frame(&mut recv).await?;
    let mut words = header.split(' ');
    let name = words.next().context("name")?;
    ensure!(
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric()),
        "bad name"
    );
    let total: usize = words.next().context("total")?.parse()?;
    ensure!(total <= 64 * 1024 * 1024, "over the size cap");
    let digest = words.next().context("digest")?;
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(dir.join(format!("{name}.part")))?;
    // Only whole chunks count. A torn tail is cut off and sent again.
    let length = file.metadata()?.len() as usize;
    let mut offset = if length >= total {
        total
    } else {
        length - length % CHUNK
    };
    file.set_len(offset as u64)?;
    let mut prefix = vec![0; offset];
    file.read_exact_at(&mut prefix, 0)?;
    write_frame(&mut send, &format!("{offset} {}", hex(&sha(&prefix)))).await?;
    let mut chunk = vec![0; CHUNK];
    while offset < total {
        let mut head = [0; 44];
        recv.read_exact(&mut head).await?;
        let at = u64::from_be_bytes(head[..8].try_into()?) as usize;
        let len = u32::from_be_bytes(head[8..12].try_into()?) as usize;
        ensure!(
            at == offset && len == CHUNK.min(total - offset),
            "unexpected chunk"
        );
        recv.read_exact(&mut chunk[..len]).await?;
        ensure!(sha(&chunk[..len]) == head[12..], "chunk digest mismatch");
        store(&file, &chunk[..len], offset)?;
        offset += len;
        write_frame(&mut send, &offset.to_string()).await?;
    }
    let mut all = vec![0; total];
    File::open(dir.join(format!("{name}.part")))?.read_exact_at(&mut all, 0)?;
    ensure!(hex(&sha(&all)) == digest, "file digest mismatch");
    write_frame(&mut send, "complete").await?;
    send.finish()?;
    send.stopped().await?;
    Ok(())
}

/// The offset is acknowledged only after the chunk is on disk.
fn store(file: &File, chunk: &[u8], offset: usize) -> Result<()> {
    file.write_all_at(chunk, offset as u64)?;
    file.sync_data()?;
    Ok(())
}
