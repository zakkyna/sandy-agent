use crate::store::Store;
use sandy_core::ports::{Clock, IdSource, Session, UnixMillis};
use sandy_core::protocol::{
    MessagePart, PROTOCOL, Query, RefusalCode, Reply, Request, decode_request,
};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub type OpenError = io::Error;

struct RandomIds;
impl IdSource for RandomIds {
    fn id(&self, prefix: &str) -> io::Result<String> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(io::Error::other)?;
        Ok(format!(
            "{prefix}{}",
            bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ))
    }
}

pub struct Workspace {
    opened_at: UnixMillis,
    clock: Box<dyn Clock + Send + Sync>,
    ids: Box<dyn IdSource>,
    closed: AtomicBool,
    store: Store,
    _lock: WorkspaceLock,
}

struct WorkspaceLock(File);

impl Drop for WorkspaceLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub fn open_workspace(
    directory: &Path,
    clock: impl Clock + Send + Sync + 'static,
) -> Result<Workspace, OpenError> {
    open_workspace_with_ids(directory, clock, RandomIds)
}

pub fn open_workspace_with_ids(
    directory: &Path,
    clock: impl Clock + Send + Sync + 'static,
    ids: impl IdSource + 'static,
) -> Result<Workspace, OpenError> {
    open_workspace_with_hook(directory, clock, ids, |_| {})
}

pub fn open_workspace_with_hook(
    directory: &Path,
    clock: impl Clock + Send + Sync + 'static,
    ids: impl IdSource + 'static,
    hook: impl Fn(&str) + Send + Sync + 'static,
) -> Result<Workspace, OpenError> {
    let mut builder = DirBuilder::new();
    builder.recursive(true).mode(0o700).create(directory)?;
    if !fs::metadata(directory)?.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            "workspace is not a directory",
        ));
    }
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(directory.join("host.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "workspace already running",
            ));
        }
        Err(std::fs::TryLockError::Error(error)) => return Err(error),
    }
    let state = directory.join("state");
    match DirBuilder::new().mode(0o700).create(&state) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let meta = fs::symlink_metadata(&state)?;
    if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::other("state directory must be private"));
    }
    let path = state.join("workspace.db");
    let db_file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(&path)?;
    if !db_file.metadata()?.is_file() || db_file.metadata()?.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::other("database must be private"));
    }
    let opened_at = clock.now();
    let new_ids = ids
        .id("ws_")
        .and_then(|workspace_id| ids.id("host_").map(|host_id| (workspace_id, host_id)));
    let store = Store::open(&path, opened_at, new_ids, Box::new(hook))?;
    Ok(Workspace {
        opened_at,
        clock: Box::new(clock),
        ids: Box::new(ids),
        closed: AtomicBool::new(false),
        store,
        _lock: WorkspaceLock(lock),
    })
}

impl Workspace {
    #[doc(hidden)]
    pub fn set_test_max_page_count(&self, pages: u32) -> io::Result<()> {
        self.store.set_test_max_page_count(pages)
    }
    pub fn opened_at(&self) -> UnixMillis {
        self.opened_at
    }
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }
    pub fn query(&self, session: &Session, query: Query) -> Reply {
        if self.closed.load(Ordering::SeqCst) {
            return Reply::refused(RefusalCode::Unavailable);
        }
        match query {
            Query::GetOverview { view_ref } => match self.store.overview(session, view_ref) {
                Ok(view) => Reply::Ok {
                    protocol: PROTOCOL,
                    view,
                },
                Err(code) => Reply::refused(code),
            },
            Query::GetReceipt { command_id } => match self.store.receipt(session, &command_id) {
                Ok(receipt) => Reply::Accepted {
                    protocol: PROTOCOL,
                    receipt,
                },
                Err(code) => Reply::refused(code),
            },
        }
    }
    pub fn submit(&self, session: &Session, bytes: &[u8]) -> Reply {
        if self.closed.load(Ordering::SeqCst) {
            return Reply::refused(RefusalCode::Unavailable);
        }
        match decode_request(bytes) {
            Ok(Request::Query(query)) => self.query(session, query),
            Ok(Request::SubmitMessage(request)) => {
                let ids = self
                    .ids
                    .id("msg_")
                    .and_then(|message| self.ids.id("chg_").map(|change| (message, change)));
                match self.store.submit(session, &request, ids, self.clock.now()) {
                    Ok(receipt) => Reply::Accepted {
                        protocol: PROTOCOL,
                        receipt,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Err(code) => Reply::refused(code),
        }
    }
    pub fn read_message(
        &self,
        session: &Session,
        id: &str,
    ) -> Result<Vec<MessagePart>, RefusalCode> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(RefusalCode::Unavailable);
        }
        self.store.read_message(session, id)
    }
}

pub use sandy_core::use_cases::attach_work::Interpretation;

impl Workspace {
    pub fn attach_work(
        &self,
        message_id: &str,
        interpretation: Interpretation,
    ) -> Result<(), RefusalCode> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(RefusalCode::Unavailable);
        }
        let count = match &interpretation {
            Interpretation::None => 0,
            Interpretation::Outcomes(outcomes) => outcomes.len(),
        };
        let change = self
            .ids
            .id("chg_")
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let ids = (0..count)
            .map(|_| Ok((self.ids.id("wrk_")?, self.ids.id("qst_")?)))
            .collect::<io::Result<Vec<_>>>()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        self.store
            .attach_work(message_id, interpretation, change, ids)
    }
}
