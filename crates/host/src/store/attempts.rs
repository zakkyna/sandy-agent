use super::*;
use crate::files::inspect_pdf::ObservedDocument;
use sandy_core::ports::{Artifact, Operation};
use sandy_core::protocol_control::WorkControl;
use sandy_core::work::card::{self, Row};
use sandy_core::work::impact::{self, Impact, InputKind, Observed, Purpose};
use sandy_core::work::menu::{Approved, Earlier, Proposal};
use sandy_core::work::state::{Reason, WorkState};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;

pub const SLOTS: u32 = 2;
pub const INTERACTIVE_TURNS: u32 = 3;

fn background_turn(recent: &[String], background: u32) -> bool {
    background < SLOTS - 1
        && recent.len() == INTERACTIVE_TURNS as usize
        && recent.iter().all(|lane| lane == "interactive")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Interactive,
    Background,
}
impl Lane {
    fn as_str(self) -> &'static str {
        match self {
            Self::Interactive => "interactive",
            Self::Background => "background",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub kind: sandy_core::work::impact::InputKind,
    pub reference: String,
    pub purpose: sandy_core::work::impact::Purpose,
}
pub struct MenuJob {
    pub source_id: String,
    pub title: String,
    pub language: String,
    pub lane: Lane,
    pub uses: Vec<Use>,
}
pub(crate) struct Leased {
    pub operation: Operation,
    pub work_id: String,
    pub attempt_id: String,
    pub generation: u64,
    pub deadline: UnixMillis,
    pub revision: String,
    pub title: String,
    pub language: String,
    /// The attached file's own name, whose words the request may use.
    pub name: String,
    pub source_id: String,
    pub digest: String,
    pub current: Approved,
    /// The instruction reference of each entry in `earlier`, then of `current`.
    pub references: Vec<String>,
    pub earlier: Vec<Earlier>,
    /// The newest direction is one the menu job cannot apply, such as a date.
    pub unfollowed: bool,
    pub saved: Option<(Proposal, Artifact)>,
}
type GuardRow = (String, String, String, String, i64, i64, String, String);
type SavedRow = (String, i64, Option<String>, Option<String>, Option<i64>);
pub(crate) enum Next {
    /// Another look was committed after this one began, so its files may be old.
    Stale,
    Idle,
    Leased(Box<Leased>),
}
/// What the independent reader saw in the file Sandy is about to save.
pub(crate) struct Seen {
    pub document: ObservedDocument,
    /// Whether the last line of the page is a total.
    pub total: bool,
    pub file_rows: Vec<Row>,
    pub scripted: bool,
}
impl Seen {
    /// What the card shows, written once so showing it never reads the file.
    /// The first version compares with the file, a later one with `previous`.
    fn facts(&self, previous: Option<Vec<Row>>) -> serde_json::Value {
        let document = &self.document;
        let (width, height) = document.page_size;
        let total = document
            .rows
            .last()
            .filter(|row| self.total && row.name == "Total");
        let rows: Vec<Row> = document.rows[..document.rows.len() - usize::from(total.is_some())]
            .iter()
            .map(|row| Row {
                name: row.name.clone(),
                amount: row.amount.clone(),
            })
            .collect();
        let changed = card::changes(previous.as_ref().unwrap_or(&self.file_rows), &rows);
        let share = |value: f32, of: f32| (f64::from(value / of) * 10_000.0).round() / 10_000.0;
        let changes: Vec<_> = changed
            .iter()
            .map(|change| {
                let mut shown = serde_json::json!({"name":rows[change.row].name,"before":change.before,"after":change.after});
                if let Some(&page) = document.row_pages.get(change.row).filter(|page| **page > 1) {
                    shown["page"] = page.into();
                }
                if let Some(Some([left, top, right, bottom])) = document.amount_bounds.get(change.row) {
                    shown["at"] = serde_json::json!([share(*left, width), share(*top, height), share(*right, width), share(*bottom, height)]);
                }
                shown
            })
            .collect();
        let cut = cut(
            document,
            rows.len(),
            changed.first().map(|change| change.row),
        );
        let title = document.title.as_ref().map(|title| title.text.as_str());
        let total = total.map(|row| row.amount.clone());
        let mut facts = serde_json::json!({"title":title.unwrap_or_default(),"items":rows.len(),"page":{"width":width,"height":height},"othersMatch":card::others_match(&self.file_rows, &rows, &changed),"changes":changes,"rows":rows,"scripted":self.scripted,"cut":cut});
        if let Some(total) = total {
            facts["total"] = total.into();
        }
        if document.page_count > 1 {
            facts["pages"] = document.page_count.into();
        }
        facts
    }
}
/// The most lines of a list the picture on a card shows.
const PICTURED: usize = 8;

/// The part of the pictured page a card shows, as shares of its height, cut
/// between lines, and how many of the `items` come after it. It is the page of
/// the `changed` row, else the first.
fn cut(document: &ObservedDocument, items: usize, changed: Option<usize>) -> serde_json::Value {
    let page = changed.and_then(|row| document.row_pages.get(row)).copied();
    let on_page: Vec<usize> = (0..document.rows.len())
        .filter(|&row| document.row_pages.get(row) == Some(&page.unwrap_or(1)))
        .collect();
    let (Some(&first), Some(&last)) = (on_page.first(), on_page.last()) else {
        return serde_json::Value::Null;
    };
    // The items of this page, without a total under them.
    let end_of_items = (last + 1).min(items);
    let lines = end_of_items.saturating_sub(first);
    let from = changed.map_or(first, |row| {
        first
            + (row - first)
                .saturating_sub(PICTURED / 2)
                .min(lines.saturating_sub(PICTURED))
    });
    let to = (from + PICTURED).min(end_of_items);
    let between =
        |above: usize| (document.rows[above].bounds[3] + document.rows[above + 1].bounds[1]) / 2.0;
    let top = if from == first {
        0.0
    } else {
        between(from - 1)
    };
    let bottom = if to == end_of_items {
        document.rows[last].bounds[3] + 12.0
    } else {
        between(to - 1)
    };
    let share =
        |value: f32| (f64::from(value / document.page_size.1) * 10_000.0).round() / 10_000.0;
    serde_json::json!({"top":share(top),"bottom":share(bottom).min(1.0),"more":items - to})
}
/// The rows of the version the person has now.
fn accepted_rows(tx: &Connection, work: &str) -> Result<Option<Vec<Row>>, RefusalCode> {
    let facts: Option<Option<String>> = err(tx
        .query_row(
            "SELECT r.facts FROM current_results c JOIN results r ON r.id=c.result_id AND r.version=c.result_version WHERE c.work_id=?1",
            [work],
            |r| r.get(0),
        )
        .optional())?;
    facts
        .flatten()
        .map(|facts| {
            serde_json::from_str::<serde_json::Value>(&facts)
                .and_then(|mut facts| serde_json::from_value(facts["rows"].take()))
                .map_err(|_| RefusalCode::StorageUnavailable)
        })
        .transpose()
}
pub(crate) struct Acceptance<'a> {
    pub checks: Vec<Check>,
    pub passed: bool,
    pub source: Option<&'a str>,
    /// Reads the source once more, inside the publish transaction.
    pub reread: &'a dyn Fn() -> Option<String>,
    pub applied: &'a [String],
    pub artifact: &'a Artifact,
    pub seen: Option<&'a Seen>,
    pub files: &'a crate::files::artifacts::Files,
    pub change: &'a str,
    pub new_result: &'a str,
}
fn err<T>(r: rusqlite::Result<T>) -> Result<T, RefusalCode> {
    r.map_err(|_| RefusalCode::StorageUnavailable)
}
fn authorize(tx: &Connection, store: &Store, session: &Session) -> Result<(), RefusalCode> {
    queue::active(tx, store)?;
    let authority = ReadTx(tx)
        .authority()
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    submit_message::authorize(session, &authority)
}
fn changes(tx: &Transaction<'_>, channel: &str, change: &str) -> Result<(), RefusalCode> {
    changes_in(tx, &BTreeSet::from([channel.to_string()]), change)
}
/// Records a change once for each channel whose work moved.
pub(super) fn changes_in(
    tx: &Transaction<'_>,
    channels: &BTreeSet<String>,
    change: &str,
) -> Result<(), RefusalCode> {
    for channel in channels {
        write(
            tx,
            "INSERT INTO changes(change_id,channel_id) VALUES(?1,?2)",
            params![format!("{change}_{channel}"), channel],
        )?;
    }
    Ok(())
}
/// The directions and decisions a job depends on.
fn dependencies(db: &Connection, work: &str) -> Result<Vec<(InputKind, String)>, RefusalCode> {
    let mut stmt = err(db.prepare(
        "SELECT kind,reference FROM work_inputs WHERE work_id=?1 AND kind IN ('direction','decision')",
    ))?;
    let rows = err(err(stmt.query_map([work], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    }))?
    .collect::<rusqlite::Result<Vec<_>>>())?;
    Ok(rows
        .into_iter()
        .filter_map(|(kind, reference)| Some((InputKind::parse(&kind)?, reference)))
        .collect())
}
pub(super) fn reads_dependencies(
    db: &Connection,
    session: &Session,
    work: &str,
) -> Result<bool, RefusalCode> {
    for (kind, reference) in dependencies(db, work)? {
        if current_input_revision(db, Some(session), kind, &reference)?.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}
/// What a session that may not read every dependency is told. It does not move
/// when the hidden work does.
pub(super) fn state_without_dependencies(state: WorkState) -> (WorkState, Option<Reason>) {
    match state {
        WorkState::Paused | WorkState::Stopped | WorkState::Waiting | WorkState::PendingInputs => {
            (state, None)
        }
        _ => (WorkState::NeedsReview, Some(Reason::InputHidden)),
    }
}
fn observed(tx: &Transaction<'_>, source: &str, digest: Option<&str>) -> Result<(), RefusalCode> {
    err(tx.execute("INSERT INTO source_state(source_id,digest) VALUES(?1,?2) ON CONFLICT(source_id) DO UPDATE SET digest=excluded.digest WHERE source_state.digest IS NOT excluded.digest", params![source,digest]))?;
    Ok(())
}
fn current_input_revision(
    tx: &Connection,
    session: Option<&Session>,
    kind: InputKind,
    reference: &str,
) -> Result<Option<String>, RefusalCode> {
    match kind {
        InputKind::Source => {
            let row: Option<Option<String>> = err(tx
                .query_row(
                    "SELECT digest FROM source_state WHERE source_id=?1",
                    [reference],
                    |r| r.get(0),
                )
                .optional())?;
            Ok(row.flatten())
        }
        InputKind::Direction => {
            let row: Option<(String, String)> = err(tx
                .query_row(
                    "SELECT channel_id,revision FROM work WHERE id=?1",
                    [reference],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional())?;
            match row {
                Some((channel, revision))
                    if session.is_none_or(|s| s.grants.contains(&channel)) =>
                {
                    Ok(Some(revision))
                }
                _ => Ok(None),
            }
        }
        InputKind::Decision => {
            let revision: Option<String> = err(tx
                .query_row(
                    "SELECT current_revision FROM decisions WHERE id=?1",
                    [reference],
                    |r| r.get(0),
                )
                .optional())?;
            let Some(revision) = revision else {
                return Ok(None);
            };
            if let Some(session) = session
                && !decisions::covers(tx, session, reference)?
            {
                return Ok(None);
            }
            Ok(Some(revision))
        }
    }
}
fn observe_input(
    tx: &Connection,
    session: Option<&Session>,
    kind: InputKind,
    reference: &str,
    pinned: &str,
) -> Result<Observed, RefusalCode> {
    match current_input_revision(tx, session, kind, reference)? {
        None => Ok(Observed::Hidden),
        Some(current) if current == pinned => Ok(Observed::Same),
        Some(_) => Ok(Observed::Changed),
    }
}
fn attempt_dep_inputs(
    tx: &Connection,
    attempt_id: &str,
) -> Result<Vec<(InputKind, String, Purpose, String)>, RefusalCode> {
    let mut stmt = err(tx.prepare(
        "SELECT kind,reference,purpose,revision FROM attempt_inputs WHERE attempt_id=?1 ORDER BY kind,reference",
    ))?;
    let rows = err(err(stmt.query_map([attempt_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    }))?
    .collect::<rusqlite::Result<Vec<_>>>())?;
    let mut out = Vec::new();
    for (kind, reference, purpose, revision) in rows {
        let Some(kind) = InputKind::parse(&kind) else {
            continue;
        };
        let purpose = Purpose::parse(&purpose).ok_or(RefusalCode::StorageUnavailable)?;
        out.push((kind, reference, purpose, revision));
    }
    Ok(out)
}
/// How a result's inputs compare with what it was made from. A changed mention
/// that the owner has already looked at only asks for a redo.
fn result_inputs(
    tx: &Connection,
    session: Option<&Session>,
    work: &str,
    attempt: &str,
) -> Result<Vec<(Purpose, Observed)>, RefusalCode> {
    let mut observations = Vec::new();
    for (kind, reference, mut purpose, pinned) in attempt_dep_inputs(tx, attempt)? {
        let observed = match current_input_revision(tx, session, kind, &reference)? {
            None => Observed::Hidden,
            Some(current) if current == pinned => Observed::Same,
            Some(current) => {
                let settled: bool = err(tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM wording_inputs WHERE work_id=?1 AND kind=?2 AND reference=?3 AND answered=?4)",
                    params![work, kind.as_str(), reference, current],
                    |r| r.get(0),
                ))?;
                if settled {
                    purpose = Purpose::Basis;
                }
                Observed::Changed
            }
        };
        observations.push((purpose, observed));
    }
    Ok(observations)
}
pub(super) fn recheck(
    tx: &Transaction<'_>,
    session: Option<&Session>,
) -> Result<BTreeSet<String>, RefusalCode> {
    let mut touched = BTreeSet::new();
    let rows = {
        let mut stmt = err(tx.prepare(
            "SELECT c.work_id,w.channel_id,w.state,w.reason,w.revision,r.direction_revision,r.attempt_id,c.standing FROM current_results c JOIN results r ON r.id=c.result_id AND r.version=c.result_version JOIN work w ON w.id=c.work_id WHERE r.attempt_id IS NOT NULL ORDER BY w.rowid",
        ))?;
        err(err(stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
            ))
        }))?
        .collect::<rusqlite::Result<Vec<_>>>())?
    };
    for (work_id, channel, state_str, reason_opt, work_rev, result_dir_rev, attempt_id, standing) in
        rows
    {
        if let Some(session) = session
            && !session.grants.contains(&channel)
        {
            continue;
        }
        if session.is_none() && standing != "valid" {
            continue;
        }
        let observations = result_inputs(tx, session, &work_id, &attempt_id)?;
        let impact = impact::classify(&observations);
        let any_hidden = observations.iter().any(|&(_, obs)| obs == Observed::Hidden);
        if session.is_none() && impact == Impact::Unaffected {
            continue;
        }
        let new_standing = match impact {
            Impact::Unaffected => "valid",
            Impact::Invalidated => "redo",
            Impact::Uncertain => "review",
        };
        let mut moved = false;
        if new_standing != standing {
            write(
                tx,
                "UPDATE current_results SET standing=?2 WHERE work_id=?1",
                params![work_id, new_standing],
            )?;
            moved = true;
        }
        let state = WorkState::parse(&state_str);
        let reason = reason_opt.as_deref().and_then(Reason::parse);
        // The person asked for something newer than this result, and only a
        // hidden input kept it from running.
        let freed = !any_hidden
            && result_dir_rev != work_rev
            && reason == Some(Reason::InputHidden)
            && matches!(state, Some(WorkState::Changed | WorkState::NeedsReview));
        let target: Option<(WorkState, Option<Reason>, bool)> = match impact {
            _ if freed => Some((WorkState::Changed, None, false)),
            Impact::Unaffected => {
                let held = matches!(state, Some(WorkState::Changed | WorkState::NeedsReview))
                    && matches!(
                        reason,
                        Some(Reason::InputChanged | Reason::InputHidden | Reason::WordingCheck)
                    );
                // A redo that failed is not needed once the result fits again.
                let moot = matches!(
                    state,
                    Some(WorkState::Changed | WorkState::NeedsReview | WorkState::Interrupted)
                ) && matches!(reason, Some(Reason::WorkerFailed | Reason::ChecksFailed));
                ((held || moot) && result_dir_rev == work_rev).then_some((
                    WorkState::Finished,
                    None,
                    false,
                ))
            }
            Impact::Invalidated => {
                if state == Some(WorkState::Finished)
                    || (state == Some(WorkState::NeedsReview)
                        && matches!(reason, Some(Reason::InputHidden | Reason::WordingCheck)))
                {
                    Some((WorkState::Changed, Some(Reason::InputChanged), true))
                } else {
                    None
                }
            }
            Impact::Uncertain => {
                if state == Some(WorkState::Finished)
                    || (state == Some(WorkState::Changed) && reason == Some(Reason::InputChanged))
                    || (state == Some(WorkState::NeedsReview)
                        && matches!(reason, Some(Reason::InputHidden | Reason::WordingCheck)))
                {
                    let next_reason = if any_hidden {
                        Reason::InputHidden
                    } else {
                        Reason::WordingCheck
                    };
                    Some((WorkState::NeedsReview, Some(next_reason), false))
                } else {
                    None
                }
            }
        };
        if let Some((next_state, next_reason, set_bg)) = target
            && (state != Some(next_state) || reason != next_reason)
        {
            write(
                tx,
                "UPDATE work SET state=?2,reason=?3 WHERE id=?1",
                params![
                    work_id,
                    next_state.as_str(),
                    next_reason.map(Reason::as_str)
                ],
            )?;
            if next_state == WorkState::Finished {
                write(
                    tx,
                    "UPDATE work_jobs SET failures=0 WHERE work_id=?1",
                    [&work_id],
                )?;
            }
            if set_bg {
                err(tx.execute(
                    "UPDATE work_jobs SET lane='background' WHERE work_id=?1 AND lane!='background'",
                    [&work_id],
                ))?;
            }
            moved = true;
        }
        if moved {
            touched.insert(channel.clone());
        }
    }
    if let Some(session) = session {
        let missing = {
            let mut stmt = err(tx.prepare(
                "SELECT w.id,w.channel_id FROM work w LEFT JOIN current_results c ON c.work_id=w.id WHERE c.work_id IS NULL AND w.state='needs_review' AND w.reason='input_hidden' ORDER BY w.rowid",
            ))?;
            err(
                err(stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))))?
                    .collect::<rusqlite::Result<Vec<_>>>(),
            )?
        };
        for (work_id, channel) in missing {
            if !session.grants.contains(&channel) {
                continue;
            }
            let inputs = {
                let mut stmt =
                    err(tx.prepare("SELECT kind,reference FROM work_inputs WHERE work_id=?1"))?;
                err(err(stmt.query_map([&work_id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                }))?
                .collect::<rusqlite::Result<Vec<_>>>())?
            };
            if inputs.is_empty() {
                continue;
            }
            let mut all_visible = true;
            for (kind, reference) in inputs {
                let Some(kind) = InputKind::parse(&kind) else {
                    all_visible = false;
                    break;
                };
                if current_input_revision(tx, Some(session), kind, &reference)?.is_none() {
                    all_visible = false;
                    break;
                }
            }
            if all_visible {
                write(
                    tx,
                    "UPDATE work SET state='changed',reason=NULL WHERE id=?1",
                    [&work_id],
                )?;
                touched.insert(channel.clone());
            }
        }
    }
    Ok(touched)
}
fn guard(
    tx: &Transaction<'_>,
    session: &Session,
    id: &str,
    generation: u64,
    now: UnixMillis,
) -> Result<(String, String, String, String), RefusalCode> {
    let row: Option<GuardRow> = err(tx.query_row("SELECT a.work_id,w.channel_id,w.message_id,a.direction_revision,a.generation,a.lease_expires,a.state,w.state FROM attempts a JOIN work w ON w.id=a.work_id WHERE a.id=?1", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?))).optional())?;
    let (work, channel, message, revision, generation_value, expires, state, work_state) =
        row.ok_or(RefusalCode::Unavailable)?;
    if !session.grants.contains(&channel) {
        return Err(RefusalCode::Unavailable);
    }
    let current: String = err(tx.query_row(
        "SELECT revision FROM work WHERE id=?1",
        [&work],
        |r| r.get(0),
    ))?;
    let lease = sandy_core::use_cases::accept_result::Lease {
        leased: state == "leased",
        generation: generation_value as u64,
        expires: UnixMillis(expires as u64),
        direction_revision: &revision,
    };
    if !sandy_core::use_cases::accept_result::may_report(
        &lease,
        generation,
        WorkState::parse(&work_state).unwrap_or(WorkState::NeedsReview),
        &current,
        now,
    ) {
        return Err(RefusalCode::Conflict);
    }
    Ok((work, channel, message, revision))
}
impl Store {
    pub(crate) fn add_menu_job(
        &self,
        session: &Session,
        work: &str,
        job: &MenuJob,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        self.add_job_in(&tx, session, work, job, Operation::ListPdf)?;
        err(tx.commit())
    }
    pub(super) fn add_job_in(
        &self,
        tx: &Transaction<'_>,
        session: &Session,
        work: &str,
        job: &MenuJob,
        operation: Operation,
    ) -> Result<(), RefusalCode> {
        authorize(tx, self, session)?;
        let row: Option<(String, String)> = err(tx
            .query_row(
                "SELECT channel_id,state FROM work WHERE id=?1",
                [work],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let (channel, state) = row.ok_or(RefusalCode::Unavailable)?;
        if !session.grants.contains(&channel) {
            return Err(RefusalCode::Unavailable);
        }
        let exists: bool = err(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM work_jobs WHERE work_id=?1)",
            [work],
            |r| r.get(0),
        ))?;
        if exists || !matches!(state.as_str(), "pending" | "changed") {
            return Err(RefusalCode::Conflict);
        }
        let mut seen = BTreeSet::new();
        for u in &job.uses {
            if u.kind == InputKind::Source
                || (u.kind == InputKind::Direction && u.reference == work)
                || !seen.insert((u.kind, u.reference.as_str()))
            {
                return Err(RefusalCode::InvalidRequest);
            }
        }
        for u in &job.uses {
            if current_input_revision(tx, Some(session), u.kind, &u.reference)?.is_none() {
                return Err(RefusalCode::Unavailable);
            }
        }
        write(
            tx,
            "INSERT INTO work_jobs(work_id,operation,title,language,lane) VALUES(?1,?2,?3,?4,?5)",
            params![
                work,
                operation.as_str(),
                job.title,
                job.language,
                job.lane.as_str()
            ],
        )?;
        write(
            tx,
            "INSERT INTO work_inputs VALUES(?1,'source',?2,'basis')",
            params![work, job.source_id],
        )?;
        for u in &job.uses {
            write(
                tx,
                "INSERT INTO work_inputs VALUES(?1,?2,?3,?4)",
                params![work, u.kind.as_str(), u.reference, u.purpose.as_str()],
            )?;
        }
        Ok(())
    }
    pub(crate) fn watched_sources(&self, session: &Session) -> Result<Vec<String>, RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        let mut stmt=err(tx.prepare("SELECT DISTINCT i.reference,w.channel_id FROM work_inputs i JOIN work_jobs j ON j.work_id=i.work_id JOIN work w ON w.id=j.work_id WHERE i.kind='source' ORDER BY i.reference"))?;
        let rows = err(err(
            stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        )?
        .collect::<rusqlite::Result<Vec<_>>>())?;
        Ok(rows
            .into_iter()
            .filter(|(_, c)| session.grants.contains(c))
            .map(|(s, _)| s)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect())
    }
    pub(crate) fn next_lease(
        &self,
        session: &Session,
        look: u64,
        seen: &BTreeMap<String, Option<String>>,
        now: UnixMillis,
        attempt_id: &str,
        change: &str,
    ) -> Result<Next, RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        if self.looks() != look {
            return Ok(Next::Stale);
        }
        self.looks.fetch_add(1, Ordering::SeqCst);
        let expired = {
            let mut stmt = err(tx.prepare("SELECT a.id,a.work_id,w.channel_id FROM attempts a JOIN work w ON w.id=a.work_id WHERE a.state='leased' AND a.lease_expires<=?1"))?;
            let rows = err(stmt.query_map([now.0 as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            }))?;
            err(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        let mut touched = BTreeSet::new();
        for (attempt, work, channel) in expired {
            write(
                &tx,
                "UPDATE attempts SET state='expired' WHERE id=?1",
                [&attempt],
            )?;
            write(
                &tx,
                "UPDATE work_jobs SET failures=failures+1 WHERE work_id=?1",
                [&work],
            )?;
            write(
                &tx,
                "UPDATE work SET state=CASE WHEN (SELECT failures FROM work_jobs WHERE work_id=?1)<?2 THEN 'interrupted' ELSE 'needs_review' END,reason='worker_failed' WHERE id=?1 AND state='running'",
                params![work, sandy_core::use_cases::accept_result::MAX_FAILURES],
            )?;
            touched.insert(channel.clone());
        }
        for (source, digest) in seen {
            observed(&tx, source, digest.as_deref())?;
        }
        touched.extend(recheck(&tx, Some(session))?);
        // A question about a file is asked again once the file changes.
        let answered_by_file = {
            let mut stmt = err(tx.prepare("SELECT w.id,w.channel_id,a.reference,a.revision FROM work w JOIN (SELECT t.work_id,i.reference,i.revision FROM attempts t JOIN attempt_inputs i ON i.attempt_id=t.id AND i.kind='source' WHERE t.state='asked' AND t.lease_order=(SELECT max(lease_order) FROM attempts WHERE work_id=t.work_id)) a ON a.work_id=w.id WHERE w.state='waiting' AND EXISTS(SELECT 1 FROM clarifications c WHERE c.work_id=w.id AND c.answered=0) AND NOT EXISTS(SELECT 1 FROM decision_memberships m JOIN decisions d ON d.id=m.decision_id WHERE m.work_id=w.id AND m.end_revision IS NULL AND d.state='asked')"))?;
            let rows = err(stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            }))?;
            err(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        for (work, channel, source, asked_about) in answered_by_file {
            let changed = seen
                .get(&source)
                .and_then(Option::as_ref)
                .is_some_and(|digest| *digest != asked_about);
            if !changed || !session.grants.contains(&channel) {
                continue;
            }
            write(
                &tx,
                "UPDATE clarifications SET answered=1 WHERE work_id=?1 AND answered=0",
                [&work],
            )?;
            write(&tx, "UPDATE work SET state='pending' WHERE id=?1", [&work])?;
            touched.insert(channel);
        }
        let leased: u32 = err(tx.query_row(
            "SELECT count(*) FROM attempts WHERE state='leased'",
            [],
            |r| r.get(0),
        ))?;
        let background: u32 = err(tx.query_row(
            "SELECT count(*) FROM attempts WHERE state='leased' AND lane='background'",
            [],
            |r| r.get(0),
        ))?;
        if leased >= SLOTS {
            changes_in(&tx, &touched, change)?;
            err(tx.commit())?;
            return Ok(Next::Idle);
        }
        let mut stmt=err(tx.prepare("SELECT w.id,w.channel_id,w.message_id,w.revision,j.title,j.language,j.lane,i.reference,j.operation FROM work w JOIN work_jobs j ON j.work_id=w.id JOIN work_inputs i ON i.work_id=w.id AND i.kind='source' AND i.purpose='basis' WHERE w.state IN ('pending','changed','interrupted') ORDER BY CASE j.lane WHEN 'interactive' THEN 0 ELSE 1 END,w.rowid"))?;
        let mut rows = err(err(stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
            ))
        }))?
        .collect::<rusqlite::Result<Vec<_>>>())?;
        drop(stmt);
        let recent = {
            let mut stmt =
                err(tx.prepare("SELECT lane FROM attempts ORDER BY lease_order DESC LIMIT ?1"))?;
            let rows = err(stmt.query_map([INTERACTIVE_TURNS], |r| r.get::<_, String>(0)))?;
            err(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        if background_turn(&recent, background) {
            rows.sort_by_key(|row| row.6 != "background");
        }
        for (work, channel, message, revision, title, language, lane, source, operation) in rows {
            // A kind of job this host does not know is left alone.
            let Some(operation) = Operation::parse(&operation) else {
                continue;
            };
            if lane == "background" && background >= SLOTS - 1 {
                continue;
            }
            if !session.grants.contains(&channel) {
                continue;
            }
            if !seen.contains_key(&source) {
                continue;
            }
            let current_result: Option<(Option<String>, String, String)> = err(tx
                .query_row(
                    "SELECT r.attempt_id,r.direction_revision,c.standing FROM current_results c JOIN results r ON r.id=c.result_id AND r.version=c.result_version WHERE c.work_id=?1",
                    [&work],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional())?;
            if let Some((Some(att_id), dir_rev, standing)) = current_result
                && dir_rev == revision
            {
                let inputs = result_inputs(&tx, Some(session), &work, &att_id)?;
                if standing == "valid" && inputs.iter().all(|&(_, seen)| seen == Observed::Same) {
                    err(tx.execute(
                        "UPDATE attempts SET state='superseded' WHERE work_id=?1 AND state='released'",
                        [&work],
                    ))?;
                    err(tx.execute("DELETE FROM pending_work WHERE work_id=?1", [&work]))?;
                    write(
                        &tx,
                        "UPDATE work SET state='finished',reason=NULL WHERE id=?1",
                        [&work],
                    )?;
                    write(
                        &tx,
                        "UPDATE work_jobs SET failures=0 WHERE work_id=?1",
                        [&work],
                    )?;
                    touched.insert(channel.clone());
                    continue;
                }
                // A redo, however it got here, never settles a question about the
                // wording. A hidden input is held below.
                if inputs.iter().all(|&(_, seen)| seen != Observed::Hidden)
                    && impact::classify(&inputs) == Impact::Uncertain
                {
                    write(
                        &tx,
                        "UPDATE work SET state='needs_review',reason='wording_check' WHERE id=?1",
                        [&work],
                    )?;
                    touched.insert(channel.clone());
                    continue;
                }
            }
            let work_inputs = {
                let mut stmt = err(tx.prepare(
                    "SELECT kind,reference,purpose FROM work_inputs WHERE work_id=?1 ORDER BY kind,reference",
                ))?;
                err(err(stmt.query_map([&work], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                }))?
                .collect::<rusqlite::Result<Vec<_>>>())?
            };
            let mut pinned = Vec::with_capacity(work_inputs.len());
            let mut hidden = false;
            for (kind, reference, purpose) in work_inputs {
                let kind = InputKind::parse(&kind).ok_or(RefusalCode::StorageUnavailable)?;
                let purpose = Purpose::parse(&purpose).ok_or(RefusalCode::StorageUnavailable)?;
                match current_input_revision(&tx, Some(session), kind, &reference)? {
                    Some(rev) => pinned.push((kind, reference, purpose, rev)),
                    None => {
                        hidden = true;
                        break;
                    }
                }
            }
            let digest = if hidden {
                None
            } else {
                pinned
                    .iter()
                    .find(|(kind, reference, _, _)| {
                        *kind == InputKind::Source && *reference == source
                    })
                    .map(|(_, _, _, rev)| rev.clone())
            };
            let Some(digest) = digest else {
                write(
                    &tx,
                    "UPDATE work SET state='needs_review',reason='input_hidden' WHERE id=?1",
                    [&work],
                )?;
                touched.insert(channel.clone());
                continue;
            };
            let digest = &digest;
            let frozen: Option<String>=err(tx.query_row("SELECT s.parts FROM queued_messages q JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE q.claimed_work_id=?1 AND q.state='claimed'",[&work],|r|r.get(0)).optional())?;
            let parts: Vec<MessagePart> = if let Some(body) = frozen {
                serde_json::from_str(&body).map_err(|_| RefusalCode::StorageUnavailable)?
            } else {
                let mut stmt = err(tx.prepare(
                    "SELECT body FROM message_parts WHERE message_id=?1 ORDER BY ordinal",
                ))?;
                let bodies = err(err(stmt.query_map([&message], |r| r.get::<_, String>(0)))?
                    .collect::<rusqlite::Result<Vec<_>>>())?;
                bodies
                    .into_iter()
                    .map(|b| serde_json::from_str(&b).map_err(|_| RefusalCode::StorageUnavailable))
                    .collect::<Result<_, _>>()?
            };
            let text = parts
                .into_iter()
                .filter_map(|p| {
                    if let MessagePart::Text { text, .. } = p {
                        Some(text)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            let mut entries = vec![(message.clone(), text)];
            let mut stmt = err(
                tx.prepare("SELECT revision,body FROM directions WHERE work_id=?1 ORDER BY rowid")
            )?;
            let directions = err(err(stmt.query_map([&work], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }))?
            .collect::<rusqlite::Result<Vec<_>>>())?;
            drop(stmt);
            let mut unfollowed = false;
            for (r, b) in directions {
                let v: serde_json::Value =
                    serde_json::from_str(&b).map_err(|_| RefusalCode::StorageUnavailable)?;
                // Publishing writes an empty body, which is no direction.
                let Some(kind) = v["kind"].as_str() else {
                    continue;
                };
                unfollowed = kind != "text_choice";
                if let Some(t) = v["text"].as_str().filter(|_| !unfollowed) {
                    entries.push((r, t.into()));
                }
            }
            let current_ref = entries
                .last()
                .map(|x| x.0.clone())
                .ok_or(RefusalCode::StorageUnavailable)?;
            // The file each published instruction was last published from.
            let published: BTreeMap<String, String> = {
                let mut stmt = err(tx.prepare("SELECT d.reference,s.revision FROM attempts a JOIN attempt_inputs d ON d.attempt_id=a.id AND d.kind='instruction' JOIN attempt_inputs s ON s.attempt_id=a.id AND s.kind='source' WHERE a.work_id=?1 AND a.state='accepted' ORDER BY a.lease_order"))?;
                let rows = err(stmt.query_map([&work], |r| Ok((r.get(0)?, r.get(1)?))))?;
                err(rows.collect::<rusqlite::Result<_>>())?
            };
            let newest_published = entries
                .iter()
                .rposition(|(reference, _)| published.contains_key(reference));
            let Some((_, current_text)) = entries.pop() else {
                return Err(RefusalCode::StorageUnavailable);
            };
            let mut references = Vec::new();
            let mut earlier = Vec::new();
            for (index, (reference, text)) in entries.into_iter().enumerate() {
                let file = published.get(&reference);
                // Left out for good: something older than a published result that
                // is not in it, and a request Sandy already asked about, which
                // the newer instruction answers.
                let questioned: bool = err(tx.query_row("SELECT EXISTS(SELECT 1 FROM attempts a JOIN attempt_inputs d ON d.attempt_id=a.id AND d.kind='instruction' WHERE a.work_id=?1 AND d.reference=?2 AND a.state='asked')", params![work, reference], |r| r.get(0)))?;
                if file.is_none()
                    && (questioned || newest_published.is_some_and(|newest| index < newest))
                {
                    continue;
                }
                earlier.push(Earlier {
                    published: file.is_some(),
                    entry: Approved {
                        instruction: text,
                        same_source: file.is_none_or(|d| d == digest),
                    },
                });
                references.push(reference);
            }
            references.push(current_ref.clone());
            // An attempt that only asked took no file as its base.
            let first: Option<String>=err(tx.query_row("SELECT i.revision FROM attempts a JOIN attempt_inputs i ON i.attempt_id=a.id AND i.kind='source' WHERE a.work_id=?1 AND a.instruction_ref=?2 AND a.state!='asked' ORDER BY a.rowid LIMIT 1",params![work,current_ref],|r|r.get(0)).optional())?;
            let current = Approved {
                instruction: current_text,
                same_source: first.as_ref().is_none_or(|d| d == digest),
            };
            let released: Option<SavedRow> = err(tx
                .query_row(
                    "SELECT id,generation,proposal,artifact_digest,artifact_size FROM attempts WHERE work_id=?1 AND state='released' AND direction_revision=?2",
                    params![work, revision],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional())?;
            let reusable = match released {
                Some(row) => {
                    let dep_inputs = attempt_dep_inputs(&tx, &row.0)?;
                    let mut same = dep_inputs.len() == pinned.len();
                    if same {
                        for (kind, reference, _, pinned_rev) in dep_inputs {
                            if observe_input(&tx, Some(session), kind, &reference, &pinned_rev)?
                                != Observed::Same
                            {
                                same = false;
                                break;
                            }
                        }
                    }
                    if same { Some(row) } else { None }
                }
                None => None,
            };
            err(tx.execute("UPDATE attempts SET state='superseded' WHERE work_id=?1 AND state='released' AND id!=?2",params![work,reusable.as_ref().map(|x|x.0.as_str()).unwrap_or("")]))?;
            let deadline = now.0.saturating_add(crate::run_work::LEASE_MS);
            let order: i64 = err(tx.query_row(
                "SELECT COALESCE(MAX(lease_order),0)+1 FROM attempts",
                [],
                |r| r.get(0),
            ))?;
            let (id, generation, saved) = if let Some((id, g, p, d, z)) = reusable {
                write(
                    &tx,
                    "UPDATE attempts SET state='leased',generation=generation+1,lease_order=?2,lease_expires=?3,lane=?4 WHERE id=?1",
                    params![id, order, deadline as i64, lane],
                )?;
                let saved = match (p, d, z) {
                    (Some(p), Some(d), Some(z)) => Some((
                        serde_json::from_str(&p).map_err(|_| RefusalCode::StorageUnavailable)?,
                        Artifact {
                            digest: d,
                            size: z as u64,
                        },
                    )),
                    _ => None,
                };
                (id, (g + 1) as u64, saved)
            } else {
                write(
                    &tx,
                    "INSERT INTO attempts(id,work_id,direction_revision,instruction_ref,lane,generation,lease_order,lease_expires,state) VALUES(?1,?2,?3,?4,?5,1,?6,?7,'leased')",
                    params![
                        attempt_id,
                        work,
                        revision,
                        current_ref,
                        lane,
                        order,
                        deadline as i64
                    ],
                )?;
                for (kind, reference, purpose, pinned_rev) in &pinned {
                    write(
                        &tx,
                        "INSERT INTO attempt_inputs VALUES(?1,?2,?3,?4,?5)",
                        params![
                            attempt_id,
                            kind.as_str(),
                            reference,
                            purpose.as_str(),
                            pinned_rev
                        ],
                    )?;
                }
                (attempt_id.to_string(), 1, None)
            };
            write(
                &tx,
                "UPDATE work SET state='running',reason=NULL WHERE id=?1",
                [&work],
            )?;
            touched.insert(channel.clone());
            changes_in(&tx, &touched, change)?;
            let attached = source.rsplit('_').next().unwrap_or_default();
            let name = attached_name(&tx, &message, attached)?.unwrap_or_default();
            let lease = Leased {
                operation,
                work_id: work,
                attempt_id: id,
                generation,
                deadline: UnixMillis(deadline),
                revision,
                title,
                name,
                language,
                source_id: source,
                digest: digest.clone(),
                current,
                references,
                earlier,
                unfollowed,
                saved,
            };
            err(tx.commit())?;
            return Ok(Next::Leased(Box::new(lease)));
        }
        changes_in(&tx, &touched, change)?;
        err(tx.commit())?;
        Ok(Next::Idle)
    }
    pub(crate) fn save_candidate(
        &self,
        session: &Session,
        lease: &Leased,
        now: UnixMillis,
        proposal: &Proposal,
        artifact: &Artifact,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        guard(&tx, session, &lease.attempt_id, lease.generation, now)?;
        write(
            &tx,
            "UPDATE attempts SET proposal=?2,artifact_digest=?3,artifact_size=?4 WHERE id=?1",
            params![
                lease.attempt_id,
                serde_json::to_string(proposal).map_err(|_| RefusalCode::StorageUnavailable)?,
                artifact.digest,
                artifact.size as i64
            ],
        )?;
        err(tx.commit())?;
        Ok(())
    }
    pub(crate) fn ask(
        &self,
        session: &Session,
        lease: &Leased,
        now: UnixMillis,
        (detail, about_request): (&serde_json::Value, bool),
        question: &str,
        change: &str,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        let (work, channel, _, revision) =
            guard(&tx, session, &lease.attempt_id, lease.generation, now)?;
        if about_request && let Some(reference) = lease.references.last() {
            write(
                &tx,
                "INSERT OR REPLACE INTO attempt_inputs VALUES(?1,'instruction',?2,'basis',?3)",
                params![lease.attempt_id, reference, revision],
            )?;
        }
        write(
            &tx,
            "UPDATE attempts SET state='asked' WHERE id=?1",
            [&lease.attempt_id],
        )?;
        write(
            &tx,
            "UPDATE work SET state='waiting',reason=NULL WHERE id=?1",
            [&work],
        )?;
        let code = detail["code"].as_str().ok_or(RefusalCode::InvalidRequest)?;
        write(
            &tx,
            "INSERT INTO clarifications(id,work_id,body,detail) VALUES(?1,?2,?3,?4)",
            params![question, work, code, detail.to_string()],
        )?;
        changes(&tx, &channel, change)?;
        err(tx.commit())?;
        Ok(())
    }
    /// Finishes a change whose file would read the same as the one the person
    /// has: no version is made and the message is answered. Returns false when
    /// there is no such file, so one has to be made.
    pub(crate) fn unchanged(
        &self,
        session: &Session,
        lease: &Leased,
        now: UnixMillis,
        (rows, answer): (&[Row], &serde_json::Value),
        change: &str,
    ) -> Result<bool, RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        let (work, channel, message, _) =
            guard(&tx, session, &lease.attempt_id, lease.generation, now)?;
        let has: Option<String> = err(tx
            .query_row(
                "SELECT json_extract(r.facts,'$.rows') FROM current_results c JOIN results r ON r.id=c.result_id AND r.version=c.result_version WHERE c.work_id=?1 AND c.standing='valid'",
                [&work],
                |r| r.get(0),
            )
            .optional())?;
        if has.and_then(|has| serde_json::from_str::<Vec<Row>>(&has).ok()) != Some(rows.to_vec()) {
            return Ok(false);
        }
        write(
            &tx,
            "UPDATE attempts SET state='superseded' WHERE id=?1",
            [&lease.attempt_id],
        )?;
        err(tx.execute("DELETE FROM pending_work WHERE work_id=?1", [&work]))?;
        write(
            &tx,
            "UPDATE work SET state='finished',reason=NULL WHERE id=?1",
            [&work],
        )?;
        // Under the last thing the person wrote about this list.
        let written: Option<String> = err(tx
            .query_row(
                "SELECT json_extract(body,'$.messageId') FROM directions WHERE work_id=?1 AND json_extract(body,'$.messageId') IS NOT NULL ORDER BY rowid DESC LIMIT 1",
                [&work],
                |r| r.get(0),
            )
            .optional())?;
        write(
            &tx,
            "INSERT OR REPLACE INTO replies(message_id,body,created) VALUES(?1,?2,?3)",
            params![written.unwrap_or(message), answer.to_string(), now.0 as i64],
        )?;
        changes(&tx, &channel, change)?;
        err(tx.commit())?;
        Ok(true)
    }
    pub(crate) fn fail(
        &self,
        session: &Session,
        lease: &Leased,
        now: UnixMillis,
        change: &str,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        let (work, channel, _, _) = guard(&tx, session, &lease.attempt_id, lease.generation, now)?;
        write(
            &tx,
            "UPDATE attempts SET state='failed' WHERE id=?1",
            [&lease.attempt_id],
        )?;
        write(
            &tx,
            "UPDATE work_jobs SET failures=failures+1 WHERE work_id=?1",
            [&work],
        )?;
        write(
            &tx,
            "UPDATE work SET state=CASE WHEN (SELECT failures FROM work_jobs WHERE work_id=?1)<?2 THEN 'interrupted' ELSE 'needs_review' END,reason='worker_failed' WHERE id=?1",
            params![work, sandy_core::use_cases::accept_result::MAX_FAILURES],
        )?;
        changes(&tx, &channel, change)?;
        err(tx.commit())?;
        Ok(())
    }
    pub(crate) fn accept(
        &self,
        session: &Session,
        lease: &Leased,
        now: UnixMillis,
        acceptance: Acceptance<'_>,
    ) -> Result<bool, RefusalCode> {
        let Acceptance {
            mut checks,
            passed,
            source,
            reread,
            applied,
            artifact,
            seen,
            files,
            change,
            new_result,
        } = acceptance;
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, self, session)?;
        let latest_source = reread();
        if latest_source.as_deref() != source {
            checks = vec![crate::run_work::source_changed(
                lease,
                latest_source.as_deref(),
            )];
        }
        let source = latest_source.as_deref();
        self.looks.fetch_add(1, Ordering::SeqCst);
        observed(&tx, &lease.source_id, source)?;
        let (work, _channel, message, revision) =
            guard(&tx, session, &lease.attempt_id, lease.generation, now)?;
        let dep_inputs = attempt_dep_inputs(&tx, &lease.attempt_id)?;
        let mut dep_obs = Vec::new();
        for (kind, reference, purpose, pinned_rev) in dep_inputs {
            if matches!(kind, InputKind::Direction | InputKind::Decision) {
                let observed = observe_input(&tx, Some(session), kind, &reference, &pinned_rev)?;
                dep_obs.push((purpose, observed));
            }
        }
        let dep_impact = impact::classify(&dep_obs);
        let dep_hidden = dep_obs.iter().any(|&(_, obs)| obs == Observed::Hidden);
        if dep_impact != Impact::Unaffected {
            checks.push(Check {
                name: "inputs_unchanged".into(),
                outcome: if dep_hidden {
                    CheckOutcome::Missing
                } else {
                    CheckOutcome::Fail
                },
                // How many inputs changed. Empty when one could not be read.
                evidence: sandy_core::work::checks::evidence(
                    None,
                    "0",
                    &if dep_hidden {
                        String::new()
                    } else {
                        dep_obs
                            .iter()
                            .filter(|&&(_, obs)| obs == Observed::Changed)
                            .count()
                            .to_string()
                    },
                ),
            });
        }
        let source_ok = source == Some(lease.digest.as_str());
        let accepted = source_ok && passed && dep_impact == Impact::Unaffected;
        let latest: Option<String> = err(tx
            .query_row(
                "SELECT id FROM results WHERE work_id=?1 ORDER BY rowid DESC LIMIT 1",
                [&work],
                |r| r.get(0),
            )
            .optional())?;
        let result_id = latest.unwrap_or_else(|| new_result.to_string());
        let version: i64 = err(tx.query_row(
            "SELECT count(*)+1 FROM results WHERE id=?1",
            [&result_id],
            |r| r.get(0),
        ))?;
        let current: Option<String> = err(tx
            .query_row(
                "SELECT result_version FROM current_results WHERE work_id=?1",
                [&work],
                |r| r.get(0),
            )
            .optional())?;
        let result = PublishResult {
            result_id,
            version: version.to_string(),
            outcome_id: work.clone(),
            message_id: message,
            expected_current: current,
            direction_revision: revision,
            source_id: lease.source_id.clone(),
            source_version: lease.digest[..16].into(),
            source_digest: lease.digest.clone(),
            language: lease.language.clone(),
            media_type: "application/pdf".into(),
            purpose: sandy_core::work::menu::MENU_PURPOSE.into(),
            checks,
            verdict: if accepted {
                Verdict::Checked
            } else {
                Verdict::Incomplete
            },
            bytes: Vec::new(),
        };
        let facts = match seen {
            Some(seen) => Some(seen.facts(accepted_rows(&tx, &work)?).to_string()),
            None => None,
        };
        self.publish_in(
            &tx,
            session,
            &result,
            artifact,
            files,
            (change, Some((&lease.attempt_id, facts.as_deref()))),
        )?;
        if accepted {
            for reference in applied {
                write(
                    &tx,
                    "INSERT OR REPLACE INTO attempt_inputs VALUES(?1,'instruction',?2,'basis',?3)",
                    params![lease.attempt_id, reference, result.direction_revision],
                )?;
            }
            write(
                &tx,
                "UPDATE attempts SET state='accepted' WHERE id=?1",
                [&lease.attempt_id],
            )?;
            write(
                &tx,
                "UPDATE work SET state='finished',reason=NULL WHERE id=?1",
                [&work],
            )?;
            write(
                &tx,
                "UPDATE work_jobs SET failures=0 WHERE work_id=?1",
                [&work],
            )?;
            err(tx.execute("DELETE FROM pending_work WHERE work_id=?1", [&work]))?;
        } else {
            write(
                &tx,
                "UPDATE attempts SET state='rejected' WHERE id=?1",
                [&lease.attempt_id],
            )?;
            if source.is_none() || dep_hidden {
                write(
                    &tx,
                    "UPDATE work SET state='needs_review',reason='input_hidden' WHERE id=?1",
                    [&work],
                )?;
            } else if !source_ok || dep_impact == Impact::Invalidated {
                write(
                    &tx,
                    "UPDATE work_jobs SET failures=failures+1 WHERE work_id=?1",
                    [&work],
                )?;
                write(
                    &tx,
                    "UPDATE work SET state=CASE WHEN (SELECT failures FROM work_jobs WHERE work_id=?1)>=?2 THEN 'needs_review' ELSE 'changed' END,reason='input_changed' WHERE id=?1",
                    params![work, sandy_core::use_cases::accept_result::MAX_FAILURES],
                )?;
            } else if dep_impact == Impact::Uncertain {
                write(
                    &tx,
                    "UPDATE work SET state='needs_review',reason='wording_check' WHERE id=?1",
                    [&work],
                )?;
            } else {
                write(
                    &tx,
                    "UPDATE work_jobs SET failures=failures+1 WHERE work_id=?1",
                    [&work],
                )?;
                write(
                    &tx,
                    "UPDATE work SET state=CASE WHEN (SELECT failures FROM work_jobs WHERE work_id=?1)>=?2 THEN 'needs_review' ELSE 'changed' END,reason='checks_failed' WHERE id=?1",
                    params![work, sandy_core::use_cases::accept_result::MAX_FAILURES],
                )?;
            }
        }
        self.hook("before_publish_commit");
        err(tx.commit())?;
        self.hook("after_commit_before_reply");
        Ok(accepted)
    }
    pub(crate) fn lease_is_live(
        &self,
        session: &Session,
        id: &str,
        generation: u64,
        now: UnixMillis,
    ) -> bool {
        let Ok(mut db) = self.db.lock() else {
            return false;
        };
        // Only reads, so it must not wait for a writer.
        let Ok(tx) = db.transaction() else {
            return false;
        };
        authorize(&tx, self, session).is_ok() && guard(&tx, session, id, generation, now).is_ok()
    }
    /// Gives up a lease after a host error, as a restart does. No worker failed,
    /// so none is counted, and a saved candidate stays for the next lease.
    pub(crate) fn release(
        &self,
        attempt: &str,
        generation: u64,
        change: &str,
    ) -> Result<(), RefusalCode> {
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        queue::active(&tx, self)?;
        let row: Option<(String, String)> = err(tx
            .query_row(
                "SELECT w.id,w.channel_id FROM attempts a JOIN work w ON w.id=a.work_id WHERE a.id=?1 AND a.generation=?2 AND a.state='leased'",
                params![attempt, generation as i64],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let Some((work, channel)) = row else {
            return Ok(());
        };
        write(
            &tx,
            "UPDATE attempts SET state='released' WHERE id=?1",
            [attempt],
        )?;
        write(
            &tx,
            "UPDATE work SET state='interrupted' WHERE id=?1 AND state='running'",
            [&work],
        )?;
        changes(&tx, &channel, change)?;
        err(tx.commit())?;
        Ok(())
    }
}

impl Store {
    pub(crate) fn control_work(
        &self,
        session: &Session,
        request: &sandy_core::protocol_control::ControlWork,
        change: std::io::Result<String>,
        now: UnixMillis,
    ) -> Result<Receipt, RefusalCode> {
        use sandy_core::use_cases::control_work::{Outcome, control_work};
        let fingerprint = Sha256Fingerprint.fingerprint(
            &serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?,
        )?;
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = err(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        decisions::authorize_tx(&tx, session, &request.authority_generation, self)?;
        if let Some(receipt) = decisions::replay(&tx, session, &request.command_id, &fingerprint)? {
            return Ok(receipt);
        }
        // A control acts on the real state, so it needs every channel the work
        // does. Hidden and unknown work are refused alike.
        if !decisions::grants_cover(&tx, session, std::slice::from_ref(&request.work_id))?
            || !reads_dependencies(&tx, session, &request.work_id)?
        {
            return Err(RefusalCode::Unavailable);
        }
        type Target = (String, String, String, String, Option<String>);
        let (channel, revision, token, state, reason): Target = err(tx.query_row(
            "SELECT channel_id,revision,token,state,reason FROM work WHERE id=?1",
            [&request.work_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        ))?;
        // Only a Resume answers a question, so a new one never turns a Stop away.
        let same = match request.control {
            WorkControl::Resume => token == request.expected_revision,
            _ => without_asks(&token) == without_asks(&request.expected_revision),
        };
        if !same {
            return Err(RefusalCode::Conflict);
        }
        let state = WorkState::parse(&state).ok_or(RefusalCode::StorageUnavailable)?;
        let next = match control_work(state, request.control) {
            Outcome::Unchanged => state,
            Outcome::Paused => {
                err(tx.execute(
                    "UPDATE attempts SET state='released' WHERE work_id=?1 AND state='leased'",
                    [&request.work_id],
                ))?;
                WorkState::Paused
            }
            Outcome::Stopped => {
                err(tx.execute("UPDATE attempts SET state='stopped' WHERE work_id=?1 AND state IN ('leased','released')", [&request.work_id]))?;
                err(tx.execute(
                    "UPDATE pending_work SET state='held' WHERE work_id=?1",
                    [&request.work_id],
                ))?;
                err(tx.execute(
                    "UPDATE clarifications SET answered=1 WHERE work_id=?1 AND answered=0",
                    [&request.work_id],
                ))?;
                WorkState::Stopped
            }
            Outcome::Resumed => {
                if reason.as_deref() == Some(Reason::WordingCheck.as_str()) {
                    err(tx.execute(
                        "UPDATE wording_inputs SET answered=asked WHERE work_id=?1",
                        [&request.work_id],
                    ))?;
                }
                err(tx.execute(
                    "UPDATE work_jobs SET failures=0,lane='interactive' WHERE work_id=?1",
                    [&request.work_id],
                ))?;
                let waiting: bool = err(tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM clarifications WHERE work_id=?1 AND answered=0) OR EXISTS(SELECT 1 FROM decision_memberships m JOIN decisions d ON d.id=m.decision_id WHERE m.work_id=?1 AND m.end_revision IS NULL AND d.state='asked')",
                    [&request.work_id],
                    |r| r.get(0),
                ))?;
                let claimed: Option<(String,String)> = err(tx.query_row("SELECT q.message_id,s.parts FROM queued_messages q JOIN queue_snapshots s ON s.queue_id=q.id AND s.revision=q.revision WHERE q.claimed_work_id=?1 AND q.state='claimed'", [&request.work_id], |r| Ok((r.get(0)?,r.get(1)?))).optional())?;
                let missing = match claimed {
                    Some((message, parts)) => queue::missing(&tx, &message, &parts)?,
                    None => false,
                };
                let changed: bool = err(tx.query_row("SELECT EXISTS(SELECT 1 FROM pending_work WHERE work_id=?1 AND revision=?2 AND state='queued')", params![request.work_id,revision], |r| r.get(0)))?;
                if waiting {
                    WorkState::Waiting
                } else if missing {
                    WorkState::PendingInputs
                } else if changed {
                    WorkState::Changed
                } else {
                    WorkState::Pending
                }
            }
        };
        if next != state {
            // Counting the control moves the revision a client sees, so one sent
            // before it cannot undo it. The direction revision stays.
            err(tx.execute("UPDATE work SET state=?2,controls=controls+1,reason=CASE WHEN ?2 IN ('stopped','pending','pending_inputs','waiting','changed') THEN NULL ELSE reason END WHERE id=?1", params![request.work_id,next.as_str()]))?;
        }
        let current: Option<(String, String)> = err(tx
            .query_row(
                "SELECT result_id,result_version FROM current_results WHERE work_id=?1",
                [&request.work_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let mut item = serde_json::json!({"workId":request.work_id,"state":next.as_str()});
        if let Some((id, version)) = current {
            item["result"] = serde_json::json!({"resultId":id,"version":version});
        }
        let change = change.map_err(|_| RefusalCode::StorageUnavailable)?;
        changes(&tx, &channel, &change)?;
        let receipt = decisions::finish(
            &tx,
            session,
            &request.command_id,
            &fingerprint,
            &change,
            (vec![request.work_id.clone()], vec![], vec![item]),
            now,
        )?;
        err(tx.commit())?;
        Ok(receipt)
    }
}
