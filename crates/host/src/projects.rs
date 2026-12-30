//! Something bigger that AI programs work on, such as an app. They work in a copy
//! of Sandy's own; the person's folder changes only when the person accepts what
//! came of it, and only where nobody changed it meanwhile.
use crate::agents::Served;
use crate::brains::persist;
use crate::files::artifacts::private_dir;
use crate::tools::confine;
use ignore::WalkBuilder;
use sandy_core::ports::IdSource;
use sandy_core::protocol_chat::{
    Assistant, Change, DoneBy, ProjectDoor, ProjectFile, ProjectProblem, ProjectState, ProjectView,
    Role,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// What Sandy copies at most.
const MOST_FILES: usize = 50_000;
const MOST_BYTES: u64 = 2 << 30;
/// Of the changes, as many as a device is told by name.
const NAMED: usize = 100;
/// How long a project may take to answer at its address.
const STARTS: Duration = Duration::from_secs(90);
/// Pages and pictures, which a browser shows without running anything of them
/// outside of it.
const PAGES: [&str; 8] = ["html", "htm", "pdf", "png", "jpg", "jpeg", "svg", "webp"];

type Browser = Arc<dyn Fn(&str) -> io::Result<()> + Send + Sync>;
/// Each file by its path, with what is in it and whether it can be run.
type Prints = BTreeMap<String, String>;

/// How the person sees what was made.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub(crate) struct Show {
    /// A page or picture in the folder.
    pub page: Option<String>,
    /// The command that starts it, and where it answers then.
    pub start: Option<(String, String)>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Project {
    id: String,
    name: String,
    work: Option<String>,
    folder: Option<PathBuf>,
    /// The person's folder as it was when it was copied.
    base: Prints,
    changes: Vec<(String, Change)>,
    state: ProjectState,
    done_by: Vec<DoneBy>,
    show: Option<Show>,
}

enum Door {
    Opening,
    Open,
    Failed,
}

#[derive(Default)]
struct State {
    all: Vec<Project>,
    working: HashSet<String>,
    /// With a number that is another one each time it is opened.
    doors: HashMap<String, (u64, Door)>,
    opened: u64,
}

struct Inner {
    folder: PathBuf,
    changed: Box<dyn Fn() + Send + Sync>,
    browser: Mutex<Browser>,
    state: Mutex<State>,
}

pub(crate) struct Projects(Arc<Inner>);

/// A project that is worked on. Nobody else works on it meanwhile.
pub(crate) struct Ground {
    inner: Arc<Inner>,
    id: String,
    pub folder: PathBuf,
}

impl Drop for Ground {
    fn drop(&mut self) {
        self.inner.lock().working.remove(&self.id);
        (self.inner.changed)();
    }
}

impl Projects {
    pub(crate) fn open(folder: PathBuf, changed: Box<dyn Fn() + Send + Sync>) -> io::Result<Self> {
        private_dir(&folder)?;
        let folder = folder.canonicalize()?;
        let mut all = Vec::new();
        for entry in fs::read_dir(&folder)? {
            let about = entry?.path().join("about.json");
            let read = fs::read(about).ok();
            if let Some(project) = read.and_then(|text| serde_json::from_slice(&text).ok()) {
                all.push(project);
            }
        }
        // Their names are random, so this is only the same order each time.
        all.sort_by(|a: &Project, b: &Project| a.id.cmp(&b.id));
        let inner = Inner {
            folder,
            changed,
            browser: Mutex::new(Arc::new(browse)),
            state: Mutex::new(State {
                all,
                ..State::default()
            }),
        };
        // What Sandy left running when it was killed.
        for project in &inner.lock().all {
            inner.sweep(&project.id);
        }
        Ok(Self(Arc::new(inner)))
    }

    pub(crate) fn set_browser(
        &self,
        browser: impl Fn(&str) -> io::Result<()> + Send + Sync + 'static,
    ) {
        *self
            .0
            .browser
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(browser);
    }

    pub(crate) fn views(&self) -> Vec<ProjectView> {
        let state = self.0.lock();
        let view = |project: &Project| ProjectView {
            project_id: project.id.clone(),
            work_id: project.work.clone(),
            name: project.name.clone(),
            state: if state.working.contains(&project.id) {
                ProjectState::Working
            } else {
                project.state
            },
            folder: project
                .folder
                .as_ref()
                .map(|folder| folder.to_string_lossy().into_owned()),
            files: project
                .changes
                .iter()
                .take(NAMED)
                .map(|(path, change)| ProjectFile {
                    path: path.clone(),
                    change: *change,
                })
                .collect(),
            changed: project.changes.len() as u32,
            done_by: project.done_by.clone(),
            door: project
                .show
                .as_ref()
                .filter(|_| project.state != ProjectState::Cancelled)
                .map(|_| match state.doors.get(&project.id) {
                    None => ProjectDoor::Closed,
                    Some((_, Door::Opening)) => ProjectDoor::Opening,
                    Some((_, Door::Open)) => ProjectDoor::Open,
                    Some((_, Door::Failed)) => ProjectDoor::Failed,
                }),
        };
        state.all.iter().map(view).collect()
    }

    /// Whether this request works on a project, which takes longer than others.
    pub(crate) fn touched(&self, work: &str) -> bool {
        let state = self.0.lock();
        state.all.iter().any(|of| of.work.as_deref() == Some(work))
    }

    /// Takes a folder of the person's on the list. Nothing of it is read yet.
    pub(crate) fn add(&self, folder: &Path, ids: &dyn IdSource) -> Result<(), ProjectProblem> {
        let folder = folder.canonicalize().map_err(|_| ProjectProblem::Folder)?;
        let name = folder.file_name().filter(|_| folder.is_dir());
        let name = plain(&name.ok_or(ProjectProblem::Folder)?.to_string_lossy());
        if folder.starts_with(self.0.folder.parent().unwrap_or(&self.0.folder)) {
            return Err(ProjectProblem::Folder);
        }
        let mut state = self.0.lock();
        if state
            .all
            .iter()
            .any(|of| of.folder.as_ref() == Some(&folder))
        {
            return Ok(());
        }
        let taken = |name: &str| state.all.iter().any(|of| same(&of.name, name));
        let name = free(&name, taken);
        let project = Project {
            folder: Some(folder),
            ..self
                .0
                .begun(name, ids)
                .map_err(|_| ProjectProblem::Folder)?
        };
        self.0.keep(&project).map_err(|_| ProjectProblem::Folder)?;
        state.all.push(project);
        Ok(())
    }

    /// Readies the copy of the project with this name, or of a new one. The words
    /// are for the brain when it cannot be worked on.
    pub(crate) fn begin(
        &self,
        name: &str,
        work: &str,
        ids: &dyn IdSource,
    ) -> Result<Ground, String> {
        let name = plain(name);
        if name.is_empty() || name.chars().count() > 60 {
            return Err("project is a short name, such as \"Wedding site\".".into());
        }
        let not = |_| "The copy could not be made.".to_owned();
        let mut project = {
            let mut state = self.0.lock();
            let found = state.all.iter().find(|of| {
                same(&of.name, &name)
                    && (of.state != ProjectState::Cancelled || of.folder.is_some())
            });
            let project = match found.cloned() {
                Some(project) => project,
                None => {
                    let project = self.0.begun(name, ids).map_err(not)?;
                    state.all.push(project.clone());
                    project
                }
            };
            if !state.working.insert(project.id.clone()) {
                return Err(
                    "Another request works on this project now. Wait for it, or tell the person."
                        .into(),
                );
            }
            project
        };
        // From here on it is given back however this ends.
        let ground = Ground {
            inner: Arc::clone(&self.0),
            folder: self.0.copy(&project.id),
            id: project.id.clone(),
        };
        self.0.shut(&project.id);
        self.0.sweep(&project.id);
        fs::create_dir_all(&ground.folder).map_err(not)?;
        if project.state != ProjectState::Ready {
            // Nothing waits in the copy, so it follows the person's folder.
            if let Some(folder) = &project.folder {
                project.base = follow(folder, &ground.folder).map_err(|problem| {
                    match problem {
                        ProjectProblem::TooBig => "The folder is too big to be copied.",
                        _ => "The person's folder cannot be read. It may have been moved.",
                    }
                    .to_owned()
                })?;
            }
            project.changes.clear();
            project.done_by.clear();
            project.state = ProjectState::Idle;
        }
        project.work = Some(work.to_owned());
        self.0.put(project).map_err(not)?;
        (self.0.changed)();
        Ok(ground)
    }

    /// Notes what somebody did, and gives what would change by now.
    pub(crate) fn done(
        &self,
        ground: &Ground,
        role: Role,
        by: Assistant,
    ) -> io::Result<Vec<(String, Change)>> {
        let now = prints(&ground.folder).map_err(|_| io::ErrorKind::Other)?;
        let mut project = self.0.get(&ground.id).ok_or(io::ErrorKind::NotFound)?;
        project.changes = changes(&project.base, &now);
        if !project.changes.is_empty() {
            project.state = ProjectState::Ready;
        }
        let one = DoneBy { role, by };
        project.done_by.retain(|before| *before != one);
        project.done_by.push(one);
        let changes = project.changes.clone();
        self.0.put(project)?;
        Ok(changes)
    }

    /// Who wrote on it last.
    pub(crate) fn writer(&self, ground: &Ground) -> Option<Assistant> {
        let done = self.0.get(&ground.id)?.done_by;
        done.iter()
            .rev()
            .find(|done| done.role == Role::Write)
            .map(|done| done.by)
    }

    /// How the person opens it. The words say what is wrong.
    pub(crate) fn shows(&self, name: &str, show: Show) -> Result<(), String> {
        let found = {
            let state = self.0.lock();
            let mut all = state.all.iter();
            all.find(|of| same(&of.name, name.trim()) && of.state != ProjectState::Cancelled)
                .cloned()
        };
        let mut project = found.ok_or("There is no project with this name.")?;
        let copy = self.0.copy(&project.id);
        match (&show.page, &show.start) {
            (Some(page), None) => {
                page_in(&copy, page).ok_or("page is a web page, PDF or picture in the project.")?;
            }
            (None, Some((command, address))) => {
                if command.trim().is_empty() || command.len() > 1000 {
                    return Err("start is one command.".into());
                }
                here(address).ok_or("address is http://localhost with a port.")?;
            }
            _ => return Err("Give page alone, or start with address.".into()),
        }
        project.show = Some(show);
        self.0.put(project).map_err(|_| "Not kept.".to_owned())?;
        (self.0.changed)();
        Ok(())
    }

    /// What the brain is told of them.
    pub(crate) fn told(&self) -> Vec<String> {
        let state = self.0.lock();
        let known = state
            .all
            .iter()
            .filter(|of| of.state != ProjectState::Cancelled || of.folder.is_some());
        known
            .map(|of| {
                let whose = match &of.folder {
                    Some(folder) => format!("the person's folder {}", folder.display()),
                    None => "new, not saved by the person yet".into(),
                };
                let waits = match (of.state, of.changes.len()) {
                    (ProjectState::Ready, changed) => {
                        format!(", {changed} changed files wait for the person's yes")
                    }
                    _ => String::new(),
                };
                format!("- {}: {whose}{waits}", of.name)
            })
            .collect()
    }

    /// Brings the changes into the person's folder, or a new project into the
    /// folder `to`. All of it or nothing.
    pub(crate) fn accept(&self, id: &str, to: Option<&Path>) -> Result<(), ProjectProblem> {
        let _ground = self.0.hold(id)?;
        let mut project = self.0.get(id).ok_or(ProjectProblem::Folder)?;
        if project.state != ProjectState::Ready {
            return Ok(());
        }
        let copy = self.0.copy(id);
        // Read anew: what is accepted is what lies there.
        let now = prints(&copy)?;
        project.changes = changes(&project.base, &now);
        let not = |_| ProjectProblem::Folder;
        match &project.folder {
            Some(folder) => {
                let before = self.0.folder.join(id).join("before");
                let _ = fs::remove_dir_all(&before);
                bring(
                    folder,
                    &copy,
                    &before,
                    &project.changes,
                    &project.base,
                    &now,
                )?;
            }
            None => {
                let to = to.ok_or(ProjectProblem::Folder)?;
                let to = to.canonicalize().map_err(not)?;
                let taken = |name: &str| to.join(name).symlink_metadata().is_ok();
                let folder = to.join(free(&project.name, taken));
                // It appears whole or not at all.
                let half = tempfile::Builder::new()
                    .prefix(".sandy-")
                    .tempdir_in(&to)
                    .map_err(not)?;
                for path in now.keys() {
                    take(&copy, half.path(), path).map_err(not)?;
                }
                fs::set_permissions(half.path(), fs::Permissions::from_mode(0o755)).map_err(not)?;
                fs::rename(half.path(), &folder).map_err(not)?;
                let _ = half.keep();
                project.folder = Some(folder);
            }
        }
        project.base = now;
        project.changes.clear();
        project.state = ProjectState::Accepted;
        self.0.put(project).map_err(not)?;
        Ok(())
    }

    /// Throws away what was made since it was last accepted.
    pub(crate) fn cancel(&self, id: &str) -> Result<(), ProjectProblem> {
        let _ground = self.0.hold(id)?;
        let mut project = self.0.get(id).ok_or(ProjectProblem::Folder)?;
        if project.state != ProjectState::Ready {
            return Ok(());
        }
        self.0.shut(id);
        project.state = ProjectState::Cancelled;
        project.changes.clear();
        project.base.clear();
        project.show = None;
        // Noted first: what is left of the folder is no change any more.
        self.0.put(project).map_err(|_| ProjectProblem::Folder)?;
        let _ = fs::remove_dir_all(self.0.copy(id));
        Ok(())
    }

    /// Starts it in the fence, waits until it answers and shows it.
    pub(crate) fn show(&self, id: &str, home: Option<PathBuf>) -> Result<(), ProjectProblem> {
        let project = self.0.get(id).ok_or(ProjectProblem::Folder)?;
        let show = project.show.ok_or(ProjectProblem::Folder)?;
        let copy = self.0.copy(id);
        let browser = {
            let browser = self.0.browser.lock();
            Arc::clone(&browser.unwrap_or_else(PoisonError::into_inner))
        };
        if let Some(page) = &show.page {
            let page = page_in(&copy, page).ok_or(ProjectProblem::Folder)?;
            return browser(&page.to_string_lossy()).map_err(|_| ProjectProblem::Folder);
        }
        let (command, address) = show.start.ok_or(ProjectProblem::Folder)?;
        let home = home.ok_or(ProjectProblem::Folder)?;
        let number = {
            let mut state = self.0.lock();
            match state.doors.get(id) {
                Some((_, Door::Open)) => {
                    drop(state);
                    return browser(&address).map_err(|_| ProjectProblem::Folder);
                }
                Some((_, Door::Opening)) => return Ok(()),
                _ => {}
            }
            state.opened += 1;
            let number = state.opened;
            state.doors.insert(id.into(), (number, Door::Opening));
            number
        };
        let inner = Arc::clone(&self.0);
        let id = id.to_owned();
        thread::spawn(move || {
            let mark = inner.folder.join(&id).join("door");
            let closed = inner.folder.parent().unwrap_or(&inner.folder);
            let mine = |door: Option<Door>| {
                let mut state = inner.lock();
                let still = state.doors.get(&id).is_some_and(|(of, _)| *of == number);
                if let Some(door) = door.filter(|_| still) {
                    state.doors.insert(id.clone(), (number, door));
                    drop(state);
                    (inner.changed)();
                }
                still
            };
            // Something else that answers there would be shown in its place.
            let served = (!answers(&address))
                .then(|| Served::start(&copy, &mark, &home, closed, &command).ok())
                .flatten();
            let Some(mut served) = served else {
                mine(Some(Door::Failed));
                return;
            };
            let until = Instant::now() + STARTS;
            while !answers(&address) {
                if !mine(None) {
                    return;
                }
                if Instant::now() >= until || !served.runs() {
                    mine(Some(Door::Failed));
                    return;
                }
                thread::sleep(Duration::from_millis(200));
            }
            if mine(Some(Door::Open)) {
                let _ = browser(&address);
            }
            while mine(None) && served.runs() {
                thread::sleep(Duration::from_millis(200));
            }
            if mine(None) {
                inner.lock().doors.remove(&id);
                (inner.changed)();
            }
        });
        Ok(())
    }

    pub(crate) fn close(&self, id: &str) {
        self.0.shut(id);
    }

    /// Ends what is open, when the program ends.
    pub(crate) fn close_all(&self) {
        let all: Vec<_> = self.0.lock().doors.drain().map(|(id, _)| id).collect();
        for id in all {
            self.0.sweep(&id);
        }
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn copy(&self, id: &str) -> PathBuf {
        self.folder.join(id).join("work")
    }

    fn begun(&self, name: String, ids: &dyn IdSource) -> io::Result<Project> {
        let project = Project {
            id: ids.id("prj_")?,
            name,
            work: None,
            folder: None,
            base: Prints::new(),
            changes: Vec::new(),
            state: ProjectState::Idle,
            done_by: Vec::new(),
            show: None,
        };
        private_dir(&self.folder.join(&project.id))?;
        Ok(project)
    }

    fn get(&self, id: &str) -> Option<Project> {
        self.lock().all.iter().find(|of| of.id == id).cloned()
    }

    fn keep(&self, project: &Project) -> io::Result<()> {
        persist(&self.folder.join(&project.id).join("about.json"), project)
    }

    fn put(&self, project: Project) -> io::Result<()> {
        self.keep(&project)?;
        let mut state = self.lock();
        if let Some(of) = state.all.iter_mut().find(|of| of.id == project.id) {
            *of = project;
        }
        Ok(())
    }

    /// Keeps everybody else from it while the person decides.
    fn hold(self: &Arc<Self>, id: &str) -> Result<Ground, ProjectProblem> {
        if !self.lock().working.insert(id.to_owned()) {
            return Err(ProjectProblem::Busy);
        }
        Ok(Ground {
            inner: Arc::clone(self),
            id: id.to_owned(),
            folder: self.copy(id),
        })
    }

    /// Ends what runs of it for the person.
    fn shut(&self, id: &str) {
        if self.lock().doors.remove(id).is_some() {
            (self.changed)();
        }
    }

    /// Ends whatever still runs in its copy.
    fn sweep(&self, id: &str) {
        for of in [self.copy(id), self.folder.join(id).join("door")] {
            if let Ok(mark) = confine::mark(&of) {
                confine::sweep(&mark);
            }
        }
    }
}

/// A name that a folder can have.
fn plain(name: &str) -> String {
    let name = name.replace(['/', ':', '\\'], " ");
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let words: Vec<_> = name.split_whitespace().collect();
    words.join(" ").trim_start_matches('.').to_owned()
}

fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// The name, or with the first number that nothing else has.
fn free(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut names = (1..).map(|number| match number {
        1 => name.to_owned(),
        _ => format!("{name} {number}"),
    });
    names.find(|name| !taken(name)).unwrap_or_default()
}

/// A page of the project, also when a link leads there.
fn page_in(copy: &Path, page: &str) -> Option<PathBuf> {
    let copy = copy.canonicalize().ok()?;
    let page = copy.join(page).canonicalize().ok()?;
    let kind = page.extension()?.to_str()?.to_lowercase();
    (page.starts_with(&copy) && page.is_file() && PAGES.contains(&&*kind)).then_some(page)
}

/// Where a server of this computer answers.
fn here(address: &str) -> Option<Vec<SocketAddr>> {
    let rest = address.strip_prefix("http://")?;
    let place = rest.split(['/', '?', '#']).next()?;
    let (host, port) = place.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    if !matches!(host, "localhost" | "127.0.0.1") || address.contains(['"', '\\', ' ']) {
        return None;
    }
    (host, port).to_socket_addrs().ok().map(Iterator::collect)
}

fn answers(address: &str) -> bool {
    let wait = Duration::from_millis(300);
    let places = here(address).unwrap_or_default();
    places
        .iter()
        .any(|place| TcpStream::connect_timeout(place, wait).is_ok())
}

fn browse(what: &str) -> io::Result<()> {
    let opened = Command::new("/usr/bin/open").arg(what).status()?;
    opened
        .success()
        .then_some(())
        .ok_or_else(|| io::ErrorKind::Other.into())
}

/// What lies in a folder. Left out is what the project itself says is made anew,
/// the history of git, and links that lead out of it.
fn prints(root: &Path) -> Result<Prints, ProjectProblem> {
    let not = |_| ProjectProblem::Folder;
    let walk = WalkBuilder::new(root)
        .hidden(false)
        .parents(false)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|entry| {
            !matches!(
                entry.file_name().to_str(),
                Some(".git" | "node_modules" | ".DS_Store")
            )
        })
        .build();
    let (mut all, mut bytes) = (Prints::new(), 0);
    for entry in walk {
        let entry = entry.map_err(|_| ProjectProblem::Folder)?;
        let Some(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        let within = path
            .strip_prefix(root)
            .map_err(|_| ProjectProblem::Folder)?;
        // A name that is no text cannot be told to anybody.
        let Some(name) = within.to_str() else {
            continue;
        };
        let print = if kind.is_symlink() {
            let to = fs::read_link(path).map_err(not)?;
            if !stays(within, &to) {
                continue;
            }
            format!("link {}", to.display())
        } else if kind.is_file() {
            let about = entry.metadata().map_err(|_| ProjectProblem::Folder)?;
            bytes += about.len();
            let mut digest = Sha256::new();
            io::copy(
                &mut File::open(path).map_err(not)?,
                &mut Digester(&mut digest),
            )
            .map_err(not)?;
            let runs = about.permissions().mode() & 0o111 != 0;
            let hex: String = digest
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            format!("{} {hex}", if runs { "runs" } else { "file" })
        } else {
            continue;
        };
        all.insert(name.to_owned(), print);
        if all.len() > MOST_FILES || bytes > MOST_BYTES {
            return Err(ProjectProblem::TooBig);
        }
    }
    Ok(all)
}

struct Digester<'a>(&'a mut Sha256);
impl io::Write for Digester<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Whether a link at `from` leads to somewhere within the same folder.
fn stays(from: &Path, to: &Path) -> bool {
    let mut depth = from.components().count() as i64 - 1;
    to.components().all(|part| {
        match part {
            Component::Normal(_) => depth += 1,
            Component::ParentDir => depth -= 1,
            Component::CurDir => {}
            _ => return false,
        }
        depth >= 0
    })
}

fn changes(base: &Prints, now: &Prints) -> Vec<(String, Change)> {
    let new = now.iter().filter_map(|(path, print)| {
        let change = match base.get(path) {
            None => Change::Added,
            Some(before) if before != print => Change::Changed,
            Some(_) => return None,
        };
        Some((path.clone(), change))
    });
    let gone = base.keys().filter(|path| !now.contains_key(*path));
    new.chain(gone.map(|path| (path.clone(), Change::Removed)))
        .collect()
}

/// Makes the copy the same as the person's folder, but for what is left out.
fn follow(folder: &Path, copy: &Path) -> Result<Prints, ProjectProblem> {
    let not = |_| ProjectProblem::Folder;
    let theirs = prints(folder)?;
    let ours = prints(copy)?;
    for (path, change) in changes(&ours, &theirs) {
        match change {
            Change::Removed => fs::remove_file(copy.join(&path)).map_err(not)?,
            Change::Added | Change::Changed => take(folder, copy, &path).map_err(not)?,
        }
    }
    Ok(theirs)
}

/// Copies one file or link in the place of what is there.
fn take(from: &Path, to: &Path, path: &str) -> io::Result<()> {
    let (from, place) = (from.join(path), to.join(path));
    let parent = place.parent().ok_or(io::ErrorKind::NotFound)?;
    fs::create_dir_all(parent)?;
    // A link among the folders on the way would lead somewhere else.
    if !parent.canonicalize()?.starts_with(to.canonicalize()?) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let half = tempfile::Builder::new()
        .prefix(".sandy-")
        .tempdir_in(parent)?;
    let new = half.path().join("new");
    if from.symlink_metadata()?.is_symlink() {
        symlink(fs::read_link(&from)?, &new)?;
    } else {
        fs::copy(&from, &new)?;
    }
    fs::rename(&new, &place)
}

/// Brings the changes from the copy into the person's folder. What they replace is
/// kept in `before`, and put back when one of them fails.
fn bring(
    folder: &Path,
    copy: &Path,
    before: &Path,
    changes: &[(String, Change)],
    base: &Prints,
    now: &Prints,
) -> Result<(), ProjectProblem> {
    let theirs = prints(folder)?;
    let left: Vec<_> = changes
        .iter()
        // One that is there already was brought before Sandy ended in the middle.
        .filter(|(path, _)| theirs.get(path) != now.get(path))
        .collect();
    for (path, _) in &left {
        let known = theirs.get(path) == base.get(path);
        // One that is left out of what is looked at is there all the same.
        let hidden = !theirs.contains_key(path) && folder.join(path).symlink_metadata().is_ok();
        if !known || hidden {
            return Err(ProjectProblem::Changed);
        }
    }
    let mut brought = Vec::new();
    let done = left.iter().try_for_each(|(path, change)| {
        if *change != Change::Added {
            take(folder, before, path)?;
        }
        brought.push((path, change));
        match change {
            Change::Removed => fs::remove_file(folder.join(path)),
            Change::Added | Change::Changed => take(copy, folder, path),
        }
    });
    done.map_err(|_: io::Error| {
        for (path, change) in brought {
            let _ = match change {
                Change::Added => fs::remove_file(folder.join(path)),
                Change::Changed | Change::Removed => take(before, folder, path),
            };
        }
        ProjectProblem::Folder
    })
}
