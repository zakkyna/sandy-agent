//! Puts a backup in the place of the chat that is here now.
use crate::backup::{self, Refused, Saved, private_folder};
use crate::files::artifacts::Files;
use crate::store::{self, Store};
use crate::workspace;
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags, params};
use sandy_core::ports::{Artifact, Artifacts, UnixMillis};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};
use tempfile::TempDir;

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
    folder: TempDir,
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
    let mut file = File::open(source).map_err(|_| Refused::CannotRead)?;
    let mut start = [0; 4];
    // The list of what is in it stands at the end, so a file that was cut off has
    // only the start of one.
    let begun = file.read_exact(&mut start).is_ok() && start == *b"PK\x03\x04";
    let mut zip = zip::ZipArchive::new(file).map_err(|_| match begun {
        true => Refused::Damaged,
        false => Refused::NotABackup,
    })?;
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
    backup::clear_left_behind(None);
    let folder = private_folder(&std::env::temp_dir(), "sandy-restore-")?;
    let disk = nix::sys::statvfs::statvfs(folder.path()).map_err(io::Error::from)?;
    // 32 bits on a Mac, 64 on Linux.
    #[allow(clippy::useless_conversion)]
    let blocks = u64::from(disk.blocks_available());
    if size > blocks.saturating_mul(disk.fragment_size()) {
        return Err(Refused::NoRoom);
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
    // Each becomes the name of a file or a folder of Sandy.
    let paths: Vec<String> = db
        .prepare("SELECT id FROM work UNION ALL SELECT name FROM files UNION ALL SELECT digest FROM files UNION ALL SELECT digest FROM inputs")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let folders: Vec<String> = db
        .prepare("SELECT folder FROM files WHERE folder<>''")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if !paths.iter().all(|name| stays(name))
        || !folders.iter().flat_map(|path| path.split('/')).all(stays)
    {
        return Err(Refused::Damaged);
    }
    drop(db);

    // Every message can be shown.
    let store = Store::open(&path, UnixMillis(0), missing(), Box::new(|_| {})).map_err(damaged)?;
    let session = store.session().map_err(damaged)?;
    let (_, shown) = store.turns(&session, "general").map_err(damaged)?;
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
    if shown.len() as i64 != messages
        || shown.len() as u64 != info.messages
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

/// Whether a file of this name lies in the folder it is put in.
fn stays(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\0'])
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
    whole(&db).map_err(Refused::here)?;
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

pub struct Restored {
    pub info: Info,
    /// What went to the file named for the chat that was here.
    pub kept: Option<Saved>,
    /// The files that could not go to that file: those in `set_aside`, and those
    /// that are not here any more.
    pub kept_left_out: usize,
    pub kept_gone: usize,
    /// The folder in the workspace with what could not go there: a chat that is
    /// too damaged, or files that are not as they were.
    pub set_aside: Option<String>,
}

/// What is here now goes to `keep` first, as a backup of its own.
pub fn restore(directory: &Path, source: &Path, keep: Option<&Path>) -> Result<Restored, Refused> {
    restore_with_hook(directory, source, keep, |_| {})
}

pub fn restore_with_hook(
    directory: &Path,
    source: &Path,
    keep: Option<&Path>,
    hook: impl Fn(&str),
) -> Result<Restored, Refused> {
    let Prepared {
        folder,
        mut info,
        files,
    } = prepare(source)?;
    let _lock = take(directory)?;
    let database = workspace::database(directory)?;
    let objects = Files::new(directory)?;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with(UNFINISHED) {
            fs::remove_dir_all(entry.path())?;
        }
    }
    let mut kept = None;
    let mut kept_left_out = 0;
    let mut kept_gone = 0;
    let mut computer = None;
    let mut gone = Vec::new();
    let mut removed = Vec::new();
    let mut remembered = Vec::new();
    let mut noted = Vec::new();
    let mut brought = Vec::new();
    let mut plugged = Vec::new();
    let mut aside = None;
    let mut fresh = None;
    if fs::metadata(&database)?.len() > 0 {
        match current(&database) {
            Ok((messages, id)) => {
                if messages > 0 {
                    let keep = keep.ok_or(Refused::KeepAsNeeded)?;
                    let saved = backup::copy(directory, keep, false)?;
                    if !saved.left_out.is_empty() {
                        let names = saved.left_out.iter().map(OsString::from).collect();
                        (aside, kept_left_out, kept_gone) =
                            second_names(directory, DAMAGED, names)?;
                    }
                    kept = Some(saved);
                }
                computer = Some(id);
                gone = deleted(&database)?;
                removed = removed_ways(&database)?;
                remembered = memory(&database)?;
                noted = notes(&database)?;
                brought = skills(&database)?;
                plugged = plugins(&database)?;
            }
            // Sandy may still show it, so all of it stays.
            Err(Refused::Damaged) => {
                let names = fs::read_dir(directory.join(OBJECTS))?
                    .map(|object| Ok(object?.file_name()))
                    .collect::<io::Result<_>>()?;
                aside = second_names(directory, UNFINISHED, names)?.0;
                fresh = Some(private_folder(directory, UNFINISHED)?);
                gone = deleted(&database).unwrap_or_default();
                removed = removed_ways(&database).unwrap_or_default();
                remembered = memory(&database).unwrap_or_default();
                noted = notes(&database).unwrap_or_default();
                brought = skills(&database).unwrap_or_default();
                plugged = plugins(&database).unwrap_or_default();
            }
            Err(refused) => return Err(refused),
        }
    }
    let mut restored = Connection::open(folder.path().join("workspace.db"))?;
    let live = computer.as_ref().map(|_| database.as_path());
    if let Some(id) = computer {
        restored.execute("UPDATE workspace SET host_id=?1", [id])?;
    }
    stay_deleted(&mut restored, &gone, &removed)?;
    for (source, text, at) in remembered {
        restored.execute(
            "INSERT INTO memory(source,text,at) VALUES(?1,?2,?3)
             ON CONFLICT(source) DO UPDATE SET text=excluded.text, at=excluded.at
             WHERE excluded.at>at",
            params![source, text, at],
        )?;
    }
    for (id, message, text, at) in noted {
        restored.execute(
            "INSERT INTO remembered(id,message_id,text,at)
             VALUES(?1,(SELECT id FROM messages WHERE id=?2),?3,?4)
             ON CONFLICT(id) DO UPDATE SET message_id=excluded.message_id, text=excluded.text, at=excluded.at
             WHERE excluded.at>at",
            params![id, message, text, at],
        )?;
    }
    for (name, about, pack, at) in brought {
        restored.execute(
            "INSERT INTO skills(name,about,pack,at) VALUES(?1,?2,?3,?4)
             ON CONFLICT(name) DO UPDATE SET about=excluded.about, pack=excluded.pack, at=excluded.at
             WHERE excluded.at>at",
            params![name, about, pack, at],
        )?;
    }
    for (name, about, holds, connects, pack, at) in plugged {
        restored.execute(
            "INSERT INTO plugins(name,about,holds,connects,pack,at) VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(name) DO UPDATE SET about=excluded.about, holds=excluded.holds, connects=excluded.connects, pack=excluded.pack, at=excluded.at
             WHERE excluded.at>at",
            params![name, about, holds, connects, pack, at],
        )?;
    }
    store::sends::restore_history(directory, live, &mut restored)
        .map_err(|_| Refused::CannotWrite)?;
    let messages: i64 = restored.query_row("SELECT count(*) FROM messages", [], |r| r.get(0))?;
    info.messages = messages as u64;
    for file in &files {
        let named = "SELECT EXISTS(SELECT 1 FROM files WHERE digest=?1) OR EXISTS(SELECT 1 FROM inputs WHERE digest=?1)";
        if !restored.query_row(named, [&file.digest], |r| r.get(0))? {
            info.files -= 1;
            continue;
        }
        objects.put_back(objects.stage(&fs::read(folder.path().join(&file.digest))?)?)?;
    }
    hook("after_files");
    // The only moment of change: all of it, or nothing. Over a damaged database
    // the new one is written beside it first.
    let written = match &fresh {
        Some(fresh) => workspace::database(fresh.path())?,
        None => database.clone(),
    };
    let mut live = Connection::open(&written)?;
    live.execute_batch(
        "PRAGMA synchronous=FULL; PRAGMA fullfsync=ON; PRAGMA checkpoint_fullfsync=ON;",
    )?;
    if Backup::new(&restored, &mut live)?.step(-1)? != StepResult::Done {
        return Err(Refused::CannotWrite);
    }
    drop(live);
    let mut set_aside = None;
    if let Some(aside) = aside {
        let name = aside.path().file_name().unwrap_or_default();
        let name = name.to_string_lossy().replace(UNFINISHED, DAMAGED);
        let state = directory.join("state");
        if fresh.is_some() {
            let copy = aside.path().join("state");
            fs::create_dir(&copy)?;
            for entry in fs::read_dir(&state)? {
                let entry = entry?;
                fs::hard_link(entry.path(), copy.join(entry.file_name()))?;
            }
            File::open(&copy)?.sync_all()?;
            File::open(aside.path())?.sync_all()?;
        }
        // Before the damaged one goes, because then this is the only copy.
        fs::rename(aside.keep(), directory.join(&name))?;
        File::open(directory)?.sync_all()?;
        if fresh.is_some() {
            // What belongs to the damaged one must not be read into the new one.
            for entry in fs::read_dir(&state)? {
                let path = entry?.path();
                if path != database {
                    fs::remove_file(path)?;
                }
            }
            hook("before_swap");
            fs::rename(&written, &database)?;
            File::open(&state)?.sync_all()?;
        }
        set_aside = Some(name);
    }
    hook("after_swap");
    Ok(Restored {
        info,
        kept,
        kept_left_out,
        kept_gone,
        set_aside,
    })
}

/// The requests the person deleted here, with when.
fn deleted(database: &Path) -> rusqlite::Result<Vec<(String, String, i64)>> {
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let table = "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='forgotten')";
    // A chat of an older Sandy has no such list.
    if !db.query_row(table, [], |r| r.get(0))? {
        return Ok(Vec::new());
    }
    db.prepare("SELECT id,client_message_id,at FROM forgotten")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect()
}

/// The ways the person removed or replaced here: ids only.
fn removed_ways(database: &Path) -> rusqlite::Result<Vec<String>> {
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let table = "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='deleted_ways')";
    // A chat of an older Sandy has no such list.
    if !db.query_row(table, [], |r| r.get(0))? {
        return Ok(Vec::new());
    }
    db.prepare("SELECT id FROM deleted_ways")?
        .query_map([], |r| r.get(0))?
        .collect()
}

/// What Sandy remembers here, and since when. The newer one stays, so an older
/// backup neither undoes a change nor brings back what was forgotten.
fn memory(database: &Path) -> rusqlite::Result<Vec<(String, String, i64)>> {
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let table = "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='memory')";
    if !db.query_row(table, [], |r| r.get(0))? {
        return Ok(Vec::new());
    }
    db.prepare("SELECT source,text,at FROM memory")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect()
}

/// What Sandy noted here, by the same rule. One whose request is not in the backup
/// stays without it.
type Note = (String, Option<String>, String, i64);
fn notes(database: &Path) -> rusqlite::Result<Vec<Note>> {
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let table = "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='remembered')";
    if !db.query_row(table, [], |r| r.get(0))? {
        return Ok(Vec::new());
    }
    db.prepare("SELECT id,message_id,text,at FROM remembered")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect()
}

/// The skills brought here or taken away again, by the same rule.
type Brought = (String, String, Option<Vec<u8>>, i64);
fn skills(database: &Path) -> rusqlite::Result<Vec<Brought>> {
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let table = "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='skills')";
    if !db.query_row(table, [], |r| r.get(0))? {
        return Ok(Vec::new());
    }
    db.prepare("SELECT name,about,pack,at FROM skills")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect()
}

/// The plugins, by the same rule.
type Plugged = (String, String, String, String, Option<Vec<u8>>, i64);
fn plugins(database: &Path) -> rusqlite::Result<Vec<Plugged>> {
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let table = "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='plugins')";
    if !db.query_row(table, [], |r| r.get(0))? {
        return Ok(Vec::new());
    }
    // An older one says nothing of connections.
    let says = "SELECT EXISTS(SELECT 1 FROM pragma_table_info('plugins') WHERE name='connects')";
    let says: bool = db.query_row(says, [], |r| r.get(0))?;
    let connects = if says { "connects" } else { "'[]'" };
    let all = format!("SELECT name,about,holds,{connects},pack,at FROM plugins");
    db.prepare(&all)?
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect()
}

/// Deleted requests and ways do not come back with an older backup.
fn stay_deleted(
    restored: &mut Connection,
    gone: &[(String, String, i64)],
    removed: &[String],
) -> rusqlite::Result<()> {
    // The whole of it is copied from here on, with the pages nothing names.
    restored.execute_batch("PRAGMA secure_delete=ON; PRAGMA foreign_keys=ON;")?;
    let tx = restored.transaction()?;
    for (id, client, at) in gone {
        crate::store::remove(&tx, id, UnixMillis(*at as u64))?;
        tx.execute(
            "INSERT OR IGNORE INTO forgotten(id,client_message_id,at) VALUES(?1,?2,?3)",
            params![id, client, at],
        )?;
    }
    for id in removed {
        tx.execute("DELETE FROM ways WHERE id=?1", [id])?;
        tx.execute("INSERT OR IGNORE INTO deleted_ways(id) VALUES(?1)", [id])?;
    }
    tx.commit()
}

const OBJECTS: &str = "files/objects";
/// What such a folder of the workspace begins with. It is never removed: it can
/// hold the only copy.
const DAMAGED: &str = "damaged-";
/// While the restored database is written into it. One that a killed restore left
/// holds nothing that is not elsewhere too.
const UNFINISHED: &str = "restored-";

/// A folder of the workspace with a second name for each of these files that is
/// there. That takes no room, and Sandy removes the first names when it starts,
/// because the restored database does not name them.
fn second_names(
    directory: &Path,
    prefix: &str,
    mut names: Vec<OsString>,
) -> io::Result<(Option<TempDir>, usize, usize)> {
    let aside = private_folder(directory, prefix)?;
    let files = aside.path().join("files");
    fs::create_dir(&files)?;
    let mut any = prefix == UNFINISHED;
    let mut kept = 0;
    let mut gone = 0;
    // One digest can be named with several sizes.
    names.sort();
    names.dedup();
    for name in names {
        match fs::hard_link(directory.join(OBJECTS).join(&name), files.join(&name)) {
            Ok(()) => {
                any = true;
                kept += 1;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => gone += 1,
            Err(error) => return Err(error),
        }
    }
    Ok((any.then_some(aside), kept, gone))
}
