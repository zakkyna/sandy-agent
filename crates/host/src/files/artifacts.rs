use sandy_core::ports::{Artifact, Artifacts};
use sha2::{Digest, Sha256};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Files {
    pub staging: PathBuf,
    pub objects: PathBuf,
    pub(crate) incoming: PathBuf,
    fail_flush: AtomicBool,
}
pub struct Staged {
    file: tempfile::NamedTempFile,
    artifact: Artifact,
}
fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub(crate) fn private_dir(path: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => {
            if let Some(parent) = path.parent() {
                File::open(parent)?.sync_all()?;
            }
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e),
    }
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::other("artifact directory must be private"));
    }
    Ok(())
}
impl Files {
    pub fn new(workspace: &Path) -> io::Result<Self> {
        let root = workspace.join("files");
        private_dir(&root)?;
        let staging = root.join("staging");
        let objects = root.join("objects");
        private_dir(&staging)?;
        private_dir(&objects)?;
        let incoming = root.join("incoming");
        private_dir(&incoming)?;
        Ok(Self {
            staging,
            objects,
            incoming,
            fail_flush: AtomicBool::new(false),
        })
    }
    pub fn fail_flush(&self, fail: bool) {
        self.fail_flush.store(fail, Ordering::SeqCst);
    }
    fn flush(&self, file: &File) -> io::Result<()> {
        if self.fail_flush.load(Ordering::SeqCst) {
            return Err(io::Error::other("injected flush failure"));
        }
        file.sync_all()?;
        #[cfg(target_os = "macos")]
        nix::fcntl::fcntl(file, nix::fcntl::FcntlArg::F_FULLFSYNC).map_err(io::Error::other)?;
        Ok(())
    }
}
impl Files {
    /// Stores a file of a backup, also over one that was damaged here.
    pub(crate) fn put_back(&self, staged: Staged) -> io::Result<()> {
        if self.open(&staged.artifact).is_err() {
            let target = self.objects.join(&staged.artifact.digest);
            staged.file.persist(target).map_err(|e| e.error)?;
            self.flush(&File::open(&self.objects)?)?;
        }
        Ok(())
    }
}
impl Artifacts for Files {
    type Staged = Staged;
    fn stage(&self, bytes: &[u8]) -> io::Result<Staged> {
        let mut file = tempfile::Builder::new()
            .prefix("stage-")
            .tempfile_in(&self.staging)?;
        file.write_all(bytes)?;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o400))?;
        self.flush(file.as_file())?;
        let artifact = Artifact {
            digest: digest(bytes),
            size: bytes.len() as u64,
        };
        let read = fs::read(file.path())?;
        if read.len() as u64 != artifact.size || digest(&read) != artifact.digest {
            return Err(io::Error::other("staged artifact mismatch"));
        }
        Ok(Staged { file, artifact })
    }
    fn promote(&self, staged: Staged) -> io::Result<Artifact> {
        let target = self.objects.join(&staged.artifact.digest);
        if target.exists() {
            self.open(&staged.artifact)?;
        } else {
            staged
                .file
                .persist_noclobber(&target)
                .map_err(|e| e.error)?;
        }
        self.flush(&File::open(&self.objects)?)?;
        Ok(staged.artifact)
    }
    fn open(&self, artifact: &Artifact) -> io::Result<Vec<u8>> {
        read_object(&self.objects, artifact)
    }
}

pub(crate) fn open_object(workspace: &Path, artifact: &Artifact) -> io::Result<Vec<u8>> {
    read_object(&workspace.join("files/objects"), artifact)
}

fn read_object(objects: &Path, artifact: &Artifact) -> io::Result<Vec<u8>> {
    if artifact.digest.len() != 64
        || !artifact
            .digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(io::Error::other("invalid digest"));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(objects.join(&artifact.digest))?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.permissions().mode() & 0o777 != 0o400 {
        return Err(io::Error::other("invalid artifact"));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    if bytes.len() as u64 != artifact.size || digest(&bytes) != artifact.digest {
        return Err(io::Error::other("artifact mismatch"));
    }
    Ok(bytes)
}
