use sandy_core::ports::{Assignment, Cancellation, Documents, Worker, WorkerProposal, WorkerReply};
use sandy_core::work::menu::Proposal;
use sandy_host::files::menu_pdf::{MenuDocument, write_menu_pdf};
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    path::PathBuf,
};

type Action<'a> = Box<dyn FnOnce(&Assignment, &dyn Cancellation) -> Option<WorkerReply> + 'a>;
pub struct FakeWorker<'a> {
    pub runs: Cell<usize>,
    actions: RefCell<VecDeque<Action<'a>>>,
}
impl<'a> FakeWorker<'a> {
    pub fn new() -> Self {
        Self {
            runs: Cell::new(0),
            actions: RefCell::new(VecDeque::new()),
        }
    }
    pub fn push(&self, action: impl FnOnce(&Assignment) -> Option<WorkerReply> + 'a) {
        self.actions
            .borrow_mut()
            .push_back(Box::new(move |assignment, _| action(assignment)));
    }
    pub fn push_cancellable(
        &self,
        action: impl FnOnce(&Assignment, &dyn Cancellation) -> Option<WorkerReply> + 'a,
    ) {
        self.actions.borrow_mut().push_back(Box::new(action));
    }
}
impl Worker for FakeWorker<'_> {
    fn run(&self, assignment: &Assignment, cancellation: &dyn Cancellation) -> WorkerReply {
        self.runs.set(self.runs.get() + 1);
        if let Some(action) = self.actions.borrow_mut().pop_front()
            && let Some(reply) = action(assignment, cancellation)
        {
            return reply;
        }
        honest(assignment)
    }
}
pub fn honest(assignment: &Assignment) -> WorkerReply {
    let mut list = assignment.base.clone();
    for change in &assignment.changes {
        list.rows[change.position as usize].amount = change.amount;
    }
    let changes = assignment
        .changes
        .iter()
        .filter(|c| assignment.base.rows[c.position as usize].amount != c.amount)
        .cloned()
        .collect();
    let output = write_menu_pdf(&MenuDocument {
        title: assignment.title.clone(),
        language: assignment.language.clone(),
        list,
        total: assignment.total,
    })
    .unwrap();
    let digest = Sha256::digest(&output)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    WorkerReply::Proposal(WorkerProposal {
        proposal: Proposal {
            source: assignment.base.source.clone(),
            changes,
            operation: assignment.instruction.clone(),
            output_digest: digest,
        },
        output,
    })
}
pub struct Folder(pub PathBuf);
impl Documents for Folder {
    fn read(&self, source_id: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(source_id)).ok()
    }
}
