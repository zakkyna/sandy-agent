use crate::files::artifacts::Files;
use crate::files::inspect_pdf::page_png;
use crate::store::{Store, shown_revision};
use crate::work_loop::Inputs;
use nix::unistd::Uid;
use sandy_core::ports::{Artifacts, Documents};
use sandy_core::ports::{Clock, IdSource, Session, UnixMillis};
use sandy_core::protocol::{
    InputState, MessagePart, PROTOCOL, PutInput, Query, RefusalCode, Reply, Request, TransferState,
    decode_request,
};
use sha2::{Digest, Sha256};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

const MAX_CHUNK_BYTES: usize = 32768;
const MAX_PICTURE_BYTES: usize = 8 * 1024 * 1024;
const PARTIAL_AGE: Duration = Duration::from_secs(24 * 60 * 60);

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
    upload_lock: Mutex<()>,
    /// The last page picture: its file's digest, the page and the PNG.
    picture: Mutex<Option<(String, u64, Vec<u8>)>>,
    /// Counts what the work loop should look at again.
    signal: (Mutex<u64>, Condvar),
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

/// host.lock names a process that a newer program stops, so nobody else may
/// put one there.
fn only_this_user_writes(meta: &fs::Metadata) -> io::Result<()> {
    if meta.uid() != Uid::current().as_raw() || meta.mode() & 0o022 != 0 {
        return Err(io::Error::other(
            "workspace must be owned by this user and closed to other writers",
        ));
    }
    Ok(())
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
    let meta = fs::metadata(directory)?;
    if !meta.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            "workspace is not a directory",
        ));
    }
    only_this_user_writes(&meta)?;
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(directory.join("host.lock"))?;
    only_this_user_writes(&lock.metadata()?)?;
    match lock.try_lock() {
        // What an earlier holder wrote about itself is not true of this one.
        Ok(()) => lock.set_len(0)?,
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
    files.remove_stale_partials(opened_at, PARTIAL_AGE)?;
    Ok(Workspace {
        opened_at,
        clock: Box::new(clock),
        ids: Box::new(ids),
        closed: AtomicBool::new(false),
        store,
        files,
        artifact_lock: Mutex::new(()),
        upload_lock: Mutex::new(()),
        picture: Mutex::new(None),
        signal: Default::default(),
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
        self.signal();
    }
    fn signal(&self) {
        let (count, changed) = &self.signal;
        *count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        changed.notify_all();
    }
    pub(crate) fn signals(&self) -> u64 {
        *self.signal.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Waits until the workspace closes, the time passes or, when `seen` is
    /// given, something was signalled after it.
    pub(crate) fn wait(&self, seen: Option<u64>, timeout: Duration) {
        let (count, changed) = &self.signal;
        let count = count.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = changed.wait_timeout_while(count, timeout, |count| {
            !self.closed.load(Ordering::SeqCst) && seen.is_none_or(|seen| seen == *count)
        });
    }
    /// The owner on this computer, who may use every channel that exists.
    pub fn local_session(&self) -> Result<Session, RefusalCode> {
        Ok(Session {
            grants: self.store.channels()?,
            ..Session::owner()
        })
    }
    pub fn query(&self, session: &Session, query: Query) -> Reply {
        if self.closed.load(Ordering::SeqCst) {
            return Reply::refused(RefusalCode::Unavailable);
        }
        match query {
            Query::OpenResult { result_id, version } => {
                match self.card(session, &result_id, &version) {
                    Ok((result, Some(_))) => Reply::Result {
                        protocol: PROTOCOL,
                        result,
                    },
                    _ => Reply::refused(RefusalCode::Unavailable),
                }
            }
            Query::ReadArtifact {
                result_id,
                version,
                offset,
                length,
            } => match self.card(session, &result_id, &version) {
                Ok((_, Some(bytes))) => chunk(&bytes, offset, length),
                _ => Reply::refused(RefusalCode::Unavailable),
            },
            Query::ReadPage {
                result_id,
                version,
                page,
                offset,
                length,
            } => match self.card(session, &result_id, &version) {
                Ok((card, Some(bytes))) => self.page(&card, &bytes, page, offset, length),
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
                            *result = match self.card(session, &id, &version) {
                                Ok((card, _)) => card,
                                Err(_) => {
                                    serde_json::json!({"resultId":id,"version":version,"status":"unavailable","state":"changed_outside"})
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
            Query::GetChat { .. } | Query::ReadFile { .. } => {
                Reply::refused(RefusalCode::UnsupportedOperation)
            }
        }
    }
    pub fn submit(&self, session: &Session, bytes: &[u8]) -> Reply {
        if self.closed.load(Ordering::SeqCst) {
            return Reply::refused(RefusalCode::Unavailable);
        }
        let request = decode_request(bytes);
        let changes = !matches!(request, Ok(Request::Query(_)) | Err(_));
        let reply = self.answer(session, request);
        if changes && matches!(reply, Reply::Accepted { .. } | Reply::Input { .. }) {
            self.signal();
        }
        reply
    }
    fn answer(&self, session: &Session, request: Result<Request, RefusalCode>) -> Reply {
        match request {
            Ok(Request::Query(query)) => self.query(session, query),
            Ok(Request::ControlBrain(_)) => Reply::refused(RefusalCode::UnsupportedOperation),
            Ok(Request::PutInput(request)) => match self.put_input(session, &request) {
                Ok(input) => Reply::Input {
                    protocol: PROTOCOL,
                    input,
                },
                Err(code) => Reply::refused(code),
            },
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
    /// Stores one chunk of an attached file. The file counts as available only
    /// once its whole digest matches.
    fn put_input(&self, session: &Session, request: &PutInput) -> Result<InputState, RefusalCode> {
        let data = decode_base64(&request.data)
            .filter(|data| {
                data.len() <= MAX_CHUNK_BYTES && data.len() as u64 <= request.size - request.offset
            })
            .ok_or(RefusalCode::InvalidRequest)?;
        let storage = |_: io::Error| RefusalCode::StorageUnavailable;
        let _upload = self
            .upload_lock
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let state = |received, state| InputState {
            item_id: request.item_id.clone(),
            version: request.version.clone(),
            received,
            state,
        };
        let digest = request
            .digest
            .strip_prefix("sha256:")
            .ok_or(RefusalCode::InvalidRequest)?;
        if let Some((size, stored)) = self.store.input(session, request)? {
            return if size == request.size && stored == digest {
                Ok(state(size, TransferState::Available))
            } else {
                Err(RefusalCode::Conflict)
            };
        }
        let key = serde_json::to_vec(&(
            &session.actor,
            &request.item_id,
            &request.version,
            request.size,
            &request.digest,
        ))
        .map_err(|_| RefusalCode::InvalidRequest)?;
        let mut partial = self.files.partial(&hex(&key)).map_err(storage)?;
        let mut received = partial.len().map_err(storage)?;
        if request.offset != received || (data.is_empty() && received < request.size) {
            return Ok(state(received, TransferState::Pending));
        }
        partial.append(&data).map_err(storage)?;
        received += data.len() as u64;
        if received < request.size {
            return Ok(state(received, TransferState::Pending));
        }
        let bytes = partial.read().map_err(storage)?;
        if hex(&bytes) != digest {
            partial.remove().map_err(storage)?;
            return Err(RefusalCode::Conflict);
        }
        {
            let _guard = self
                .artifact_lock
                .lock()
                .map_err(|_| RefusalCode::StorageUnavailable)?;
            let staged = self.files.stage(&bytes).map_err(storage)?;
            self.files.promote(staged).map_err(storage)?;
            self.store.hook("after_input_promote");
            let change = self.ids.id("chg_").map_err(storage)?;
            self.store
                .record_input(&session.actor, request, digest, &change, self.clock.now())?;
        }
        // A copy left behind is removed when it is a day old.
        let _ = partial.remove();
        Ok(state(received, TransferState::Available))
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
fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
/// The part of a file that one reply carries.
fn chunk(bytes: &[u8], offset: u64, length: u64) -> Reply {
    if length > 32768 || offset > bytes.len() as u64 {
        return Reply::refused(RefusalCode::Unavailable);
    }
    let start = offset as usize;
    let end = start.saturating_add(length as usize).min(bytes.len());
    Reply::Artifact {
        protocol: PROTOCOL,
        data: base64(&bytes[start..end]),
    }
}
/// Strict standard base64 with padding.
pub(crate) fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.as_bytes();
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let padding = text.iter().rev().take_while(|c| **c == b'=').count();
    if padding > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut held) = (0u32, 0);
    for c in &text[..text.len() - padding] {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    (bits & ((1 << held) - 1) == 0).then_some(out)
}
pub(crate) fn base64(bytes: &[u8]) -> String {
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
    /// The card of a result as it stands now, and the bytes of its file when
    /// they are still the checked ones. Nothing else is ever served.
    fn card(
        &self,
        session: &Session,
        id: &str,
        version: &str,
    ) -> Result<(serde_json::Value, Option<Vec<u8>>), RefusalCode> {
        let _guard = self
            .artifact_lock
            .lock()
            .map_err(|_| RefusalCode::Unavailable)?;
        let (mut card, artifact) = self.store.result(session, id, version)?;
        let Ok(bytes) = self.files.open(&artifact) else {
            card["status"] = "unavailable".into();
            card["state"] = "changed_outside".into();
            card["current"] = false.into();
            return Ok((card, None));
        };
        let source = card["source"]["sourceId"].as_str().unwrap_or_default();
        if card["state"] == "checked"
            && source.starts_with("inp_")
            && Inputs(&self.files).read(source).is_none()
        {
            card["status"] = "incomplete".into();
            card["state"] = "incomplete".into();
            card["current"] = false.into();
        }
        Ok((card, Some(bytes)))
    }
    fn page(
        &self,
        card: &serde_json::Value,
        bytes: &[u8],
        page: u64,
        offset: u64,
        length: u64,
    ) -> Reply {
        let artifact = &card["artifact"];
        let (Some("application/pdf"), Some(digest)) =
            (artifact["mediaType"].as_str(), artifact["digest"].as_str())
        else {
            return Reply::refused(RefusalCode::Unavailable);
        };
        let Ok(mut last) = self.picture.lock() else {
            return Reply::refused(RefusalCode::Unavailable);
        };
        if !matches!(&*last, Some((of, number, _)) if of == digest && *number == page) {
            match page_png(bytes, page) {
                Ok(png) if png.len() <= MAX_PICTURE_BYTES => {
                    *last = Some((digest.into(), page, png));
                }
                _ => return Reply::refused(RefusalCode::Unavailable),
            }
        }
        match &*last {
            Some((_, _, png)) => chunk(png, offset, length),
            None => Reply::refused(RefusalCode::Unavailable),
        }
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
