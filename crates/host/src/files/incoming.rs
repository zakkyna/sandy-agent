//! Partial uploads. They are private files that nothing executes, unpacks or
//! parses, named by the host.
use crate::files::artifacts::Files;
use sandy_core::ports::UnixMillis;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::time::Duration;

pub(crate) struct Partial {
    file: File,
    path: PathBuf,
}

impl Files {
    pub(crate) fn partial(&self, name: &str) -> io::Result<Partial> {
        let path = self.incoming.join(name);
        let file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .mode(0o600)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(&path)?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::other("partial upload must be private"));
        }
        Ok(Partial { file, path })
    }
    /// Removes uploads that nobody has touched for longer than `age`.
    pub(crate) fn remove_stale_partials(&self, now: UnixMillis, age: Duration) -> io::Result<()> {
        for entry in fs::read_dir(&self.incoming)? {
            let path = entry?.path();
            let meta = fs::symlink_metadata(&path)?;
            let modified = meta
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_millis();
            if meta.is_file() && modified.saturating_add(age.as_millis()) < u128::from(now.0) {
                fs::remove_file(&path)?;
            }
        }
        Ok(())
    }
}

impl Partial {
    pub(crate) fn len(&self) -> io::Result<u64> {
        Ok(self.file.metadata()?.len())
    }
    /// Adds a chunk, or leaves the file as it was.
    pub(crate) fn append(&mut self, data: &[u8]) -> io::Result<()> {
        let before = self.len()?;
        self.file.write_all(data).inspect_err(|_| {
            let _ = self.file.set_len(before);
        })
    }
    pub(crate) fn read(&mut self) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.file.rewind()?;
        self.file.read_to_end(&mut bytes)?;
        Ok(bytes)
    }
    pub(crate) fn remove(self) -> io::Result<()> {
        fs::remove_file(self.path)
    }
}
