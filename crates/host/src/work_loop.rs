//! Turns stored messages into work and runs it, one step at a time.
use crate::files::artifacts::Files;
use crate::files::menu_pdf::title_for;
use crate::files::price_list::{DeclaredFormat, read_price_list};
use crate::run_work::{Step, run_next};
use crate::store::attempts::{Lane, MenuJob};
use crate::store::interpret::Unread;
use crate::workspace::Workspace;
use sandy_core::ports::{
    Artifact, Artifacts, Documents, Heard, HeardFile, Interpreter, Reading, Session, Worker,
};
use sandy_core::protocol::RefusalCode;
use sandy_core::work::menu::Question;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Larger files are stored, but not read as a list.
const MAX_LIST_BYTES: u64 = 1024 * 1024;
const IDLE_WAIT: Duration = Duration::from_secs(30);
const ERROR_WAIT: Duration = Duration::from_secs(1);

/// The stored copies of attached files. A source id names the content, so this
/// never needs the database, which a publishing transaction holds.
pub(crate) struct Inputs<'a>(pub(crate) &'a Files);

fn source_id(size: u64, digest: &str) -> String {
    format!("inp_{size}_{digest}")
}

impl Documents for Inputs<'_> {
    fn read(&self, source_id: &str) -> Option<Vec<u8>> {
        let (size, digest) = source_id.strip_prefix("inp_")?.split_once('_')?;
        self.0
            .open(&Artifact {
                digest: digest.into(),
                size: size.parse().ok()?,
            })
            .ok()
    }
}

fn heard(workspace: &Workspace, message: &Unread) -> Heard {
    let documents = Inputs(&workspace.files);
    let files = message
        .files
        .iter()
        .map(|file| {
            let source_id = source_id(file.size, &file.digest);
            let list = (file.size <= MAX_LIST_BYTES)
                .then(|| documents.read(&source_id))
                .flatten()
                .ok_or_else(|| Question::UnsupportedFormat {
                    text: String::new(),
                })
                .and_then(|bytes| {
                    read_price_list(
                        &bytes,
                        &source_id,
                        &file.digest[..16],
                        DeclaredFormat::default(),
                    )
                });
            HeardFile {
                source_id,
                name: file.name.clone(),
                list,
            }
        })
        .collect();
    Heard {
        text: message.text.clone(),
        output_language: message.output_language.clone(),
        files,
    }
}

/// Reads the oldest unread message and either starts its work or answers it.
fn read_next(workspace: &Workspace, interpreter: &dyn Interpreter) -> Result<bool, RefusalCode> {
    let session = workspace.local_session()?;
    let id = |prefix| {
        workspace
            .ids
            .id(prefix)
            .map_err(|_| RefusalCode::StorageUnavailable)
    };
    for message in workspace.store.unread(&session)? {
        let heard = heard(workspace, &message);
        let done = match interpreter.interpret(&heard) {
            Reading::Say(said) => workspace.store.say(
                &message.message,
                &said.body(interpreter.scripted()),
                &id("chg_")?,
                workspace.clock.now(),
            ),
            Reading::MakeList {
                source_id,
                language,
            } => {
                let name = heard
                    .files
                    .iter()
                    .find(|file| file.source_id == source_id)
                    .map_or("", |file| file.name.as_str());
                let job = MenuJob {
                    title: title_for(name, &language),
                    source_id,
                    language,
                    lane: Lane::Interactive,
                    uses: Vec::new(),
                };
                let ids = (id("wrk_")?, id("qst_")?, id("chg_")?);
                workspace
                    .store
                    .begin_list(&session, &message.message, &job, ids)
            }
        };
        match done {
            Ok(()) => return Ok(true),
            // Read by someone else since the list was taken.
            Err(RefusalCode::Conflict) => {}
            Err(code) => return Err(code),
        }
    }
    Ok(false)
}

/// One round: reads one message, or else takes one step of work. Returns
/// whether anything happened.
pub fn step(
    workspace: &Workspace,
    interpreter: &dyn Interpreter,
    worker: &dyn Worker,
) -> Result<bool, RefusalCode> {
    let read = read_next(workspace, interpreter);
    if read == Ok(true) {
        return read;
    }
    let session = || {
        workspace.local_session().unwrap_or_else(|_| Session {
            grants: Vec::new(),
            ..Session::owner()
        })
    };
    let ran = run_next(workspace, &session, worker, &Inputs(&workspace.files))? != Step::Idle;
    read?;
    Ok(ran)
}

/// Works until the workspace closes.
pub fn run(workspace: &Workspace, interpreter: &dyn Interpreter, worker: &dyn Worker) {
    while !workspace.closed.load(Ordering::SeqCst) {
        let seen = workspace.signals();
        match step(workspace, interpreter, worker) {
            Ok(true) => {}
            Ok(false) => workspace.wait(Some(seen), IDLE_WAIT),
            Err(_) => workspace.wait(None, ERROR_WAIT),
        }
    }
}
