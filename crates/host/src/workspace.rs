use crate::brains::http::Url;
use crate::brains::{Connect, Connection};
use crate::files::artifacts::{Files, private_dir};
use crate::projects::Projects;
use crate::services::Services;
use crate::store::{Response, Store};
use crate::tools::search::READERS;
use crate::writing::Writing;
use crate::{plugins, skills};
use nix::unistd::Uid;
use sandy_core::policy::internet::SearchState;
#[cfg(target_os = "macos")]
use sandy_core::ports::Cancellation;
use sandy_core::ports::{Artifact, Artifacts, Clock, IdSource, Session, UnixMillis};
use sandy_core::protocol::{
    InputState, MessagePart, PROTOCOL, PutInput, Query, RefusalCode, Reply, Request, TransferState,
    decode_request,
};
use sandy_core::protocol_chat::{
    BrainControl, BrainState, ChatView, ControlReview, PluginView, ProjectProblem, ReviewControl,
    SearchView, ServiceView, SkillView,
};
use sandy_core::protocol_control::{ControlProject, ProjectControl, ServiceControl};
use sandy_core::work::state::WorkState;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

const MAX_CHUNK_BYTES: usize = 32768;
const MAX_PICTURE_BYTES: usize = 8 * 1024 * 1024;
const PARTIAL_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// The longest a card's picture is waited for and drawn. The app gives up on a
/// request after ten seconds, and every waiting request fails with it.
#[cfg(target_os = "macos")]
const PICTURE_LIMIT: Duration = Duration::from_secs(6);
/// How long a page whose picture failed is refused at once. The reason may have
/// been a busy computer, so it is tried again later.
const PICTURE_RETRY: Duration = Duration::from_secs(10 * 60);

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
    /// The last file that was given out, by its digest. It is read and checked
    /// once for all its pieces.
    given_out: Mutex<Option<(String, Arc<Vec<u8>>)>>,
    /// The page pictures that did not come, by digest and page, and when.
    no_picture: Mutex<HashMap<(String, u64), Instant>>,
    /// The answer of the job that is worked on, while it is written.
    pub(crate) writing: Writing,
    /// Counts what the work loop should look at again.
    signal: Arc<Signal>,
    pub(crate) connection: Connection,
    pub(crate) services: Services,
    pub(crate) projects: Projects,
    pub(crate) reviewer: Connection,
    review_lock: Mutex<()>,
    /// Where each job has its folder.
    pub(crate) jobs: PathBuf,
    #[cfg(feature = "phone-loopback")]
    pub(crate) phones: std::sync::OnceLock<crate::phones::Phones>,
    _lock: WorkspaceLock,
}

type Signal = (Mutex<u64>, Condvar);

/// Ends the program's own first reading when it closes.
#[cfg(target_os = "macos")]
pub(crate) struct Closing<'a>(pub(crate) &'a Workspace);
#[cfg(target_os = "macos")]
impl Cancellation for Closing<'_> {
    fn cancelled(&self) -> bool {
        self.0.closed()
    }
}

/// Ends a card's picture when the program closes or its time is up.
#[cfg(target_os = "macos")]
struct Within<'a>(&'a Workspace, Instant);
#[cfg(target_os = "macos")]
impl Cancellation for Within<'_> {
    fn cancelled(&self) -> bool {
        self.0.closed() || Instant::now() >= self.1
    }
}

fn raise((count, changed): &Signal) {
    *count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    changed.notify_all();
}

pub(crate) struct WorkspaceLock(File);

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
    open(
        directory,
        Box::new(clock),
        Box::new(ids),
        Box::new(hook),
        &Connection::open,
    )
}

pub(crate) fn open_workspace_with_brain(
    directory: &Path,
    clock: impl Clock + Send + Sync + 'static,
    connect: &Connect<'_>,
) -> Result<Workspace, OpenError> {
    open(
        directory,
        Box::new(clock),
        Box::new(RandomIds),
        Box::new(|_| {}),
        connect,
    )
}

/// Holds the workspace, or says with `WouldBlock` that a program has it.
pub(crate) fn lock(directory: &Path) -> io::Result<WorkspaceLock> {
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
    Ok(WorkspaceLock(lock))
}

/// The private file of the database, made when there is none.
pub(crate) fn database(directory: &Path) -> io::Result<PathBuf> {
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
    Ok(path)
}

fn open(
    directory: &Path,
    clock: Box<dyn Clock + Send + Sync>,
    ids: Box<dyn IdSource>,
    hook: Box<dyn Fn(&str) + Send + Sync>,
    connect: &Connect<'_>,
) -> Result<Workspace, OpenError> {
    let lock = lock(directory)?;
    let path = database(directory)?;
    let opened_at = clock.now();
    let new_ids = ids
        .id("ws_")
        .and_then(|workspace_id| ids.id("host_").map(|host_id| (workspace_id, host_id)));
    let store = Store::open(&path, opened_at, new_ids, hook)?;
    store
        .recover_sends(directory, ids.as_ref(), opened_at)
        .map_err(|_| io::Error::other("cannot check simulation history"))?;
    let files = Files::new(directory)?;
    files.remove_stale_partials(opened_at, PARTIAL_AGE)?;
    // Nothing is being stored yet, so what nothing names can go at once. A file
    // that cannot be removed does not keep the program from starting.
    let _ = store.collect_orphans(
        &[&files.staging, &files.objects],
        UnixMillis(u64::MAX),
        Duration::ZERO,
    );
    let jobs = directory.join("jobs");
    private_dir(&jobs)?;
    let brain = directory.join("brain");
    private_dir(&brain)?;
    let signal = Arc::new(Signal::default());
    let changed = Arc::clone(&signal);
    let connection = connect(&brain, Box::new(move || raise(&changed)))?;
    let changed = Arc::clone(&signal);
    let services = Services::open(&brain, Box::new(move || raise(&changed)));
    let changed = Arc::clone(&signal);
    let projects = Projects::open(
        directory.join("projects"),
        Box::new(move || raise(&changed)),
    )?;
    let folder = brain.join("review");
    private_dir(&folder)?;
    let changed = Arc::clone(&signal);
    let reviewer = connect(&folder, Box::new(move || raise(&changed)))?;
    Ok(Workspace {
        opened_at,
        clock,
        ids,
        closed: AtomicBool::new(false),
        store,
        files,
        artifact_lock: Mutex::new(()),
        upload_lock: Mutex::new(()),
        picture: Mutex::new(None),
        given_out: Mutex::new(None),
        no_picture: Mutex::default(),
        writing: Writing::default(),
        signal,
        connection,
        services,
        projects,
        reviewer,
        review_lock: Mutex::new(()),
        jobs,
        #[cfg(feature = "phone-loopback")]
        phones: std::sync::OnceLock::new(),
        _lock: lock,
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
        self.projects.close_all();
        self.signal();
    }
    fn signal(&self) {
        raise(&self.signal);
    }
    pub(crate) fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
    /// The way to the brain that this program uses.
    pub fn brain(&self) -> &Connection {
        &self.connection
    }
    pub(crate) fn signals(&self) -> u64 {
        *self.signal.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Waits until the workspace closes, the time passes or, when `seen` is
    /// given, something was signalled after it.
    pub(crate) fn wait(&self, seen: Option<u64>, timeout: Duration) {
        let (count, changed) = &*self.signal;
        let count = count.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = changed.wait_timeout_while(count, timeout, |count| {
            !self.closed.load(Ordering::SeqCst) && seen.is_none_or(|seen| seen == *count)
        });
    }
    /// The owner on this computer, who may use every channel that exists.
    pub fn local_session(&self) -> Result<Session, RefusalCode> {
        self.store.session()
    }
    pub fn query(&self, session: &Session, query: Query) -> Reply {
        if self.closed.load(Ordering::SeqCst) {
            return Reply::refused(RefusalCode::Unavailable);
        }
        match query {
            Query::GetChat { channel_id } => match self.chat(session, channel_id) {
                Ok(chat) => Reply::Chat {
                    protocol: PROTOCOL,
                    chat,
                },
                Err(code) => Reply::refused(code),
            },
            Query::Find {
                channel_id,
                words,
                before,
            } => match self
                .store
                .find(session, &channel_id, &words, before.as_deref(), 30)
            {
                Ok(found) => Reply::Found {
                    protocol: PROTOCOL,
                    found,
                },
                Err(code) => Reply::refused(code),
            },
            Query::ReadFile {
                file_id,
                version,
                page,
                offset,
                length,
            } => self.read_file(session, &file_id, version.as_deref(), page, offset, length),
            Query::GetReceipt { command_id } => match self.store.receipt(session, &command_id) {
                Ok(receipt) => Reply::Accepted {
                    protocol: PROTOCOL,
                    receipt,
                },
                Err(code) => Reply::refused(code),
            },
        }
    }
    /// The skills on this computer and those Sandy has, after it kept these. One that
    /// could not be read is told as not kept.
    fn skills(&self, keep: Option<&[String]>) -> Result<Vec<SkillView>, RefusalCode> {
        let home = self.connection.home();
        let found = home.map(|home| skills::find(&home)).unwrap_or_default();
        if let Some(keep) = keep {
            let now = self.clock.now();
            let wanted = |name: &str| keep.iter().any(|one| one.eq_ignore_ascii_case(name));
            for (name, _) in self
                .store
                .skills()?
                .iter()
                .filter(|(name, _)| !wanted(name))
            {
                self.store.remove_skill(name, now)?;
            }
            for one in found.iter().filter(|one| wanted(&one.name) && !one.too_big) {
                if let Ok(pack) = skills::pack(&one.folder) {
                    self.store.keep_skill(&one.name, &one.about, &pack, now)?;
                }
            }
        }
        let kept = self.store.skills()?;
        let is_kept = |name: &str| kept.iter().any(|(one, _)| one.eq_ignore_ascii_case(name));
        let mut all: Vec<_> = found
            .iter()
            .map(|one| SkillView {
                name: one.name.clone(),
                about: one.about.clone(),
                kept: is_kept(&one.name),
                too_big: one.too_big,
            })
            .collect();
        // Its own copy stays when the original is gone.
        for (name, about) in &kept {
            if !all.iter().any(|one| one.name.eq_ignore_ascii_case(name)) {
                all.push(SkillView {
                    name: name.clone(),
                    about: about.clone(),
                    kept: true,
                    too_big: false,
                });
            }
        }
        all.sort_by_key(|one| one.name.to_lowercase());
        Ok(all)
    }

    fn control_services(
        &self,
        control: Option<ServiceControl>,
        address: Option<&str>,
    ) -> Result<Vec<ServiceView>, RefusalCode> {
        let all = self.store.services()?;
        if let (Some(control), Some(address)) = (control, address) {
            if !all.iter().any(|(_, of)| of == address) {
                return Err(RefusalCode::Unavailable);
            }
            match control {
                ServiceControl::Connect => self.services.connect(address),
                ServiceControl::Cancel => self.services.cancel(address),
                ServiceControl::Disconnect => {
                    let left = self.services.disconnect(address);
                    left.map_err(|_| RefusalCode::StorageUnavailable)?;
                }
            }
        }
        let view = |(name, address): (String, String)| {
            let (state, problem) = self.services.state(&address);
            let site = Url::parse(&address).map(|url| url.host().to_owned());
            ServiceView {
                name,
                site: site.unwrap_or_default(),
                address,
                state,
                problem,
            }
        };
        Ok(all.into_iter().map(view).collect())
    }

    fn control_project(&self, request: &ControlProject) -> Result<(), ProjectProblem> {
        let folder = request.folder.as_deref().map(Path::new);
        let id = request.project_id.as_deref().unwrap_or_default();
        match (request.control, folder) {
            (ProjectControl::Add, Some(folder)) => self.projects.add(folder, self.ids.as_ref()),
            (ProjectControl::Add, None) => Err(ProjectProblem::Folder),
            (ProjectControl::Accept, to) => self.projects.accept(id, to),
            (ProjectControl::Cancel, _) => self.projects.cancel(id),
            (ProjectControl::Open, _) => self.projects.show(id, self.connection.home()),
            (ProjectControl::Close, _) => {
                self.projects.close(id);
                Ok(())
            }
        }
    }

    #[doc(hidden)]
    pub fn set_browser(&self, browser: impl Fn(&str) -> io::Result<()> + Send + Sync + 'static) {
        let browser = Arc::new(browser);
        let same = Arc::clone(&browser);
        self.projects.set_browser(move |what| same(what));
        self.services.set_browser(move |address| browser(address));
    }

    /// The same for plugins.
    fn plugins(&self, keep: Option<&[String]>) -> Result<Vec<PluginView>, RefusalCode> {
        let home = self.connection.home();
        let found = home.map(|home| plugins::find(&home)).unwrap_or_default();
        if let Some(keep) = keep {
            let now = self.clock.now();
            let wanted = |name: &str| keep.iter().any(|one| one.eq_ignore_ascii_case(name));
            for (name, ..) in self.store.plugins()? {
                if !wanted(&name) {
                    self.store.remove_plugin(&name, now)?;
                }
            }
            for one in found.iter().filter(|one| wanted(&one.name)) {
                if one.too_big || one.holds.is_empty() && one.links.is_empty() {
                    continue;
                }
                if let Ok(pack) = skills::pack(&one.folder) {
                    self.store.keep_plugin(one, &pack, now)?;
                }
            }
        }
        if keep.is_some() {
            // Without its plugin nothing can use a sign-in any more.
            let left = self.store.services()?;
            for address in self.services.on() {
                if !left.iter().any(|(_, of)| *of == address) {
                    let left = self.services.disconnect(&address);
                    left.map_err(|_| RefusalCode::StorageUnavailable)?;
                }
            }
        }
        let mut kept = self.store.plugins()?;
        let mut all: Vec<_> = found
            .into_iter()
            .map(|one| {
                let before = kept.len();
                kept.retain(|(name, ..)| !name.eq_ignore_ascii_case(&one.name));
                PluginView {
                    kept: kept.len() < before,
                    name: one.name,
                    about: one.about,
                    skills: one.holds.len() as u32,
                    services: one.links.into_iter().map(|link| link.name).collect(),
                    connects: one.connects,
                    too_big: one.too_big,
                }
            })
            .collect();
        // Its own copy stays when the original is gone.
        all.extend(kept.into_iter().map(|(name, about, holds)| PluginView {
            name,
            about,
            skills: holds.len() as u32,
            services: Vec::new(),
            connects: false,
            kept: true,
            too_big: false,
        }));
        all.sort_by_key(|one| one.name.to_lowercase());
        Ok(all)
    }

    fn chat(&self, session: &Session, channel_id: String) -> Result<ChatView, RefusalCode> {
        // Read first: the answer is in the turns before its words are gone here.
        let writing = self.writing.shown();
        self.store
            .audit_tools(session, &channel_id, self.clock.now())?;
        let (authority_generation, mut turns) = self.store.turns(session, &channel_id)?;
        for work in turns.iter_mut().filter_map(|turn| turn.work.as_mut()) {
            if work.state == WorkState::Running
                && let Some(words) = writing.get(&work.work_id)
            {
                work.writing = Some(words.clone());
            }
        }
        let mut brain = self.connection.view();
        if session.device == "local"
            && matches!(
                brain.state,
                BrainState::Missing { .. } | BrainState::SignedOut { .. }
            )
        {
            brain.guest_offer = Some(self.store.guest_offer.clone());
        }
        let review = self
            .store
            .review_access(&brain, self.reviewer.view())?
            .filter(|_| session.device == "local")
            .map(|a| a.view);
        let search = SearchView {
            research: true,
            state: self.store.search()?,
            readers: READERS.map(String::from).into(),
        };
        let schedules: Vec<sandy_core::protocol_chat::ScheduleView> = self
            .store
            .schedules(&channel_id)?
            .into_iter()
            .map(|s| sandy_core::protocol_chat::ScheduleView {
                schedule_id: s.id,
                message_id: s.message_id,
                text: s.text,
                at: s.at,
                days: s.days,
                on: s.turned_on,
                next: s.next,
                left_out: s.left_out,
            })
            .collect();
        let all = self.store.ways(&channel_id)?;
        let ways: Vec<_> = all
            .iter()
            .map(|way| sandy_core::protocol_chat::WayView {
                way_id: way.id.clone(),
                message_id: way.message_id.clone(),
                name: way.name.clone(),
                when: way.cases.clone(),
                how: way.how.clone(),
                kept: way.kept,
                revision: way.revision(&all),
                replaces: way.replaces(&all).map(|old| old.how.clone()),
            })
            .collect();
        for (source, text) in self.connection.recalled() {
            self.store.remember(source, &text, self.clock.now())?;
        }
        let memory = self.store.memory()?;
        // Only who sits at the computer can ask its programs.
        let recalls = match &*session.device {
            "local" => self.connection.recalls(),
            _ => Vec::new(),
        };
        let skills = match &*session.device {
            "local" => Some((self.store.skills()?.len() + self.store.plugins()?.len()) as u32),
            _ => None,
        };
        let projects = self.projects.views();
        // A device compares revisions to see whether its view changed.
        let tool_setups = self.store.tool_setups(&channel_id)?;
        let (simulated_sends, send_held) = self.store.simulations(&channel_id)?;
        let revision = if turns.is_empty()
            && simulated_sends.is_empty()
            && !send_held
            && tool_setups.is_empty()
            && projects.is_empty()
            && brain.state == (BrainState::Missing { problem: None })
            && brain.assistants.as_ref().is_none_or(Vec::is_empty)
            && brain.chosen.is_empty()
            && review.is_none()
            && search.state == SearchState::Ask
            && schedules.is_empty()
            && ways.is_empty()
            && memory.is_empty()
            && recalls.is_empty()
            && skills.is_none_or(|skills| skills == 0)
        {
            "0".into()
        } else {
            serde_json::to_vec(&(
                &turns,
                &brain,
                &review,
                &search,
                &schedules,
                &ways,
                (&memory, &recalls),
                &skills,
                (&tool_setups, &projects),
                &simulated_sends,
                send_held,
            ))
            .map(|shown| hex(&shown))
            .map_err(|_| RefusalCode::StorageUnavailable)?
        };
        Ok(ChatView {
            channel_id,
            revision,
            authority_generation,
            brain,
            review,
            search: Some(search),
            schedules,
            ways,
            memory: Some(memory),
            recalls,
            skills,
            simulated_sends,
            send_held,
            tool_setups,
            projects,
            turns,
        })
    }
    /// Part of a file Sandy handed over, or of the picture of one of its pages.
    fn read_file(
        &self,
        session: &Session,
        id: &str,
        version: Option<&str>,
        page: Option<u64>,
        offset: u64,
        length: u64,
    ) -> Reply {
        let refused = || Reply::refused(RefusalCode::Unavailable);
        let Ok(artifact) = self.store.file(session, id, version) else {
            return refused();
        };
        let Some(bytes) = self.given_out(&artifact) else {
            return refused();
        };
        let Some(page) = page else {
            return chunk(&bytes, offset, length);
        };
        // No lock is held while a page is drawn, which can take long.
        let of = (artifact.digest, page);
        let drawn = |last: &Option<(String, u64, Vec<u8>)>| match last {
            Some((digest, number, png)) if (digest, *number) == (&of.0, page) => {
                Some(chunk(png, offset, length))
            }
            _ => None,
        };
        let Ok(last) = self.picture.lock() else {
            return refused();
        };
        if let Some(reply) = drawn(&last) {
            return reply;
        }
        drop(last);
        let failed = self.no_picture.lock().ok().is_some_and(|failed| {
            failed
                .get(&of)
                .is_some_and(|at| at.elapsed() < PICTURE_RETRY)
        });
        if failed {
            return refused();
        }
        match self.page_picture(&of.0, &bytes, page) {
            Ok(png) if png.len() <= MAX_PICTURE_BYTES => {
                let reply = chunk(&png, offset, length);
                if let Ok(mut last) = self.picture.lock() {
                    *last = Some((of.0, page, png));
                }
                reply
            }
            // It was not this page's turn: the app asks again.
            #[cfg(target_os = "macos")]
            Err(why) if why == crate::tools::BUSY => Reply::refused(RefusalCode::Expired),
            _ => {
                if let Ok(mut failed) = self.no_picture.lock() {
                    failed.insert(of, Instant::now());
                }
                refused()
            }
        }
    }
    /// The bytes of a file that is given out.
    fn given_out(&self, artifact: &Artifact) -> Option<Arc<Vec<u8>>> {
        let mut given_out = self.given_out.lock().ok()?;
        match &*given_out {
            Some((of, bytes)) if *of == artifact.digest => Some(Arc::clone(bytes)),
            _ => {
                let bytes = Arc::new(self.files.open(artifact).ok()?);
                *given_out = Some((artifact.digest.clone(), Arc::clone(&bytes)));
                Some(bytes)
            }
        }
    }
    /// Drawn by a confined helper, within the time a card is waited for.
    #[cfg(target_os = "macos")]
    fn page_picture(&self, digest: &str, _: &[u8], page: u64) -> Result<Vec<u8>, String> {
        let within = Within(self, Instant::now() + PICTURE_LIMIT);
        crate::tools::page_picture(&self.files.objects.join(digest), page, &within)
    }
    #[cfg(not(target_os = "macos"))]
    fn page_picture(&self, _: &str, bytes: &[u8], page: u64) -> Result<Vec<u8>, String> {
        crate::files::inspect_pdf::page_png(bytes, page).map_err(|_| String::new())
    }
    pub fn submit(&self, session: &Session, bytes: &[u8]) -> Reply {
        if self.closed.load(Ordering::SeqCst) {
            return Reply::refused(RefusalCode::Unavailable);
        }
        self.accept(session, decode_request(bytes))
    }
    /// Only an authenticated, currently authorized phone reaches this path.
    /// Never give new operations to a phone by default.
    #[cfg(feature = "phone-loopback")]
    pub(crate) fn phone_request(&self, session: &Session, bytes: &[u8]) -> Reply {
        if self.closed() {
            return Reply::refused(RefusalCode::Unavailable);
        }
        let request = decode_request(bytes);
        match &request {
            Ok(Request::SubmitMessage(message)) if message.guest.is_some() => {
                return Reply::refused(RefusalCode::InvalidRequest);
            }
            Ok(
                Request::Query(
                    Query::GetChat { .. }
                    | Query::Find { .. }
                    | Query::ReadFile { .. }
                    | Query::GetReceipt { .. },
                )
                | Request::PutInput(_)
                | Request::SubmitMessage(_)
                | Request::ControlWork(_)
                | Request::AnswerQuestion(_),
            ) => {}
            Err(code) => return Reply::refused(*code),
            _ => return Reply::refused(RefusalCode::Unavailable),
        }
        let mut reply = self.accept(session, request);
        if let Reply::Chat { chat, .. } = &mut reply {
            chat.brain.guest_offer = None;
            chat.brain.assistants = None;
            if matches!(chat.brain.state, BrainState::SigningIn { .. }) {
                chat.brain.state = BrainState::Missing { problem: None };
            }
        }
        reply
    }
    fn accept(&self, session: &Session, request: Result<Request, RefusalCode>) -> Reply {
        let changes = !matches!(request, Ok(Request::Query(_)) | Err(_));
        let reply = self.answer(session, request);
        if changes
            && matches!(
                reply,
                Reply::Accepted { .. }
                    | Reply::Input { .. }
                    | Reply::Brain { .. }
                    | Reply::Chat { .. }
            )
        {
            self.signal();
        }
        reply
    }
    fn respond(&self, session: &Session, response: Response<'_>) -> Reply {
        match self
            .store
            .answer_question(session, response, self.ids.id("chg_"), self.clock.now())
        {
            Ok(receipt) => Reply::Accepted {
                protocol: PROTOCOL,
                receipt,
            },
            Err(code) => Reply::refused(code),
        }
    }
    pub(crate) fn review_access(
        &self,
    ) -> Result<Option<crate::store::review::Access>, RefusalCode> {
        self.store
            .review_access(&self.connection.view(), self.reviewer.view())
    }
    fn control_review(
        &self,
        session: &Session,
        request: ControlReview,
    ) -> Result<Reply, RefusalCode> {
        self.store
            .authorize(session, &request.authority_generation)?;
        if session.device != "local" || !session.grants.iter().any(|g| g == "general") {
            return Err(RefusalCode::Unavailable);
        }
        let _guard = self
            .review_lock
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let access = self.review_access()?.ok_or(RefusalCode::Unavailable)?;
        if request.seen != access.view.revision {
            return Err(RefusalCode::Conflict);
        }
        let action = match request.control {
            ReviewControl::Automatic if access.service.is_none() => {
                return Err(RefusalCode::Unavailable);
            }
            ReviewControl::Automatic | ReviewControl::Off => None,
            ReviewControl::SignIn => {
                if !request
                    .with
                    .is_some_and(|maker| self.reviewer.view().ways.contains_key(&maker))
                    || request.with != sandy_core::policy::review::other(&self.connection.state())
                    || matches!(
                        access.view.brain,
                        BrainState::Ready { .. } | BrainState::SigningIn { .. }
                    )
                {
                    return Err(RefusalCode::Unavailable);
                }
                Some(BrainControl::SignIn)
            }
            ReviewControl::Cancel => Some(BrainControl::Cancel),
            ReviewControl::SignOut => Some(BrainControl::SignOut),
        };
        // Signing in establishes a connection only. Automatic sharing requires
        // the separate choice naming the current services and their readers.
        let permit = (request.control == ReviewControl::Automatic).then_some(access.terms.as_str());
        self.store.change_review(Some(&access.revision), permit)?;
        if let Some(action) = action {
            self.reviewer.control(action, request.with);
        }
        Ok(Reply::Chat {
            protocol: PROTOCOL,
            chat: self.chat(session, "general".into())?,
        })
    }
    fn answer(&self, session: &Session, request: Result<Request, RefusalCode>) -> Reply {
        match request {
            Ok(Request::Query(query)) => self.query(session, query),
            #[cfg(not(feature = "phone-loopback"))]
            Ok(Request::Phones(_)) => Reply::refused(RefusalCode::UnsupportedOperation),
            #[cfg(feature = "phone-loopback")]
            Ok(Request::Phones(request)) => self
                .phones
                .get()
                .ok_or(RefusalCode::Unavailable)
                .and_then(|phones| phones.desktop(self, session, *request))
                .unwrap_or_else(Reply::refused),
            Ok(Request::ControlReview(request)) => self
                .control_review(session, *request)
                .unwrap_or_else(Reply::refused),
            Ok(Request::ControlBrain(request)) => {
                match self.store.authorize(session, &request.authority_generation) {
                    Ok(()) => {
                        let programs = matches!(
                            request.control,
                            BrainControl::Look
                                | BrainControl::Choose
                                | BrainControl::OpenSignIn
                                | BrainControl::Install
                                | BrainControl::Roles
                        );
                        // What is on this computer is for who sits at it.
                        if programs && session.device != "local" {
                            return Reply::refused(RefusalCode::Unavailable);
                        }
                        if request.control == BrainControl::Look {
                            self.connection.look();
                            return Reply::Brain {
                                protocol: PROTOCOL,
                                brain: self.connection.view(),
                            };
                        }
                        if let Some(roles) = request.roles {
                            return match self.connection.divide(roles) {
                                Ok(()) => Reply::Brain {
                                    protocol: PROTOCOL,
                                    brain: self.connection.view(),
                                },
                                Err(_) => Reply::refused(RefusalCode::StorageUnavailable),
                            };
                        }
                        let one = request.assistants.iter().flatten().next().copied();
                        let opened = match (request.control, one) {
                            (BrainControl::OpenSignIn, Some(one)) => {
                                Some(self.connection.open_sign_in(one))
                            }
                            (BrainControl::Install, Some(one)) => {
                                Some(self.connection.open_install(one))
                            }
                            _ => None,
                        };
                        if let Some(opened) = opened {
                            return match opened {
                                Ok(()) => Reply::Brain {
                                    protocol: PROTOCOL,
                                    brain: self.connection.view(),
                                },
                                Err(_) => Reply::refused(RefusalCode::Unavailable),
                            };
                        }
                        let Ok(_guard) = self.review_lock.lock() else {
                            return Reply::refused(RefusalCode::StorageUnavailable);
                        };
                        if let Err(code) = self.store.change_review(None, None) {
                            return Reply::refused(code);
                        }
                        match request.assistants {
                            Some(chosen) => {
                                if self.connection.choose(chosen).is_err() {
                                    return Reply::refused(RefusalCode::StorageUnavailable);
                                }
                            }
                            None => {
                                self.connection.control(request.control, request.with);
                            }
                        }
                        Reply::Brain {
                            protocol: PROTOCOL,
                            brain: self.connection.view(),
                        }
                    }
                    Err(code) => Reply::refused(code),
                }
            }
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
                    .and_then(|message| Ok((message, self.ids.id("chg_")?, self.ids.id("wrk_")?)));
                let eligible = session.device == "local"
                    && matches!(
                        self.connection.view().state,
                        BrainState::Missing { .. } | BrainState::SignedOut { .. }
                    );
                if request.guest.is_some()
                    && !eligible
                    && self.store.receipt(session, &request.command_id).is_err()
                {
                    return Reply::refused(RefusalCode::InvalidRequest);
                }
                let review = match self.review_access() {
                    Ok(_) if session.device != "local" || request.guest.is_some() => None,
                    Ok(review) => review,
                    Err(code) => return Reply::refused(code),
                };
                match self.store.submit_with_review(
                    session,
                    &request,
                    ids,
                    self.clock.now(),
                    review.as_ref(),
                ) {
                    Ok(receipt) => Reply::Accepted {
                        protocol: PROTOCOL,
                        receipt,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Ok(Request::ControlWork(request)) => {
                let shown = self.writing.shown();
                match self.store.control_work(
                    session,
                    &request,
                    shown.get(&request.work_id).map(String::as_str),
                    self.ids.id("chg_"),
                    self.clock.now(),
                ) {
                    Ok(receipt) => Reply::Accepted {
                        protocol: PROTOCOL,
                        receipt,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Ok(Request::AnswerQuestion(r)) => self.respond(session, Response::Answer(&r)),
            Ok(Request::ReviseSend(r)) => self.respond(session, Response::Revise(&r)),
            Ok(Request::RemoveTool(request)) => match self.store.remove_tool(
                session,
                &request,
                self.ids.id("chg_"),
                self.clock.now(),
            ) {
                Ok(receipt) => Reply::Accepted {
                    protocol: PROTOCOL,
                    receipt,
                },
                Err(code) => Reply::refused(code),
            },
            Ok(Request::ForgetRequest(request)) => {
                let result = self
                    .store
                    .authorize(session, &request.authority_generation)
                    .and_then(|_| self.store.forget(session, &request, self.clock.now()))
                    .and_then(|()| {
                        // One of its files may have come only in part. Any other that
                        // is under way begins again.
                        if let Ok(_upload) = self.upload_lock.lock() {
                            let all = UnixMillis(u64::MAX);
                            let _ = self.files.remove_stale_partials(all, Duration::ZERO);
                        }
                        self.chat(session, request.channel_id.clone())
                    });
                if let Ok(mut picture) = self.picture.lock() {
                    *picture = None;
                }
                if let Ok(mut given_out) = self.given_out.lock() {
                    *given_out = None;
                }
                match result {
                    Ok(chat) => Reply::Chat {
                        protocol: PROTOCOL,
                        chat,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Ok(Request::ControlSchedule(request)) => {
                let result = (|| {
                    self.store
                        .authorize(session, &request.authority_generation)?;
                    let schedule = self
                        .store
                        .schedule(&request.schedule_id)?
                        .ok_or(RefusalCode::Unavailable)?;
                    if !session.grants.contains(&schedule.channel) {
                        return Err(RefusalCode::Unavailable);
                    }
                    use sandy_core::protocol_control::ScheduleControl;
                    match request.control {
                        ScheduleControl::On => self
                            .store
                            .turn_on(&request.schedule_id, crate::local(self.clock.now()))?,
                        ScheduleControl::Off => self.store.turn_off(&request.schedule_id)?,
                        ScheduleControl::Delete => self.store.delete(&request.schedule_id)?,
                    }
                    self.chat(session, schedule.channel)
                })();
                match result {
                    Ok(chat) => Reply::Chat {
                        protocol: PROTOCOL,
                        chat,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Ok(Request::ControlWay(request)) => {
                let result = (|| {
                    self.store
                        .authorize(session, &request.authority_generation)?;
                    let way = self.store.way(&request.way_id)?;
                    let way = way.ok_or(RefusalCode::Unavailable)?;
                    if !session.grants.contains(&way.channel) {
                        return Err(RefusalCode::Unavailable);
                    }
                    use sandy_core::protocol_control::WayControl;
                    match request.control {
                        WayControl::Keep => {
                            self.store
                                .keep_way(&way.id, request.how.as_deref(), &request.seen)?
                        }
                        WayControl::Delete => self.store.delete_way(&way.id, &request.seen)?,
                    }
                    self.chat(session, way.channel)
                })();
                match result {
                    Ok(chat) => Reply::Chat {
                        protocol: PROTOCOL,
                        chat,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Ok(Request::ControlMemory(request)) => {
                let result = (|| {
                    self.store
                        .authorize(session, &request.authority_generation)?;
                    // It goes into every request of this chat.
                    if !session.grants.iter().any(|channel| channel == "general") {
                        return Err(RefusalCode::Unavailable);
                    }
                    let now = self.clock.now();
                    match &request.id {
                        _ if request.ask.is_some() => {
                            let ask = request.ask.clone().unwrap_or_default();
                            let alone = request.id.is_none() && request.text.is_empty();
                            // It is this computer that is read.
                            if session.device != "local"
                                || !alone
                                || ask.trim().is_empty()
                                || ask.len() > 4_000
                                || !self.connection.recall(request.source, ask)
                            {
                                return Err(RefusalCode::InvalidRequest);
                            }
                        }
                        Some(id) if request.text.is_empty() => self.store.forget_note(id, now)?,
                        Some(_) => return Err(RefusalCode::InvalidRequest),
                        None => self.store.remember(request.source, &request.text, now)?,
                    }
                    self.chat(session, "general".into())
                })();
                match result {
                    Ok(chat) => Reply::Chat {
                        protocol: PROTOCOL,
                        chat,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Ok(Request::ControlSkills(request)) => {
                let result = (|| {
                    self.store
                        .authorize(session, &request.authority_generation)?;
                    // What is on this computer is for who sits at it.
                    if session.device != "local" {
                        return Err(RefusalCode::Unavailable);
                    }
                    let skills = self.skills(request.keep.as_deref())?;
                    Ok((skills, self.plugins(request.keep_plugins.as_deref())?))
                })();
                match result {
                    Ok((skills, plugins)) => Reply::Skills {
                        protocol: PROTOCOL,
                        skills,
                        plugins,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Ok(Request::ControlServices(request)) => {
                let result = (|| {
                    self.store
                        .authorize(session, &request.authority_generation)?;
                    // The browser that opens is the one of this computer.
                    if session.device != "local" {
                        return Err(RefusalCode::Unavailable);
                    }
                    self.control_services(request.control, request.address.as_deref())
                })();
                match result {
                    Ok(services) => Reply::Services {
                        protocol: PROTOCOL,
                        services,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Ok(Request::ControlProject(request)) => {
                let allowed = self
                    .store
                    .authorize(session, &request.authority_generation)
                    // The folder and the browser are those of this computer.
                    .and_then(|()| match &*session.device {
                        "local" => Ok(()),
                        _ => Err(RefusalCode::Unavailable),
                    });
                match allowed {
                    Ok(()) => Reply::Projects {
                        protocol: PROTOCOL,
                        problem: self.control_project(&request).err(),
                        projects: self.projects.views(),
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Ok(Request::ControlSearch(request)) => {
                match self
                    .store
                    .control_search(session, &request, self.clock.now())
                    .and_then(|()| self.chat(session, "general".into()))
                {
                    Ok(chat) => Reply::Chat {
                        protocol: PROTOCOL,
                        chat,
                    },
                    Err(code) => Reply::refused(code),
                }
            }
            Err(code) => Reply::refused(code),
        }
    }
    /// Removes from the disk what the person deleted. The work loop asks for it, and
    /// asks again until it is done.
    pub(crate) fn tidy(&self) {
        if !self.store.untidy() {
            return;
        }
        let (objects, all) = (&self.files.objects, UnixMillis(u64::MAX));
        let done = (|| {
            let _upload = self.upload_lock.lock().ok()?;
            let _guard = self.artifact_lock.lock().ok()?;
            let orphans = self.store.collect_orphans(&[objects], all, Duration::ZERO);
            orphans.and_then(|_| self.store.empty_log()).ok()
        })();
        if done.is_none() {
            self.store.still_untidy();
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
        let key = serde_json::to_vec(&(
            &session.actor,
            &request.item_id,
            &request.version,
            request.size,
            &request.digest,
        ))
        .map_err(|_| RefusalCode::InvalidRequest)?;
        if let Some((size, stored)) = self.store.input(session, request)? {
            if size != request.size || stored != digest {
                return Err(RefusalCode::Conflict);
            }
            let artifact = Artifact {
                digest: stored,
                size,
            };
            // One that is gone or damaged is taken again.
            if self.files.open(&artifact).is_ok() {
                // A crash may have left the upload behind.
                let _ = self.files.partial(&hex(&key)).and_then(|p| p.remove());
                return Ok(state(size, TransferState::Available));
            }
        }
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
            self.files.put_back(staged).map_err(storage)?;
            self.store.hook("after_input_promote");
            self.store
                .record_input(&session.actor, request, digest, self.clock.now())?;
        }
        // A copy left behind is removed when it is a day old.
        let _ = partial.remove();
        Ok(state(received, TransferState::Available))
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
