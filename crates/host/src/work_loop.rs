//! Turns stored messages into work and runs it, one step at a time.
use crate::files::artifacts::Files;
use crate::files::menu_pdf::title_for;
use crate::files::price_list::{DeclaredFormat, read_price_list};
use crate::run_work::{Step, run_next};
use crate::store::attempts::{Lane, MenuJob};
use crate::store::interpret::{Attached, Unread};
use crate::workspace::Workspace;
use sandy_core::ports::{
    Artifact, Artifacts, Documents, Heard, HeardFile, Interpreter, ListChoice, Operation, Reading,
    Said, Session, Worker,
};
use sandy_core::protocol::RefusalCode;
use sandy_core::use_cases::choose_target::{Listed, Pointers, Target, choose_target};
use sandy_core::work::menu::{
    Asked, PriceList, Question, Rupiah, asked, changes_list, format_rupiah, wants_total,
};
use std::sync::atomic::Ordering;
use std::time::Duration;

const MAX_CHOICES: usize = 6;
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

fn read_files(workspace: &Workspace, files: &[Attached]) -> Vec<HeardFile> {
    let documents = Inputs(&workspace.files);
    files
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
                })
                .map(|list| PriceList {
                    name: file.name.clone(),
                    ..list
                });
            HeardFile {
                source_id,
                name: file.name.clone(),
                list,
            }
        })
        .collect()
}

/// What Sandy can do for a message it does not understand: a list from the
/// file in question, or a new price in the list made of it.
fn what_works(
    workspace: &Workspace,
    interpreter: &dyn Interpreter,
    session: &Session,
    message: &Unread,
    files: &[HeardFile],
) -> Result<Said, RefusalCode> {
    let earlier;
    let files = if files.is_empty() {
        earlier = read_files(workspace, &workspace.store.last_files(&message.message)?);
        &earlier
    } else {
        files
    };
    let Some(first) = files.first() else {
        return Ok(Said::CannotDoYet {
            name: None,
            amount: None,
        });
    };
    let nothing = Said::NothingForFile {
        name: first.name.clone(),
    };
    let [file] = files else {
        return Ok(nothing);
    };
    let Ok(list) = &file.list else {
        return Ok(nothing);
    };
    let lists = workspace.store.lists(session, &message.channel)?;
    let own = lists
        .iter()
        .find(|own| !own.stopped && own.source_id == file.source_id);
    let Some(own) = own else {
        // Offered only when the sentence behind the button would make the list.
        let reading = interpreter.interpret(&Heard {
            text: format!("make a PDF from {}", file.name),
            output_language: message.output_language.clone(),
            files: vec![file.clone()],
        });
        return Ok(match reading {
            Reading::MakeList { .. } => Said::CannotDoYet {
                name: Some(file.name.clone()),
                amount: None,
            },
            _ => nothing,
        });
    };
    let offered = own.finished.iter().flatten().find_map(|row| {
        let digits: String = row.amount.chars().filter(char::is_ascii_digit).collect();
        let thousands = digits.parse::<u64>().ok()? / 1000 + 1;
        let new = format_rupiah(Rupiah(thousands.checked_mul(1000)?));
        let sentence = format!("ubah {} jadi {new}", row.name);
        changes_list(&sentence, list).then(|| (row.name.clone(), new))
    });
    Ok(match offered {
        Some((name, amount)) => Said::CannotDoYet {
            name: Some(name),
            amount: Some(amount),
        },
        None => nothing,
    })
}

/// What one sentence about an existing list comes to.
enum Sentence {
    Say(Said),
    Correct { work: String, token: String },
}

fn sentence(
    workspace: &Workspace,
    session: &Session,
    message: &Unread,
) -> Result<Sentence, RefusalCode> {
    let documents = Inputs(&workspace.files);
    let lists = workspace.store.lists(session, &message.channel)?;
    let read: Vec<_> = lists
        .iter()
        .map(|list| {
            documents.read(&list.source_id).and_then(|bytes| {
                // Only names and amounts are read, so no version is needed.
                let rows =
                    read_price_list(&bytes, &list.source_id, "", DeclaredFormat::default()).ok()?;
                Some(PriceList {
                    name: list.name.clone(),
                    ..rows
                })
            })
        })
        .collect();
    let listed: Vec<Listed> = lists
        .iter()
        .zip(&read)
        .map(|(list, rows)| Listed {
            work: list.work.clone(),
            messages: list.messages.clone(),
            result: list.result.as_ref().map(|(id, _, _)| id.clone()),
            asking: list.asking,
            stopped: list.stopped,
            items: rows
                .iter()
                .flat_map(|rows| &rows.rows)
                .map(|row| row.name.clone())
                .collect(),
        })
        .collect();
    let pointers = Pointers {
        follows: message.follows.as_deref(),
        reply_to: message.reply_to.as_deref(),
        result: message.result.as_deref(),
    };
    Ok(match choose_target(&message.text, pointers, &listed) {
        Target::NoList => Sentence::Say(Said::NeedsFile),
        Target::Stopped => Sentence::Say(Said::ListStopped),
        Target::Unclear => Sentence::Say(Said::WhichFile {
            choices: lists
                .iter()
                .filter(|list| !list.stopped)
                .filter_map(|list| {
                    let (result_id, version, title) = list.result.clone()?;
                    Some(ListChoice {
                        result_id,
                        version,
                        title,
                        name: list.name.clone(),
                    })
                })
                .take(MAX_CHOICES)
                .collect(),
        }),
        Target::List(work) => {
            let target = lists.iter().zip(&read).find(|(list, _)| list.work == work);
            let (list, rows) = target.ok_or(RefusalCode::Unavailable)?;
            // A file that cannot be read is left to the run, which says so.
            if rows
                .as_ref()
                .is_some_and(|rows| !changes_list(&message.text, rows))
            {
                Sentence::Say(Said::CannotDoYet {
                    name: None,
                    amount: None,
                })
            } else {
                Sentence::Correct {
                    work: list.work.clone(),
                    token: list.token.clone(),
                }
            }
        }
    })
}

/// Starts a follow-up that is due, then reads the oldest unread message and
/// either starts its work, corrects a list or answers it. Returns whether
/// anything happened.
pub fn read_next(
    workspace: &Workspace,
    interpreter: &dyn Interpreter,
) -> Result<bool, RefusalCode> {
    let session = workspace.local_session()?;
    let id = |prefix| {
        workspace
            .ids
            .id(prefix)
            .map_err(|_| RefusalCode::StorageUnavailable)
    };
    let started = workspace
        .store
        .start_follow_up(&session, || Ok((id("chg_")?, id("wrk_")?)))?;
    let say = |message: &str, said: Said| {
        workspace.store.say(
            message,
            &said.body(interpreter.scripted()),
            &id("chg_")?,
            workspace.clock.now(),
        )
    };
    for message in workspace.store.unread(&session)? {
        let mut heard = Heard {
            text: message.text.clone(),
            output_language: message.output_language.clone(),
            files: read_files(workspace, &message.files),
        };
        // A request for a list without a file means the file sent last here.
        // The list already made of it keeps what was changed since.
        let mut made = None;
        if heard.files.is_empty() {
            let last = workspace.store.last_files(&message.message)?;
            if let [file] = &last[..]
                && asked(&message.text, &file.name) == Some(Asked::Make)
            {
                let source = source_id(file.size, &file.digest);
                made = workspace
                    .store
                    .lists(&session, &message.channel)?
                    .into_iter()
                    .find(|list| !list.stopped && list.source_id == source);
                heard.files = read_files(workspace, &last);
            }
        }
        let reading = match &made {
            // A list made without a total cannot get one yet.
            Some(list) if !list.with_total && wants_total(&message.text, &list.name) => {
                Reading::Say(Said::CannotDoYet {
                    name: None,
                    amount: None,
                })
            }
            // Nothing would differ, and a correction would drop the question.
            Some(list) if list.asking => Reading::Say(Said::StillAsking),
            Some(list) if list.finished.is_some() => Reading::Say(Said::AlreadyMade {
                name: list.name.clone(),
            }),
            // Not done yet, or it failed: the list is asked for again.
            Some(_) => Reading::Change,
            None => interpreter.interpret(&heard),
        };
        let reply = |said| {
            let said = match said {
                Said::CannotDoYet { .. } => {
                    what_works(workspace, interpreter, &session, &message, &heard.files)?
                }
                said => said,
            };
            say(&message.message, said)
        };
        // The list may have moved meanwhile. The next round reads again.
        let correct = |work: &str, token: &str| {
            workspace
                .store
                .correct(&session, &message, (work, token), &id("chg_")?)
                .map(|_| ())
        };
        let done = match reading {
            Reading::Say(said) => reply(said),
            Reading::Change => match made {
                Some(list) => correct(&list.work, &list.token),
                None => match sentence(workspace, &session, &message)? {
                    Sentence::Say(said) => reply(said),
                    Sentence::Correct { work, token } => correct(&work, &token),
                },
            },
            Reading::MakeList {
                source_id,
                language,
                with_total,
            } => {
                let file = heard.files.iter().find(|file| file.source_id == source_id);
                let name = file.map_or("", |file| file.name.as_str());
                let job = MenuJob {
                    title: title_for(name, &language),
                    source_id,
                    language,
                    lane: Lane::Interactive,
                    uses: Vec::new(),
                };
                let ids = (id("wrk_")?, id("qst_")?, id("chg_")?);
                let operation = if with_total {
                    Operation::ListTotalPdf
                } else {
                    Operation::ListPdf
                };
                workspace
                    .store
                    .begin_list(&session, &message.message, (&job, operation), ids)
            }
        };
        match done {
            Ok(()) => return Ok(true),
            // Read by someone else since the list was taken.
            Err(RefusalCode::Conflict) => {}
            Err(code) => return Err(code),
        }
    }
    Ok(started)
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

/// Works until the workspace closes. A second thread reads while a list is
/// being made, so a correction reaches the running attempt in time.
pub fn run(workspace: &Workspace, interpreter: &(dyn Interpreter + Sync), worker: &dyn Worker) {
    std::thread::scope(|scope| {
        scope.spawn(|| repeat(workspace, || read_next(workspace, interpreter)));
        repeat(workspace, || step(workspace, interpreter, worker));
    });
}

fn repeat(workspace: &Workspace, mut round: impl FnMut() -> Result<bool, RefusalCode>) {
    while !workspace.closed.load(Ordering::SeqCst) {
        let seen = workspace.signals();
        match round() {
            Ok(true) => {}
            Ok(false) => workspace.wait(Some(seen), IDLE_WAIT),
            Err(_) => workspace.wait(None, ERROR_WAIT),
        }
    }
}
