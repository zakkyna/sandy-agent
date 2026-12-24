use sandy_core::ports::{Clock, UnixMillis};
use sandy_core::protocol::{PROTOCOL, Query, RefusalCode, Reply, Request, View, decode_request};
use std::fs::{self, DirBuilder};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub type OpenError = io::Error;

pub struct Workspace {
    opened_at: UnixMillis,
    closed: AtomicBool,
}

pub fn open_workspace(
    directory: &Path,
    clock: impl Clock + 'static,
) -> Result<Workspace, OpenError> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(directory)?;
    if !fs::metadata(directory)?.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            "workspace is not a directory",
        ));
    }
    Ok(Workspace {
        opened_at: clock.now(),
        closed: AtomicBool::new(false),
    })
}

impl Workspace {
    pub fn opened_at(&self) -> UnixMillis {
        self.opened_at
    }
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }
    pub fn query(&self, query: Query) -> Reply {
        if self.closed.load(Ordering::SeqCst) {
            return Reply::refused(RefusalCode::Unavailable);
        }
        match query {
            Query::GetOverview { view_ref } if view_ref == "general" => Reply::Ok {
                protocol: PROTOCOL,
                view: View {
                    view_ref,
                    revision: "0".into(),
                    results: vec![],
                    questions: vec![],
                    work: vec![],
                },
            },
            Query::GetOverview { .. } => Reply::refused(RefusalCode::Unavailable),
        }
    }
    pub fn submit(&self, bytes: &[u8]) -> Reply {
        if self.closed.load(Ordering::SeqCst) {
            return Reply::refused(RefusalCode::Unavailable);
        }
        match decode_request(bytes) {
            Ok(Request::Query(query)) => self.query(query),
            Err(code) => Reply::refused(code),
        }
    }
}
