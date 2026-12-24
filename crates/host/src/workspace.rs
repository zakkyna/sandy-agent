use crate::files::artifacts::Files;
use crate::store::{Store, shown_revision};
use sandy_core::ports::Artifacts;
use sandy_core::ports::{Clock, IdSource, Session, UnixMillis};
use sandy_core::protocol::{
    MessagePart, PROTOCOL, Query, RefusalCode, Reply, Request, decode_request,
};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::Mutex;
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
    pub(crate) clock: Box<dyn Clock + Send + Sync>,
    pub(crate) ids: Box<dyn IdSource>,
    pub(crate) closed: AtomicBool,
    pub(crate) store: Store,
    pub(crate) files: Files,
    pub(crate) artifact_lock: Mutex<()>,
    /// Leases to give up, kept until storage accepts the write.
    pub(crate) orphaned: Mutex<Vec<(String, u64)>>,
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
    let files = Files::new(directory)?;
    Ok(Workspace {
        opened_at,
        clock: Box::new(clock),
        ids: Box::new(ids),
        closed: AtomicBool::new(false),
        store,
        files,
        artifact_lock: Mutex::new(()),
        orphaned: Mutex::new(Vec::new()),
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
            Query::OpenResult { result_id, version } => {
                match self.result_bytes(session, &result_id, &version) {
                    Ok((result, _)) => Reply::Result {
                        protocol: PROTOCOL,
                        result,
                    },
                    Err(_) => Reply::refused(RefusalCode::Unavailable),
                }
            }
            Query::ReadArtifact {
                result_id,
                version,
                offset,
                length,
            } => match self.result_bytes(session, &result_id, &version) {
                Ok((_, bytes)) if length <= 32768 && offset <= bytes.len() as u64 => {
                    let start = offset as usize;
                    let end = start.saturating_add(length as usize).min(bytes.len());
                    Reply::Artifact {
                        protocol: PROTOCOL,
                        data: base64(&bytes[start..end]),
                    }
                }
                _ => Reply::refused(RefusalCode::Unavailable),
            },
            Query::GetOverview { view_ref } => {
                let view = self
                    .store
                    .overview(session, view_ref, self.clock.now())
                    .and_then(|mut view| {
                        for result in &mut view.results {
                            let id = result["resultId"].as_str().unwrap_or_default().to_owned();
                            let version = result["version"].as_str().unwrap_or_default().to_owned();
                            *result = match self.result_bytes(session, &id, &version) {
                                Ok((value, _)) => value,
                                Err(_) => {
                                    serde_json::json!({"resultId":id,"version":version,"status":"unavailable"})
                                }
                            };
                        }
                        // Last, so that a result going old or losing its file moves it.
                        view.revision = shown_revision(&view)?;
                        Ok(view)
                    });
                match view {
                    Ok(view) => Reply::Ok {
                        protocol: PROTOCOL,
                        view,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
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
            Ok(Request::EditQueued(request)) => {
                let ids = self
                    .ids
                    .id("chg_")
                    .and_then(|change| self.ids.id("wrk_").map(|work| (change, work)));
                self.store
                    .edit_queued(session, &request, ids, self.clock.now())
            }
            Ok(Request::AnswerDecision(request)) => match self.store.answer_decision(
                session,
                &request,
                self.ids.id("chg_"),
                self.clock.now(),
            ) {
                Ok(receipt) => Reply::Accepted {
                    protocol: PROTOCOL,
                    receipt,
                },
                Err(RefusalCode::Conflict) => self
                    .store
                    .decision_difference(session, &request.decision_id, true)
                    .map_or_else(
                        || Reply::refused(RefusalCode::Conflict),
                        |difference| Reply::Conflict {
                            protocol: PROTOCOL,
                            code: RefusalCode::Conflict,
                            difference,
                        },
                    ),
                Err(code) => Reply::refused(code),
            },
            Ok(Request::ReviseDirection(request)) => match self.store.revise_direction(
                session,
                &request,
                self.ids.id("chg_"),
                self.clock.now(),
            ) {
                Ok(receipt) => Reply::Accepted {
                    protocol: PROTOCOL,
                    receipt,
                },
                Err(RefusalCode::Conflict) => self
                    .store
                    .decision_difference(session, &request.direction_ref, false)
                    .map_or_else(
                        || Reply::refused(RefusalCode::Conflict),
                        |difference| Reply::Conflict {
                            protocol: PROTOCOL,
                            code: RefusalCode::Conflict,
                            difference,
                        },
                    ),
                Err(code) => Reply::refused(code),
            },
            Ok(Request::ControlWork(request)) => match self.store.control_work(
                session,
                &request,
                self.ids.id("chg_"),
                self.clock.now(),
            ) {
                Ok(receipt) => Reply::Accepted {
                    protocol: PROTOCOL,
                    receipt,
                },
                Err(RefusalCode::Conflict) => self
                    .store
                    .decision_difference(session, &request.work_id, false)
                    .map_or_else(
                        || Reply::refused(RefusalCode::Conflict),
                        |difference| Reply::Conflict {
                            protocol: PROTOCOL,
                            code: RefusalCode::Conflict,
                            difference,
                        },
                    ),
                Err(code) => Reply::refused(code),
            },
            Err(code) => Reply::refused(code),
        }
    }
    #[doc(hidden)]
    pub fn claim_next_queued(&self, target_work: &str) -> Result<Option<String>, RefusalCode> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(RefusalCode::Unavailable);
        }
        let ids = self
            .ids
            .id("chg_")
            .and_then(|change| self.ids.id("wrk_").map(|work| (change, work)))
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        self.store.claim_next_queued(target_work, ids)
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
    #[doc(hidden)]
    pub fn verify_test_input(&self, message_id: &str, item_id: &str) -> Result<(), RefusalCode> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(RefusalCode::Unavailable);
        }
        let change = self
            .ids
            .id("chg_")
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        self.store.verify_test_input(message_id, item_id, change)
    }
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

pub use crate::store::{Check, CheckOutcome, PublishResult, Verdict};
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = ((chunk[0] as u32) << 16)
            | ((chunk.get(1).copied().unwrap_or(0) as u32) << 8)
            | chunk.get(2).copied().unwrap_or(0) as u32;
        out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}
impl Workspace {
    pub fn set_test_flush_failure(&self, fail: bool) {
        self.files.fail_flush(fail);
    }
    #[doc(hidden)]
    /// Injects a verdict for storage tests.
    pub fn publish_result(
        &self,
        session: &Session,
        result: PublishResult,
    ) -> Result<(), RefusalCode> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(RefusalCode::Unavailable);
        }
        let _guard = self
            .artifact_lock
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        self.store.authorize_publish(session, &result)?;
        let staged = self
            .files
            .stage(&result.bytes)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        self.store.hook("before_promote");
        let artifact = self
            .files
            .promote(staged)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        self.store.hook("after_promote_before_commit");
        self.store.publish(
            session,
            &result,
            &artifact,
            &self.files,
            self.ids
                .id("chg_")
                .map_err(|_| RefusalCode::StorageUnavailable)?,
        )?;
        self.store.hook("after_commit_before_reply");
        Ok(())
    }
    fn result_bytes(
        &self,
        session: &Session,
        id: &str,
        version: &str,
    ) -> Result<(serde_json::Value, Vec<u8>), RefusalCode> {
        let _guard = self
            .artifact_lock
            .lock()
            .map_err(|_| RefusalCode::Unavailable)?;
        let (result, artifact) = self.store.result(session, id, version)?;
        let bytes = self
            .files
            .open(&artifact)
            .map_err(|_| RefusalCode::Unavailable)?;
        Ok((result, bytes))
    }
    pub fn collect_orphans(
        &self,
        now: UnixMillis,
        grace: std::time::Duration,
    ) -> Result<usize, RefusalCode> {
        let _guard = self
            .artifact_lock
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        self.store
            .collect_orphans(&[&self.files.staging, &self.files.objects], now, grace)
    }
}

pub use crate::store::attempts::{Lane, MenuJob, Use};
impl Workspace {
    pub fn add_menu_job(
        &self,
        session: &Session,
        work_id: &str,
        job: &MenuJob,
    ) -> Result<(), RefusalCode> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(RefusalCode::Unavailable);
        }
        self.store.add_menu_job(session, work_id, job)
    }
}
