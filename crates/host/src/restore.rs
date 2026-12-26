//! Puts a backup in the place of the chat that is here now.
use crate::backup::{self, Refused};
use crate::files::artifacts::Files;
use crate::store::{self, Store};
use crate::workspace;
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags};
use sandy_core::ports::{Artifact, Artifacts, UnixMillis};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Far more than any file Sandy takes or makes. Each is held in memory once.
const LARGEST_FILE: u64 = 512 << 20;

#[derive(Deserialize)]
pub struct Info {
    format: u64,
    pub time: u64,
    pub messages: u64,
    pub files: u64,
    pub left_out: u64,
}

/// A backup that was read and checked, unpacked in a private folder that goes
/// away with it. Nothing in it is allowed anything or goes on by itself.
pub struct Prepared {
    folder: tempfile::TempDir,
    pub info: Info,
    files: Vec<Artifact>,
}

fn foreign<E>(_: E) -> Refused {
    Refused::NotABackup
}
fn damaged<E>(_: E) -> Refused {
    Refused::Damaged
}

/// Reads all of `source` and touches nothing else.
pub fn prepare(source: &Path) -> Result<Prepared, Refused> {
    let file = File::open(source).map_err(foreign)?;
    let mut zip = zip::ZipArchive::new(file).map_err(foreign)?;
    // One name twice: which of the two counts is not known.
    if zip.has_duplicate_names() || zip.index_for_name("sandy.json").is_none() {
        return Err(Refused::NotABackup);
    }
    // First, so that what a newer Sandy adds is not taken for something foreign.
    let info: Info = serde_json::from_slice(&read(&mut zip, "sandy.json")?).map_err(damaged)?;
    match info.format {
        1 => {}
        0 => return Err(Refused::NotABackup),
        _ => return Err(Refused::Newer),
    }
    let mut names = HashSet::new();
    let mut size = 0u64;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(foreign)?;
        let name = entry.name().map_err(foreign)?.into_owned();
        let object = name.strip_prefix("files/objects/");
        if !(name == "workspace.db"
            || name == "sandy.json"
            || object.is_some_and(|name| {
                name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            }))
        {
            return Err(Refused::NotABackup);
        }
        if object.is_some() && entry.size() > LARGEST_FILE {
            return Err(Refused::Damaged);
        }
        size = size.saturating_add(entry.size());
        names.insert(name);
    }
    if !names.contains("workspace.db") {
        return Err(Refused::NotABackup);
    }
    let folder = tempfile::Builder::new()
        .prefix("sandy-restore-")
        .tempdir()?;
    let disk = nix::sys::statvfs::statvfs(folder.path()).map_err(io::Error::from)?;
    if size > u64::from(disk.blocks_available()).saturating_mul(disk.fragment_size()) {
        return Err(Refused::CannotWrite);
    }

    let path = folder.path().join("workspace.db");
    {
        let mut entry = zip.by_name("workspace.db").map_err(damaged)?;
        let mut out = File::create_new(&path)?;
        let limit = entry.size();
        copy(&mut entry, &mut out, limit)?;
    }
    let mut db = Connection::open(&path)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;")?;
    whole(&db)?;
    let missing = || Err(io::Error::other("missing first schema"));
    store::migrate::migrate(&mut db, 0, missing()).map_err(backup::schema)?;
    store::quiet(&mut db, &backup::new_authority()?)?;
    let messages: i64 = db.query_row("SELECT count(*) FROM messages", [], |r| r.get(0))?;
    let named: Vec<(String, i64)> = db
        .prepare("SELECT digest,size FROM files UNION SELECT digest,size FROM inputs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    drop(db);

    // Every message can be shown.
    let store = Store::open(&path, UnixMillis(0), missing(), Box::new(|_| {})).map_err(damaged)?;
    let session = store.session().map_err(damaged)?;
    let mut shown = 0;
    for channel in &session.grants {
        shown += store.turns(&session, channel).map_err(damaged)?.len();
    }
    drop(store);

    let mut files = Vec::new();
    for (digest, size) in named {
        let size = size as u64;
        let name = format!("files/objects/{digest}");
        if !names.contains(&name) {
            continue;
        }
        let bytes = read(&mut zip, &name)?;
        if bytes.len() as u64 != size {
            continue;
        }
        if hex(&Sha256::digest(&bytes)) != digest {
            return Err(Refused::Damaged);
        }
        fs::write(folder.path().join(&digest), bytes)?;
        files.push(Artifact { digest, size });
    }
    if shown as i64 != messages
        || shown as u64 != info.messages
        || files.len() as u64 != info.files
        || files.len() + 2 != names.len()
    {
        return Err(Refused::Damaged);
    }
    Ok(Prepared {
        folder,
        info,
        files,
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn read(zip: &mut zip::ZipArchive<File>, name: &str) -> Result<Vec<u8>, Refused> {
    let mut entry = zip.by_name(name).map_err(damaged)?;
    let mut bytes = Vec::new();
    let limit = entry.size().min(LARGEST_FILE);
    copy(&mut entry, &mut bytes, limit)?;
    Ok(bytes)
}

/// An entry can hold more than it says.
fn copy(from: &mut impl Read, to: &mut impl Write, limit: u64) -> Result<(), Refused> {
    let mut left = limit;
    let mut buffer = [0; 65536];
    loop {
        let count = from.read(&mut buffer).map_err(damaged)?;
        if count == 0 {
            return Ok(());
        }
        left = left.checked_sub(count as u64).ok_or(Refused::Damaged)?;
        to.write_all(&buffer[..count])?;
    }
}

/// A database of Sandy with nothing broken in it and nothing added to it.
fn whole(db: &Connection) -> Result<(), Refused> {
    store::migrate::validate_whole(db).map_err(backup::schema)?;
    let found: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    let loose = db.prepare("PRAGMA foreign_key_check")?.exists([])?;
    if found != "ok" || loose {
        return Err(Refused::Damaged);
    }
    Ok(())
}

/// The messages in the chat that is here now, and which computer this is.
fn current(database: &Path) -> Result<(i64, String), Refused> {
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_secs(1))?;
    whole(&db)?;
    Ok(db.query_row(
        "SELECT (SELECT count(*) FROM messages),host_id FROM workspace",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

/// Ends the program that has the workspace and takes its place.
fn take(directory: &Path) -> Result<workspace::WorkspaceLock, Refused> {
    let until = Instant::now() + Duration::from_secs(10);
    let mut told = false;
    loop {
        match workspace::lock(directory) {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if !told {
                    told = crate::server::stop(&crate::server::holder(directory));
                }
                if Instant::now() >= until {
                    return Err(Refused::Busy);
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            lock => return Ok(lock?),
        }
    }
}

/// Whether the two paths name one file.
fn same(a: &Path, b: &Path) -> bool {
    let file = |path| fs::metadata(path).map(|meta| (meta.dev(), meta.ino())).ok();
    file(a).is_some_and(|a| Some(a) == file(b))
}

/// What is here now goes to `keep` first, as a backup of its own. Says whether
/// there was something to keep.
pub fn restore(
    directory: &Path,
    source: &Path,
    keep: Option<&Path>,
) -> Result<(Info, bool), Refused> {
    restore_with_hook(directory, source, keep, |_| {})
}

pub fn restore_with_hook(
    directory: &Path,
    source: &Path,
    keep: Option<&Path>,
    hook: impl Fn(&str),
) -> Result<(Info, bool), Refused> {
    if keep.is_some_and(|keep| same(source, keep)) {
        return Err(Refused::CannotWrite);
    }
    let Prepared {
        folder,
        info,
        files,
    } = prepare(source)?;
    let _lock = take(directory)?;
    let mut database = workspace::database(directory)?;
    let mut kept = false;
    let mut computer = None;
    if fs::metadata(&database)?.len() > 0 {
        match current(&database) {
            Ok((messages, id)) => {
                if messages > 0 {
                    backup::copy(directory, keep.ok_or(Refused::KeepAsNeeded)?)?;
                    kept = true;
                }
                computer = Some(id);
            }
            // It cannot be kept as a backup, so it stays beside the restored one.
            Err(Refused::Damaged) => {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis();
                fs::rename(
                    directory.join("state"),
                    directory.join(format!("state-broken-{now}")),
                )?;
                database = workspace::database(directory)?;
            }
            Err(refused) => return Err(refused),
        }
    }
    let restored = Connection::open(folder.path().join("workspace.db"))?;
    if let Some(id) = computer {
        restored.execute("UPDATE workspace SET host_id=?1", [id])?;
    }
    let objects = Files::new(directory)?;
    for file in &files {
        objects.put_back(objects.stage(&fs::read(folder.path().join(&file.digest))?)?)?;
    }
    hook("after_files");
    // The only moment of change: all of it, or nothing.
    let mut live = Connection::open(&database)?;
    live.execute_batch(
        "PRAGMA synchronous=FULL; PRAGMA fullfsync=ON; PRAGMA checkpoint_fullfsync=ON;",
    )?;
    if Backup::new(&restored, &mut live)?.step(-1)? != StepResult::Done {
        return Err(Refused::CannotWrite);
    }
    hook("after_swap");
    Ok((info, kept))
}
