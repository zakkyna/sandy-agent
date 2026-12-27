//! T10b loopback trial. The owner confirms a key on the computer. The key alone
//! never grants access again after removal, a new invitation or a restore.
use crate::files::artifacts::private_dir;
use crate::link;
use crate::workspace::Workspace;
use iroh::endpoint::Connection;
use iroh::{Endpoint, PublicKey, SecretKey};
use sandy_core::ports::{Session, UnixMillis};
use sandy_core::protocol::{PROTOCOL, RefusalCode, Reply};
use sandy_core::protocol_phones::{
    Asking, Control, Device, Invitation, PhoneRequest, PhoneView, Removed,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, Weak};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use tokio::sync::oneshot;

const FIVE_MINUTES: Duration = Duration::from_secs(300);
pub(crate) const CONFIRM_WITHIN: Duration = Duration::from_secs(120);

#[derive(Clone, Deserialize, Serialize)]
struct Grant {
    id: String,
    key: PublicKey,
    name: String,
    since: UnixMillis,
}

/// Outside the chat and its backups. This is a private, loopback-only test
/// identity. A real phone release needs system credential storage on both ends.
#[derive(Clone, Deserialize, Serialize)]
struct Book {
    workspace: String,
    authority: String,
    secret: SecretKey,
    port: u16,
    grants: Vec<Grant>,
    gone: Vec<Removed>,
}

impl Book {
    fn open(dir: &Path, workspace: &Workspace) -> io::Result<Self> {
        let id = workspace.store.workspace_id();
        let authority = workspace
            .local_session()
            .map_err(|_| io::Error::other("workspace unavailable"))?
            .authority_generation;
        let mut book = Self {
            workspace: id.to_string(),
            authority,
            secret: SecretKey::generate(),
            port: 0,
            grants: Vec::new(),
            gone: Vec::new(),
        };
        if !dir.try_exists()? {
            return Ok(book);
        }
        private_dir(dir)?;
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
            .open(dir.join("trial.json"))
        {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(book),
            result => result?,
        };
        let meta = file.metadata()?;
        if !meta.is_file()
            || meta.mode() & 0o077 != 0
            || meta.uid() != nix::unistd::Uid::current().as_raw()
        {
            return Err(io::Error::other("phone list must be private"));
        }
        let saved: Self = serde_json::from_reader(file)?;
        if saved.workspace == book.workspace && saved.authority == book.authority {
            return Ok(saved);
        }
        // A restored chat has a new authority. Keep this computer's address
        // so old phones can learn of removal, but carry no grants across.
        if saved.workspace == book.workspace {
            book.secret = saved.secret;
            book.port = saved.port;
        }
        book.gone = saved.gone;
        book.gone
            .extend(saved.grants.into_iter().map(|grant| Removed {
                phone_id: grant.id,
                name: grant.name,
            }));
        book.save(dir)?;
        Ok(book)
    }

    fn save(&self, dir: &Path) -> io::Result<()> {
        private_dir(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, self)?;
        file.as_file().sync_all()?;
        file.persist(dir.join("trial.json")).map_err(|e| e.error)?;
        File::open(dir)?.sync_all()
    }
}

struct Open {
    view: Invitation,
    code: String,
    until: Instant,
}

struct Pending {
    view: Asking,
    id: String,
    connection: Connection,
    answer: oneshot::Sender<()>,
    until: Instant,
}

struct State {
    book: Book,
    endpoint: Option<Endpoint>,
    open: Option<Open>,
    pending: Option<Pending>,
    live: HashMap<String, Connection>,
}

impl State {
    fn expire(&mut self, now: UnixMillis) {
        let expired = |until, expires: UnixMillis| Instant::now() >= until || now.0 >= expires.0;
        if self
            .open
            .as_ref()
            .is_some_and(|v| expired(v.until, v.view.expires))
        {
            self.open = None;
        }
        if self.pending.as_ref().is_some_and(|v| {
            expired(v.until, v.view.expires)
                || v.connection.close_reason().is_some()
                || v.answer.is_closed()
        }) {
            self.pending = None;
        }
    }
    fn view(&self) -> PhoneView {
        PhoneView {
            code: self.open.as_ref().map(|o| o.view.clone()),
            asking: self.pending.as_ref().map(|p| p.view.clone()),
            devices: self
                .book
                .grants
                .iter()
                .map(|g| Device {
                    phone_id: g.id.clone(),
                    name: g.name.clone(),
                    since: g.since,
                    connected: self
                        .live
                        .get(&g.id)
                        .is_some_and(|conn| conn.close_reason().is_none()),
                })
                .collect(),
            gone: self.book.gone.clone(),
        }
    }
    fn active(&self) -> bool {
        !self.book.grants.is_empty() || self.open.is_some() || self.pending.is_some()
    }
}

pub(crate) struct Phones {
    dir: PathBuf,
    runtime: Handle,
    workspace: Weak<Workspace>,
    state: RwLock<State>,
}

fn unavailable<T>(_: T) -> RefusalCode {
    RefusalCode::StorageUnavailable
}

impl Phones {
    pub(crate) fn new(
        workspace: &Arc<Workspace>,
        dir: PathBuf,
        runtime: Handle,
    ) -> io::Result<Self> {
        let book = Book::open(&dir, workspace)?;
        Ok(Self {
            dir,
            runtime,
            workspace: Arc::downgrade(workspace),
            state: RwLock::new(State {
                book,
                endpoint: None,
                open: None,
                pending: None,
                live: HashMap::new(),
            }),
        })
    }

    fn listen(&self, state: &mut State) -> Result<(), RefusalCode> {
        if state.endpoint.is_none() {
            let port = state.book.port;
            let endpoint = self
                .runtime
                .block_on(link::endpoint(&state.book.secret, port))
                .map_err(unavailable)?;
            state.book.port = endpoint.bound_sockets()[0].port();
            self.runtime
                .spawn(link::accept(endpoint.clone(), self.workspace.clone()));
            state.endpoint = Some(endpoint);
        }
        Ok(())
    }

    fn close_unused(&self, state: &mut State) {
        if !state.active()
            && let Some(endpoint) = state.endpoint.take()
        {
            self.runtime.spawn(async move { endpoint.close().await });
        }
    }

    pub(crate) fn resume(&self) {
        if let Ok(mut state) = self.state.write()
            && !state.book.grants.is_empty()
        {
            // The computer can still remove a phone when its old port is busy.
            let _ = self.listen(&mut state);
        }
    }

    pub(crate) fn busy(&self, now: UnixMillis) -> bool {
        // A long file read must not hold up the desktop socket's accept loop.
        let Ok(mut state) = self.state.try_write() else {
            return true;
        };
        state.expire(now);
        self.close_unused(&mut state);
        state.active()
    }

    pub(crate) fn desktop(
        &self,
        workspace: &Workspace,
        session: &Session,
        request: PhoneRequest,
    ) -> Result<Reply, RefusalCode> {
        let authority = match &request {
            PhoneRequest::GetPhones { .. } => &session.authority_generation,
            PhoneRequest::ControlPhones {
                authority_generation,
                ..
            } => authority_generation,
        };
        workspace.store.authorize(session, authority)?;
        let mut state = self.state.write().map_err(unavailable)?;
        if *authority != state.book.authority {
            return Err(RefusalCode::Expired);
        }
        let now = workspace.clock.now();
        state.expire(now);
        if let PhoneRequest::ControlPhones {
            control,
            asking_id,
            phone_id,
            ..
        } = request
        {
            match control {
                Control::OpenCode => {
                    if state.pending.is_some() || state.book.grants.len() >= 8 {
                        return Err(RefusalCode::Conflict);
                    }
                    if state.open.is_none() {
                        let code = workspace.ids.id("").map_err(unavailable)?;
                        self.listen(&mut state)?;
                        let ticket = serde_json::json!({
                            "link": 1,
                            "host": state.book.secret.public().to_string(),
                            "port": state.book.port,
                            "code": code,
                        })
                        .to_string();
                        state.open = Some(Open {
                            view: Invitation {
                                ticket,
                                expires: UnixMillis(now.0 + FIVE_MINUTES.as_millis() as u64),
                            },
                            code,
                            until: Instant::now() + FIVE_MINUTES,
                        });
                    }
                }
                Control::CloseCode => state.open = None,
                Control::Confirm | Control::Decline => {
                    let waiting = state
                        .pending
                        .as_ref()
                        .filter(|p| Some(&p.view.asking_id) == asking_id.as_ref())
                        .ok_or(RefusalCode::Conflict)?;
                    if control == Control::Confirm {
                        let mut book = state.book.clone();
                        book.grants.push(Grant {
                            id: waiting.id.clone(),
                            key: waiting.connection.remote_id(),
                            name: waiting.view.name.clone(),
                            since: now,
                        });
                        book.save(&self.dir).map_err(unavailable)?;
                        state.book = book;
                        if let Some(waiting) = state.pending.take() {
                            let _ = waiting.answer.send(());
                        }
                    } else {
                        state.pending = None;
                    }
                }
                Control::Disconnect => {
                    let mut book = state.book.clone();
                    let at = book
                        .grants
                        .iter()
                        .position(|g| Some(&g.id) == phone_id.as_ref())
                        .ok_or(RefusalCode::Conflict)?;
                    let grant = book.grants.remove(at);
                    book.gone.push(Removed {
                        phone_id: grant.id.clone(),
                        name: grant.name,
                    });
                    book.save(&self.dir).map_err(unavailable)?;
                    state.book = book;
                    if let Some(conn) = state.live.remove(&grant.id) {
                        conn.close(link::REMOVED.into(), b"");
                    }
                }
            }
        }
        Ok(Reply::Phones {
            protocol: PROTOCOL,
            phones: state.view(),
        })
    }

    /// Even a wrong attempt consumes the invitation. An answer on the computer
    /// names the particular request on screen, never just the phone name.
    pub(crate) fn ask(
        &self,
        workspace: &Workspace,
        conn: &Connection,
        code: &str,
        name: String,
    ) -> Option<(String, String, oneshot::Receiver<()>)> {
        let mut state = self.state.write().ok()?;
        let now = workspace.clock.now();
        state.expire(now);
        let open = state.open.take()?;
        if open.code != code
            || state.book.grants.iter().any(|g| g.key == conn.remote_id())
            || name.trim() != name
            || name.is_empty()
            || name.len() > 120
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || " ._-'()".contains(c))
        {
            return None;
        }
        let id = workspace.ids.id("phone_").ok()?;
        let number = format!("{:04}", getrandom::u32().ok()? % 10_000);
        let (answer, wait) = oneshot::channel();
        state.pending = Some(Pending {
            view: Asking {
                asking_id: workspace.ids.id("ask_").ok()?,
                name,
                number: number.clone(),
                expires: UnixMillis(now.0 + CONFIRM_WITHIN.as_millis() as u64),
            },
            id: id.clone(),
            connection: conn.clone(),
            answer,
            until: Instant::now() + CONFIRM_WITHIN,
        });
        Some((id, number, wait))
    }

    pub(crate) fn connect(&self, conn: &Connection, id: &str) -> bool {
        let Ok(mut state) = self.state.write() else {
            return false;
        };
        if !state
            .book
            .grants
            .iter()
            .any(|g| g.id == id && g.key == conn.remote_id())
        {
            return false;
        }
        if let Some(old) = state.live.insert(id.to_owned(), conn.clone()) {
            old.close(link::UNAVAILABLE.into(), b"");
        }
        true
    }

    /// Keep the read grant through the workspace transaction. Disconnect waits
    /// for this command, then closes this connection before returning.
    pub(crate) fn exchange(
        &self,
        workspace: &Workspace,
        conn: &Connection,
        id: &str,
        bytes: &[u8],
    ) -> Option<Reply> {
        let state = self.state.read().ok()?;
        let live = state.live.get(id)?;
        if live.stable_id() != conn.stable_id()
            || live.remote_id() != conn.remote_id()
            || conn.close_reason().is_some()
        {
            return None;
        }
        let mut owner = workspace.local_session().ok()?;
        if owner.authority_generation != state.book.authority {
            return None;
        }
        owner.grants.retain(|channel| channel == "general");
        if owner.grants.is_empty() {
            return None;
        }
        Some(workspace.phone_request(&owner, bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandy_core::ports::Clock;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Time(Arc<AtomicU64>);
    impl Clock for Time {
        fn now(&self) -> UnixMillis {
            UnixMillis(self.0.load(Ordering::SeqCst))
        }
    }

    // Owner, U25: not even an unused invitation survives its five minutes.
    #[test]
    fn an_unused_invitation_expires_and_the_next_code_is_new() {
        let at = Arc::new(AtomicU64::new(10_000));
        let folder = tempfile::tempdir().unwrap();
        let desk =
            Arc::new(crate::workspace::open_workspace(folder.path(), Time(at.clone())).unwrap());
        let _link = link::start(&desk, folder.path()).unwrap();
        let ask = |open: bool| {
            let request = if open {
                serde_json::json!({"protocol":PROTOCOL,"operation":"ControlPhones","authorityGeneration":"1","control":"open_code"})
            } else {
                serde_json::json!({"protocol":PROTOCOL,"operation":"GetPhones"})
            };
            let Reply::Phones { phones, .. } =
                desk.submit(&Session::owner(), request.to_string().as_bytes())
            else {
                panic!("phone control refused")
            };
            phones.code
        };
        let first = ask(true).unwrap();
        assert_eq!(first.expires, UnixMillis(310_000));
        at.store(309_999, Ordering::SeqCst);
        assert!(ask(false).is_some());
        at.store(310_000, Ordering::SeqCst);
        assert!(ask(false).is_none());
        let second = ask(true).unwrap();
        assert!(second.ticket != first.ticket);
    }
}
