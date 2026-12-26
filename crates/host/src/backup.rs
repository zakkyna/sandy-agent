use rusqlite::{Connection, OpenFlags};
use sandy_core::ports::Artifact;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::time::Duration;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

#[derive(Serialize)]
pub struct Counts {
    pub messages: u64,
    pub files: u64,
    pub left_out: u64,
}

/// Why nothing was saved or restored.
#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Refused {
    NoWorkspace,
    NotABackup,
    Damaged,
    Newer,
    CannotWrite,
    CannotRead,
    /// The disk is full.
    NoRoom,
    /// The program that has the workspace does not end.
    Busy,
    /// There are messages here, and no file was named to keep them in.
    KeepAsNeeded,
    /// The file to keep them in is there already, perhaps as the only copy of
    /// another chat.
    KeepExists,
}
impl From<io::Error> for Refused {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::NoRoom,
            _ => Self::CannotWrite,
        }
    }
}
impl From<zip::result::ZipError> for Refused {
    fn from(error: zip::result::ZipError) -> Self {
        match error {
            zip::result::ZipError::Io(error) => error.into(),
            _ => Self::CannotWrite,
        }
    }
}
impl From<serde_json::Error> for Refused {
    fn from(error: serde_json::Error) -> Self {
        io::Error::from(error).into()
    }
}
/// Not ours or not whole is damaged. A full disk or a busy file is not.
fn sqlite(error: &rusqlite::Error) -> Refused {
    use rusqlite::ErrorCode::{DatabaseCorrupt, DiskFull, NotADatabase, Unknown};
    match error.sqlite_error_code() {
        Some(DiskFull) => Refused::NoRoom,
        Some(NotADatabase | DatabaseCorrupt | Unknown) | None => Refused::Damaged,
        _ => Refused::CannotWrite,
    }
}
impl From<rusqlite::Error> for Refused {
    fn from(error: rusqlite::Error) -> Self {
        sqlite(&error)
    }
}
pub(crate) fn schema(error: io::Error) -> Refused {
    match error.get_ref() {
        Some(e) if e.is::<crate::store::Newer>() => Refused::Newer,
        Some(e) => e.downcast_ref().map_or(Refused::Damaged, sqlite),
        None => Refused::Damaged,
    }
}

/// One that no request from before was made for.
pub(crate) fn new_authority() -> io::Result<String> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(io::Error::other)?;
    Ok(random.iter().map(|b| format!("{b:02x}")).collect())
}

/// A folder that only this user can look into. It goes away with the value.
pub(crate) fn private_folder(inside: &Path, prefix: &str) -> io::Result<TempDir> {
    tempfile::Builder::new()
        .prefix(prefix)
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(inside)
}

/// Removes the unfinished copies of the chat that a killed save or restore left
/// here. Neither takes anywhere near a day.
pub(crate) fn clear_left_behind(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = ["sandy-backup-", "sandy-restore-", ".sandy-backup-"]
            .iter()
            .any(|prefix| name.strip_prefix(prefix).is_some_and(|end| end.len() == 6));
        let Ok(meta) = entry.metadata() else { continue };
        let age = meta.modified().ok().and_then(|at| at.elapsed().ok());
        if ours && age.is_some_and(|age| age > Duration::from_secs(24 * 60 * 60)) {
            let _ = if meta.is_dir() {
                fs::remove_dir_all(entry.path())
            } else {
                fs::remove_file(entry.path())
            };
        }
    }
}

pub fn copy(workspace: &Path, target: &Path) -> Result<Counts, Refused> {
    let source = workspace.join("state/workspace.db");
    if !source.is_file() {
        return Err(Refused::NoWorkspace);
    }
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if fs::canonicalize(parent)?.starts_with(fs::canonicalize(workspace)?) {
        return Err(Refused::CannotWrite);
    }
    clear_left_behind(parent);
    clear_left_behind(&std::env::temp_dir());
    let mut output = tempfile::Builder::new()
        .prefix(".sandy-backup-")
        .tempfile_in(parent)?;
    let scratch = private_folder(&std::env::temp_dir(), "sandy-backup-")?;
    let snapshot = scratch.path().join("workspace.db");
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&snapshot)?;
    let live = Connection::open_with_flags(&source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    live.busy_timeout(Duration::from_secs(5))?;
    live.execute("VACUUM INTO ?1", [snapshot.to_string_lossy().as_ref()])?;
    fs::set_permissions(&snapshot, fs::Permissions::from_mode(0o600))?;
    let mut db = Connection::open(&snapshot)?;
    db.pragma_update(None, "foreign_keys", true)?;
    crate::store::migrate::validate(&db).map_err(schema)?;
    crate::store::migrate::migrate(&mut db, 0, Err(io::Error::other("missing first schema")))
        .map_err(schema)?;
    crate::store::quiet(&mut db, &new_authority()?)?;
    let messages: i64 = db.query_row("SELECT count(*) FROM messages", [], |r| r.get(0))?;
    let named: Vec<(String, i64)> = {
        let mut stmt =
            db.prepare("SELECT digest,size FROM files UNION SELECT digest,size FROM inputs")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    drop(db);
    let mut entries = HashSet::from(["workspace.db".to_string(), "sandy.json".to_string()]);
    let mut archive = zip::ZipWriter::new(output.as_file_mut());
    let options = SimpleFileOptions::default().unix_permissions(0o600);
    archive.start_file("workspace.db", options)?;
    io::copy(&mut File::open(&snapshot)?, &mut archive)?;
    let mut counts = Counts {
        messages: messages as u64,
        files: 0,
        left_out: 0,
    };
    for (digest, size) in named {
        let artifact = Artifact {
            digest: digest.clone(),
            size: size as u64,
        };
        match crate::files::artifacts::open_object(workspace, &artifact) {
            Ok(bytes) => {
                let name = format!("files/objects/{digest}");
                if !entries.insert(name.clone()) {
                    return Err(Refused::Damaged);
                }
                archive.start_file(name, options)?;
                archive.write_all(&bytes)?;
                counts.files += 1;
            }
            Err(_) => counts.left_out += 1,
        }
    }
    archive.start_file("sandy.json", options)?;
    serde_json::to_writer(
        &mut archive,
        &serde_json::json!({"format":1,"time":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs(),"messages":counts.messages,"files":counts.files,"left_out":counts.left_out}),
    )?;
    archive.finish()?;
    output.as_file().sync_all()?;
    // The workspace was whole when it was read, so what does not come back here
    // was not written well.
    let mut zip = zip::ZipArchive::new(output.reopen()?)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name()?.to_string();
        if !entries.remove(&name) {
            return Err(Refused::CannotWrite);
        }
        if let Some(expected) = name.strip_prefix("files/objects/") {
            let mut hash = Sha256::new();
            let mut buffer = [0u8; 65536];
            loop {
                let count = entry.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                hash.update(&buffer[..count]);
            }
            let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if actual != expected {
                return Err(Refused::CannotWrite);
            }
        } else if name == "workspace.db" {
            let check = scratch.path().join("checked.db");
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&check)?;
            io::copy(&mut entry, &mut f)?;
            let db = Connection::open_with_flags(check, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let result: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
            if result != "ok" {
                return Err(Refused::Damaged);
            }
        } else {
            io::copy(&mut entry, &mut io::sink())?;
        }
    }
    if !entries.is_empty() {
        return Err(Refused::CannotWrite);
    }
    drop(zip);
    output.persist(target).map_err(|e| e.error)?;
    // Some removable and network drives do not support syncing folders; the file itself is already synced.
    let _ = File::open(parent).and_then(|folder| folder.sync_all());
    Ok(counts)
}
