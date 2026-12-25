use crate::files::inspect_pdf::inspect_pdf;
use crate::store::attempts::{Acceptance, Leased, Next, Seen};
use crate::store::{Check, CheckOutcome};
use crate::workspace::Workspace;
use sandy_core::ports::{
    Artifacts, Assignment, Cancellation, Documents, Operation, Said, Session, Worker, WorkerReply,
};
use sandy_core::protocol::RefusalCode;
use sandy_core::work::card::Row;
use sandy_core::work::menu::{self, CheckState, ExpectedMenu, SourceVersion, VerificationStatus};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

pub use crate::store::attempts::{INTERACTIVE_TURNS, SLOTS};
pub const LEASE_MS: u64 = 600_000;
pub const MAX_OUTPUT_BYTES: usize = 20 * 1024 * 1024;
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Idle,
    Finished(String),
    Asked(String),
    Unfinished(String),
    Late(String),
}
fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
struct Cancel<'a> {
    workspace: &'a Workspace,
    session: &'a dyn Fn() -> Session,
    lease: &'a Leased,
}
impl Cancellation for Cancel<'_> {
    fn cancelled(&self) -> bool {
        self.workspace.closed.load(Ordering::SeqCst)
            || !self.workspace.store.lease_is_live(
                &(self.session)(),
                &self.lease.attempt_id,
                self.lease.generation,
                self.workspace.clock.now(),
            )
    }
}
fn result(work: &str, value: Result<(), RefusalCode>, step: Step) -> Result<Step, RefusalCode> {
    match value {
        Ok(()) => Ok(step),
        Err(RefusalCode::Conflict) => Ok(Step::Late(work.into())),
        Err(e) => Err(e),
    }
}
fn id(workspace: &Workspace, prefix: &str) -> Result<String, RefusalCode> {
    workspace
        .ids
        .id(prefix)
        .map_err(|_| RefusalCode::StorageUnavailable)
}
/// The rows as the page words them.
fn printed(rows: &[menu::PriceRow]) -> Vec<Row> {
    rows.iter()
        .map(|row| Row {
            name: row.name.clone(),
            amount: menu::format_rupiah(row.amount),
        })
        .collect()
}
/// What a question is about. Only one about the current request is answered by
/// replacing that request.
enum About<'a> {
    Request(&'a menu::MenuContext),
    Other,
}
fn ask(
    workspace: &Workspace,
    session: &dyn Fn() -> Session,
    lease: &Leased,
    question: menu::Question,
    about: About<'_>,
) -> Result<Step, RefusalCode> {
    let work = &lease.work_id;
    let mut detail = question.detail();
    let about_request = matches!(about, About::Request(_));
    if let About::Request(context) = about {
        let choices: Vec<_> = menu::choices(&question, &lease.current.instruction, context)
            .into_iter()
            .map(|choice| {
                let mut offered = json!({"choiceId":choice.id,"name":choice.name,"amount":menu::format_rupiah(choice.amount),"change":{"kind":"text_choice","text":choice.text}});
                if let Some(row) = choice.row {
                    offered["row"] = row.into();
                }
                offered
            })
            .collect();
        if !choices.is_empty() {
            detail["choices"] = choices.into();
        }
    }
    result(
        work,
        workspace.store.ask(
            &session(),
            lease,
            workspace.clock.now(),
            (&detail, about_request),
            &id(workspace, "qst_")?,
            &id(workspace, "chg_")?,
        ),
        Step::Asked(work.clone()),
    )
}
fn fail(
    workspace: &Workspace,
    session: &dyn Fn() -> Session,
    lease: &Leased,
) -> Result<Step, RefusalCode> {
    let work = &lease.work_id;
    result(
        work,
        workspace.store.fail(
            &session(),
            lease,
            workspace.clock.now(),
            &id(workspace, "chg_")?,
        ),
        Step::Unfinished(work.clone()),
    )
}
pub(crate) fn source_changed(lease: &Leased, found: Option<&str>) -> Check {
    let version = |digest: &str| format!("{}@{} {}", lease.source_id, &digest[..16], digest);
    Check {
        name: "source_unchanged".into(),
        outcome: if found.is_some() {
            CheckOutcome::Fail
        } else {
            CheckOutcome::Missing
        },
        evidence: sandy_core::work::checks::evidence(
            None,
            &version(&lease.digest),
            &found.map(version).unwrap_or_default(),
        ),
    }
}
fn release_orphans(workspace: &Workspace) {
    let Ok(mut orphaned) = workspace.orphaned.lock() else {
        return;
    };
    orphaned.retain(|(attempt, generation)| {
        id(workspace, "chg_")
            .and_then(|change| workspace.store.release(attempt, *generation, &change))
            .is_err()
    });
}
pub fn run_next(
    workspace: &Workspace,
    session: &dyn Fn() -> Session,
    worker: &dyn Worker,
    documents: &dyn Documents,
) -> Result<Step, RefusalCode> {
    if workspace.closed.load(Ordering::SeqCst) {
        return Err(RefusalCode::Unavailable);
    }
    release_orphans(workspace);
    let (bytes, lease) = loop {
        let look = workspace.store.looks();
        let sources = workspace.store.watched_sources(&session())?;
        let bytes: BTreeMap<_, _> = sources
            .into_iter()
            .map(|s| {
                let b = documents.read(&s);
                (s, b)
            })
            .collect();
        let observed = bytes
            .iter()
            .map(|(s, b)| (s.clone(), b.as_ref().map(|b| hash(b))))
            .collect();
        match workspace.store.next_lease(
            &session(),
            look,
            &observed,
            workspace.clock.now(),
            &id(workspace, "att_")?,
            &id(workspace, "chg_")?,
        )? {
            Next::Stale => {}
            Next::Idle => return Ok(Step::Idle),
            Next::Leased(lease) => break (bytes, *lease),
        }
    };
    workspace.store.hook("after_lease");
    let attempt = (lease.attempt_id.clone(), lease.generation);
    let step = run_leased(workspace, session, worker, documents, &bytes, lease);
    if step == Err(RefusalCode::StorageUnavailable) {
        if let Ok(mut orphaned) = workspace.orphaned.lock() {
            orphaned.push(attempt);
        }
        release_orphans(workspace);
    }
    step
}
fn run_leased(
    workspace: &Workspace,
    session: &dyn Fn() -> Session,
    worker: &dyn Worker,
    documents: &dyn Documents,
    bytes: &BTreeMap<String, Option<Vec<u8>>>,
    lease: Leased,
) -> Result<Step, RefusalCode> {
    let Some(Some(source_bytes)) = bytes.get(&lease.source_id) else {
        return Err(RefusalCode::StorageUnavailable);
    };
    let source = SourceVersion {
        source_id: lease.source_id.clone(),
        version: lease.digest[..16].into(),
        digest: lease.digest.clone(),
    };
    let list = match crate::files::price_list::read_price_list(
        source_bytes,
        &source.source_id,
        &source.version,
        crate::files::price_list::DeclaredFormat::default(),
    ) {
        Ok(v) => v,
        Err(q) => return ask(workspace, session, &lease, q, About::Other),
    };
    let list = menu::PriceList {
        name: lease.name.clone(),
        ..list
    };
    let with_total = lease.operation == Operation::ListTotalPdf;
    let list = match if with_total {
        menu::for_total(list)
    } else {
        Ok(list)
    } {
        Ok(v) => v,
        Err(q) => return ask(workspace, session, &lease, q, About::Other),
    };
    if lease.unfollowed {
        let question = menu::Question::UnclearOperation {
            text: String::new(),
        };
        return ask(workspace, session, &lease, question, About::Other);
    }
    let current = &lease.current;
    let replay = match menu::replay(list, &lease.earlier, &current.instruction) {
        Ok(v) => v,
        Err(q) => return ask(workspace, session, &lease, q, About::Other),
    };
    let context = replay.context;
    let applied: Vec<String> = replay
        .applied
        .iter()
        .chain([&lease.earlier.len()])
        .filter_map(|index| lease.references.get(*index).cloned())
        .collect();
    if let Err(q) = menu::ground_again(current, &context) {
        return ask(workspace, session, &lease, q, About::Request(&context));
    }
    let expected = match ExpectedMenu::from_instruction(&current.instruction, &context) {
        Ok(v) => v.with_title(&lease.title),
        Err(q) => return ask(workspace, session, &lease, q, About::Request(&context)),
    };
    let expected = match if with_total {
        expected.with_total()
    } else {
        Ok(expected)
    } {
        Ok(v) => v,
        Err(q) => return ask(workspace, session, &lease, q, About::Other),
    };
    let now = context.approved.as_ref().unwrap_or(&context.original);
    let same = menu::already_so(&current.instruction, &context).and_then(|at| now.rows.get(at));
    if let Some(same) = same {
        let answer = Said::Unchanged {
            name: same.name.clone(),
            amount: menu::format_rupiah(same.amount),
        };
        if workspace.store.unchanged(
            &session(),
            &lease,
            workspace.clock.now(),
            (&printed(&now.rows), &answer.body(worker.scripted())),
            &id(workspace, "chg_")?,
        )? {
            return Ok(Step::Finished(lease.work_id));
        }
    }
    let (proposal, artifact) = if let Some(saved) = &lease.saved {
        saved.clone()
    } else {
        let assignment = Assignment {
            work_id: lease.work_id.clone(),
            attempt_id: lease.attempt_id.clone(),
            generation: lease.generation,
            direction_revision: lease.revision.clone(),
            instruction: current.instruction.clone(),
            operation: lease.operation,
            base: context
                .approved
                .clone()
                .unwrap_or_else(|| context.original.clone()),
            changes: expected.changes().to_vec(),
            title: lease.title.clone(),
            language: lease.language.clone(),
            total: expected.total(),
            deadline: lease.deadline,
            max_output_bytes: MAX_OUTPUT_BYTES,
        };
        let reply = worker.run(
            &assignment,
            &Cancel {
                workspace,
                session,
                lease: &lease,
            },
        );
        let candidate = match reply {
            WorkerReply::Question(q) => {
                return ask(workspace, session, &lease, q, About::Request(&context));
            }
            WorkerReply::Failed => return fail(workspace, session, &lease),
            WorkerReply::Proposal(p) => p,
        };
        if candidate.output.is_empty() || candidate.output.len() > MAX_OUTPUT_BYTES {
            return fail(workspace, session, &lease);
        }
        let _lock = workspace
            .artifact_lock
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let staged = workspace
            .files
            .stage(&candidate.output)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        workspace.store.hook("before_promote");
        let artifact = workspace
            .files
            .promote(staged)
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        workspace.store.hook("after_promote_before_candidate");
        match workspace.store.save_candidate(
            &session(),
            &lease,
            workspace.clock.now(),
            &candidate.proposal,
            &artifact,
        ) {
            Ok(()) => {}
            Err(RefusalCode::Conflict) => return Ok(Step::Late(lease.work_id)),
            Err(e) => return Err(e),
        }
        workspace.store.hook("after_candidate");
        (candidate.proposal, artifact)
    };
    let current_bytes = documents.read(&lease.source_id);
    let current_digest = current_bytes.as_ref().map(|b| hash(b));
    let artifact_bytes = match workspace.files.open(&artifact) {
        Ok(v) => v,
        Err(_) => return fail(workspace, session, &lease),
    };
    let (checks, passed, document) = if current_digest.as_deref() != Some(&lease.digest) {
        (
            vec![source_changed(&lease, current_digest.as_deref())],
            false,
            inspect_pdf(&artifact_bytes).ok(),
        )
    } else {
        let (verification, document) =
            match crate::files::verify_saved(&artifact_bytes, &source, &expected, &proposal) {
                Some(v) => v,
                None => return fail(workspace, session, &lease),
            };
        let passed = matches!(verification.status, VerificationStatus::Checked { .. });
        let checks = verification
            .checks
            .into_iter()
            .map(|c| Check {
                name: c.name.into(),
                outcome: match c.state {
                    CheckState::Pass => CheckOutcome::Pass,
                    CheckState::Fail => CheckOutcome::Fail,
                    CheckState::Missing => CheckOutcome::Missing,
                },
                evidence: c.evidence,
            })
            .collect();
        (checks, passed, Some(document))
    };
    let seen = document.map(|document| Seen {
        document,
        total: with_total,
        file_rows: printed(&context.original.rows),
        scripted: worker.scripted(),
    });
    if workspace.closed.load(Ordering::SeqCst) {
        return Err(RefusalCode::Unavailable);
    }
    let change = id(workspace, "chg_")?;
    let new_result = id(workspace, "res_")?;
    match workspace.store.accept(
        &session(),
        &lease,
        workspace.clock.now(),
        Acceptance {
            checks,
            passed,
            source: current_digest.as_deref(),
            reread: &|| documents.read(&lease.source_id).map(|b| hash(&b)),
            applied: &applied,
            artifact: &artifact,
            seen: seen.as_ref(),
            files: &workspace.files,
            change: &change,
            new_result: &new_result,
        },
    ) {
        Ok(true) => Ok(Step::Finished(lease.work_id)),
        Ok(false) => Ok(Step::Unfinished(lease.work_id)),
        Err(RefusalCode::Conflict) => Ok(Step::Late(lease.work_id)),
        Err(e) => Err(e),
    }
}
