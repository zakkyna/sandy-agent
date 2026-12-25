use super::*;
use sandy_core::policy::scope::covers_exactly;
use sandy_core::protocol_decisions::{AnswerDecision, DecisionException, ReviseDirection};
use sandy_core::work::decisions::DecisionValue;
use serde_json::{Value, json};

fn db_error<T>(r: rusqlite::Result<T>) -> Result<T, RefusalCode> {
    r.map_err(|_| RefusalCode::StorageUnavailable)
}
pub(super) fn members(db: &Connection, decision: &str) -> Result<Vec<String>, RefusalCode> {
    let mut stmt = db_error(db.prepare("SELECT work_id FROM decision_memberships WHERE decision_id=?1 AND end_revision IS NULL ORDER BY work_id"))?;
    db_error(db_error(stmt.query_map([decision], |r| r.get(0)))?.collect())
}
/// Whether this session may use the channel of every listed work item now.
/// Unknown work counts as not granted.
pub(super) fn grants_cover(
    db: &Connection,
    session: &Session,
    work: &[String],
) -> Result<bool, RefusalCode> {
    for id in work {
        let channel: Option<String> = db_error(
            db.query_row("SELECT channel_id FROM work WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .optional(),
        )?;
        if !channel.is_some_and(|channel| session.grants.contains(&channel)) {
            return Ok(false);
        }
    }
    Ok(true)
}
/// The work a decision is about. One that everyone left keeps the channels of
/// those who were in it.
pub(super) fn scope(db: &Connection, decision: &str) -> Result<Vec<String>, RefusalCode> {
    let active = members(db, decision)?;
    if !active.is_empty() {
        return Ok(active);
    }
    let mut stmt = db_error(db.prepare(
        "SELECT DISTINCT work_id FROM decision_memberships WHERE decision_id=?1 ORDER BY work_id",
    ))?;
    db_error(db_error(stmt.query_map([decision], |r| r.get(0)))?.collect())
}
/// Unknown decisions have no scope, so they look like hidden ones.
pub(super) fn covers(
    db: &Connection,
    session: &Session,
    decision: &str,
) -> Result<bool, RefusalCode> {
    let work = scope(db, decision)?;
    Ok(!work.is_empty() && grants_cover(db, session, &work)?)
}
/// A receipt names the work it changed, so reading it needs the same channels.
/// Where it also tells how work stands, it needs whatever that work uses.
fn readable(db: &Connection, session: &Session, receipt: Receipt) -> Result<Receipt, RefusalCode> {
    let named: Vec<String> = [&receipt.applied, &receipt.held]
        .into_iter()
        .flatten()
        .flatten()
        .cloned()
        .collect();
    if !grants_cover(db, session, &named)? {
        return Err(RefusalCode::Unavailable);
    }
    for item in &receipt.work {
        let id = item["workId"].as_str().unwrap_or_default();
        if !attempts::reads_dependencies(db, session, id)? {
            return Err(RefusalCode::Unavailable);
        }
    }
    Ok(receipt)
}
fn value_json(value: &DecisionValue) -> Result<String, RefusalCode> {
    serde_json::to_string(value).map_err(|_| RefusalCode::InvalidRequest)
}
pub(super) fn permitted(session: &Session, authority: &str) -> Result<(), RefusalCode> {
    if session.authority_generation != authority {
        return Err(RefusalCode::Expired);
    }
    if session.actor != "owner"
        || session.device_generation != "1"
        || !session.grants.iter().any(|g| g == "general")
    {
        return Err(RefusalCode::Unavailable);
    }
    Ok(())
}

pub(super) fn questions(
    db: &Connection,
    session: &Session,
    now: UnixMillis,
    state: &str,
) -> Result<Vec<Value>, RefusalCode> {
    if session.actor != "owner" {
        return Ok(vec![]);
    }
    let mut stmt = db_error(db.prepare("SELECT d.id,d.current_revision,r.question,r.value FROM decisions d JOIN decision_revisions r ON r.decision_id=d.id AND r.revision=d.current_revision WHERE d.state=?1 AND EXISTS(SELECT 1 FROM decision_memberships m WHERE m.decision_id=d.id AND m.end_revision IS NULL) ORDER BY d.id"))?;
    let rows = db_error(
        db_error(stmt.query_map([state], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        }))?
        .collect::<Result<Vec<_>, _>>(),
    )?;
    let mut result = Vec::new();
    for (decision, revision, question, value) in rows {
        let membership = members(db, &decision)?;
        if !grants_cover(db, session, &membership)? {
            result.extend(summary(db, session, &decision, &question, &value)?);
            continue;
        }
        let mut choices = db_error(db.prepare("SELECT id,label,value FROM decision_choices WHERE decision_id=?1 AND revision=?2 ORDER BY id"))?;
        let choices = db_error(db_error(choices.query_map(params![decision,revision], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))))?.collect::<Result<Vec<_>,_>>())?.into_iter().map(|(id,label,value)| Ok(json!({"choiceId":id,"labelKey":label,"value":serde_json::from_str::<Value>(&value).map_err(|_|RefusalCode::StorageUnavailable)?}))).collect::<Result<Vec<_>,RefusalCode>>()?;
        let scope = scope_ref(
            db,
            session,
            "decision",
            &decision,
            Some(&revision),
            scope_expiry(now),
        )?;
        let mut entry = json!({"decisionId":decision,"revision":revision,"question":question,"value":serde_json::from_str::<Value>(&value).map_err(|_|RefusalCode::StorageUnavailable)?,"members":membership,"scopeRef":scope});
        if state == "asked" {
            entry["choices"] = json!(choices);
        }
        result.push(entry);
    }
    Ok(result)
}

/// The longest time a person may act on what one read showed them.
const SCOPE_LIFE: u64 = 360_000;

/// Whole minutes, so reads close together return the same reference.
fn scope_expiry(now: UnixMillis) -> u64 {
    now.0.saturating_add(SCOPE_LIFE - 1) / 60_000 * 60_000
}

fn scope_ref(
    db: &Connection,
    session: &Session,
    kind: &str,
    id: &str,
    revision: Option<&str>,
    expires: u64,
) -> Result<String, RefusalCode> {
    let ids = if kind == "decision" {
        members(db, id)?
    } else {
        vec![id.to_owned()]
    };
    let mut current = Vec::new();
    for member in ids {
        let direction: String = db_error(db.query_row(
            "SELECT revision FROM work WHERE id=?1",
            [&member],
            |r| r.get(0),
        ))?;
        current.push(json!({"id":member,"revision":direction}));
    }
    let value = json!({"kind":kind,"id":id,"revision":revision,"actor":session.actor,"device":session.device,"deviceGeneration":session.device_generation,"authorityGeneration":session.authority_generation,"members":current,"expires":expires});
    let digest = Sha256Fingerprint.fingerprint(&value)?;
    Ok(format!("scope_{expires}_{}", &digest[..32]))
}

fn matches_scope(
    db: &Connection,
    session: &Session,
    scope: &str,
    kind: &str,
    id: &str,
    revision: Option<&str>,
    now: UnixMillis,
) -> Result<bool, RefusalCode> {
    let Some((expires, _)) = scope.strip_prefix("scope_").and_then(|s| s.split_once('_')) else {
        return Ok(false);
    };
    let Ok(expires) = expires.parse::<u64>() else {
        return Ok(false);
    };
    // A read never offers a longer life than this, so a later one was made up.
    if now.0 >= expires || expires > now.0.saturating_add(SCOPE_LIFE) {
        return Ok(false);
    }
    Ok(scope_ref(db, session, kind, id, revision, expires)? == scope)
}

fn checked_scope(
    tx: &Connection,
    session: &Session,
    scope: &str,
    decision: &str,
    expected: &str,
    now: UnixMillis,
) -> Result<Vec<String>, RefusalCode> {
    let current: Option<String> = db_error(
        tx.query_row(
            "SELECT current_revision FROM decisions WHERE id=?1",
            [decision],
            |r| r.get(0),
        )
        .optional(),
    )?;
    // Unknown and hidden look the same.
    if current.is_none() || !covers(tx, session, decision)? {
        return Err(RefusalCode::Unavailable);
    }
    let members = members(tx, decision)?;
    if current.as_deref() != Some(expected)
        || !matches_scope(
            tx,
            session,
            scope,
            "decision",
            decision,
            Some(expected),
            now,
        )?
    {
        return Err(RefusalCode::Conflict);
    }
    Ok(members)
}

pub(super) fn replay(
    tx: &Connection,
    session: &Session,
    command: &str,
    fingerprint: &str,
) -> Result<Option<Receipt>, RefusalCode> {
    let receipt = ReadTx(tx)
        .receipt(&session.authority_generation, &session.actor, command)
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    match receipt {
        Some((previous, receipt)) if previous == fingerprint => {
            readable(tx, session, receipt).map(Some)
        }
        Some((_, receipt)) => {
            readable(tx, session, receipt)?;
            Err(RefusalCode::Conflict)
        }
        None => Ok(None),
    }
}
/// Gives the work a new direction. `message` is the sentence that asked for it,
/// when the direction came from one.
pub(super) fn advance_work(
    tx: &Transaction<'_>,
    work: &str,
    revision: &str,
    value: &DecisionValue,
    message: Option<&str>,
) -> Result<String, RefusalCode> {
    let channel: Option<String> = db_error(
        tx.query_row("SELECT channel_id FROM work WHERE id=?1", [work], |r| {
            r.get(0)
        })
        .optional(),
    )?;
    let channel = channel.ok_or(RefusalCode::Unavailable)?;
    let mut body = value_json(value)?;
    if let Some(message) = message {
        let mut named: Value =
            serde_json::from_str(&body).map_err(|_| RefusalCode::StorageUnavailable)?;
        named["messageId"] = message.into();
        body = named.to_string();
    }
    write(
        tx,
        "INSERT INTO directions(work_id,revision,body) VALUES(?1,?2,?3)",
        params![work, revision, body],
    )?;
    write(
        tx,
        "UPDATE work SET revision=?2,state=CASE WHEN state IN ('paused','stopped') THEN state ELSE 'changed' END,reason=NULL WHERE id=?1",
        params![work, revision],
    )?;
    db_error(tx.execute("UPDATE attempts SET state='superseded' WHERE work_id=?1 AND state IN ('leased','released')", [work]))?;
    db_error(tx.execute(
        "UPDATE work_jobs SET failures=0,lane='interactive' WHERE work_id=?1",
        [work],
    ))?;
    db_error(tx.execute(
        "UPDATE clarifications SET answered=1 WHERE work_id=?1 AND answered=0",
        [work],
    ))?;
    db_error(tx.execute(
        "UPDATE previews SET state='invalidated' WHERE work_id=?1 AND state='active'",
        [work],
    ))?;
    write(
        tx,
        "INSERT INTO pending_work(work_id,revision,state) VALUES(?1,?2,CASE WHEN (SELECT state FROM work WHERE id=?1)='stopped' THEN 'held' ELSE 'queued' END)",
        params![work, revision],
    )?;
    Ok(channel)
}
pub(super) fn finish(
    tx: &Transaction<'_>,
    session: &Session,
    command: &str,
    fingerprint: &str,
    change: &str,
    references: (Vec<String>, Vec<String>, Vec<Value>),
    now: UnixMillis,
) -> Result<Receipt, RefusalCode> {
    let receipt = Receipt {
        command_id: command.into(),
        change: change.into(),
        message: None,
        work: references.2,
        interpretation: "applied".into(),
        applied: Some(references.0),
        held: Some(references.1),
        draft: None,
        queue: vec![],
    };
    write(
        tx,
        "INSERT INTO receipts(authority_generation,actor,command_id,fingerprint,body,created) VALUES(?1,?2,?3,?4,?5,?6)",
        params![
            session.authority_generation,
            session.actor,
            command,
            fingerprint,
            serde_json::to_string(&receipt).map_err(|_| RefusalCode::StorageUnavailable)?,
            now.0 as i64
        ],
    )?;
    Ok(receipt)
}
pub(super) fn authorize_tx(
    tx: &Connection,
    session: &Session,
    authority: &str,
    store: &Store,
) -> Result<(), RefusalCode> {
    let current = ReadTx(tx)
        .authority()
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    permitted(session, &current)?;
    if authority != current {
        return Err(RefusalCode::Expired);
    }
    queue::active(tx, store)
}
impl Store {
    pub(crate) fn answer_decision(
        &self,
        session: &Session,
        request: &AnswerDecision,
        change: std::io::Result<String>,
        now: UnixMillis,
    ) -> Result<Receipt, RefusalCode> {
        let fingerprint = Sha256Fingerprint.fingerprint(
            &serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?,
        )?;
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db_error(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize_tx(&tx, session, &request.authority_generation, self)?;
        if let Some(receipt) = replay(&tx, session, &request.command_id, &fingerprint)? {
            return Ok(receipt);
        }
        let change = change.map_err(|_| RefusalCode::StorageUnavailable)?;
        let visible = checked_scope(
            &tx,
            session,
            &request.scope_ref,
            &request.decision_id,
            &request.expected_revision,
            now,
        )?;
        let state: String = db_error(tx.query_row(
            "SELECT state FROM decisions WHERE id=?1",
            [&request.decision_id],
            |r| r.get(0),
        ))?;
        if state != "asked" {
            return Err(RefusalCode::Conflict);
        }
        let choice: Option<String> = db_error(
            tx.query_row(
                "SELECT value FROM decision_choices WHERE decision_id=?1 AND revision=?2 AND id=?3",
                params![
                    request.decision_id,
                    request.expected_revision,
                    request.choice_id
                ],
                |r| r.get(0),
            )
            .optional(),
        )?;
        let selected: DecisionValue =
            serde_json::from_str(&choice.ok_or(RefusalCode::InvalidRequest)?)
                .map_err(|_| RefusalCode::StorageUnavailable)?;
        if selected != request.value {
            return Err(RefusalCode::InvalidRequest);
        }
        let exceptions: Vec<String> = request
            .exceptions
            .iter()
            .map(|e| match e {
                DecisionException::Detach { work_ref, .. }
                | DecisionException::Value { work_ref, .. } => work_ref.clone(),
            })
            .collect();
        if !covers_exactly(&visible, &request.included, &exceptions) {
            return Err(RefusalCode::Conflict);
        }
        write(
            &tx,
            "INSERT INTO decision_answers VALUES(?1,?2,?3,?4,?5)",
            params![
                request.decision_id,
                request.expected_revision,
                request.command_id,
                request.choice_id,
                value_json(&request.value)?
            ],
        )?;
        write(
            &tx,
            "INSERT INTO decision_revisions SELECT decision_id,?3,question,?4 FROM decision_revisions WHERE decision_id=?1 AND revision=?2",
            params![
                request.decision_id,
                request.expected_revision,
                change,
                value_json(&request.value)?
            ],
        )?;
        db_error(tx.execute("INSERT INTO decision_choices SELECT decision_id,?3,id,label,value FROM decision_choices WHERE decision_id=?1 AND revision=?2",params![request.decision_id,request.expected_revision,change]))?;
        db_error(tx.execute("UPDATE decision_memberships SET end_revision=?2 WHERE decision_id=?1 AND end_revision IS NULL",params![request.decision_id,change]))?;
        let mut channels = std::collections::BTreeSet::new();
        for (index, work) in visible.iter().enumerate() {
            let exception = request.exceptions.iter().find(|e| match e {
                DecisionException::Detach { work_ref, .. }
                | DecisionException::Value { work_ref, .. } => work_ref == work,
            });
            let value = exception.map_or(&request.value, DecisionException::value);
            if exception.is_none() {
                write(
                    &tx,
                    "INSERT INTO decision_memberships VALUES(?1,?2,?3,NULL)",
                    params![request.decision_id, work, change],
                )?;
            }
            if let Some(exception) = exception {
                {
                    let detached = format!("{change}_detached_{index}");
                    write(
                        &tx,
                        "INSERT INTO decisions(id,current_revision,state) VALUES(?1,?2,'settled')",
                        params![detached, change],
                    )?;
                    write(
                        &tx,
                        "INSERT INTO decision_revisions SELECT ?3,?4,question,?5 FROM decision_revisions WHERE decision_id=?1 AND revision=?2",
                        params![
                            request.decision_id,
                            request.expected_revision,
                            detached,
                            change,
                            value_json(value)?
                        ],
                    )?;
                    write(
                        &tx,
                        "INSERT INTO decision_memberships VALUES(?1,?2,?3,NULL)",
                        params![detached, work, change],
                    )?;
                    db_error(tx.execute("INSERT INTO decision_shares SELECT ?1,s.channel_id,s.access FROM decision_shares s JOIN work w ON w.channel_id=s.channel_id WHERE s.decision_id=?2 AND w.id=?3", params![detached,request.decision_id,work]))?;
                    write(
                        &tx,
                        "INSERT INTO decision_choices VALUES(?1,?2,?3,'decision.detached_value',?4)",
                        params![
                            detached,
                            change,
                            format!("{detached}_choice"),
                            value_json(value)?
                        ],
                    )?;
                }
                let kind = if matches!(exception, DecisionException::Detach { .. }) {
                    "detach"
                } else {
                    "value"
                };
                write(
                    &tx,
                    "INSERT INTO decision_exclusions VALUES(?1,?2,?3,?4,?5)",
                    params![
                        request.decision_id,
                        request.expected_revision,
                        work,
                        kind,
                        value_json(value)?
                    ],
                )?;
            }
            channels.insert(advance_work(
                &tx,
                work,
                &format!("{change}_{index}"),
                value,
                None,
            )?);
        }
        write(
            &tx,
            "UPDATE decisions SET current_revision=?2,state='settled' WHERE id=?1 AND current_revision=?3",
            params![request.decision_id, change, request.expected_revision],
        )?;
        channels.extend(attempts::recheck(&tx, None)?);
        attempts::changes_in(&tx, &channels, &change)?;
        let receipt = finish(
            &tx,
            session,
            &request.command_id,
            &fingerprint,
            &change,
            (request.included.clone(), exceptions, vec![]),
            now,
        )?;
        db_error(tx.commit())?;
        Ok(receipt)
    }
}

impl Store {
    pub(crate) fn revise_direction(
        &self,
        session: &Session,
        request: &ReviseDirection,
        change: std::io::Result<String>,
        now: UnixMillis,
    ) -> Result<Receipt, RefusalCode> {
        let fingerprint = Sha256Fingerprint.fingerprint(
            &serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?,
        )?;
        let mut db = self
            .db
            .lock()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db_error(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize_tx(&tx, session, &request.authority_generation, self)?;
        if let Some(receipt) = replay(&tx, session, &request.command_id, &fingerprint)? {
            return Ok(receipt);
        }
        let change = change.map_err(|_| RefusalCode::StorageUnavailable)?;
        let current: Option<String> = db_error(
            tx.query_row(
                "SELECT token FROM work WHERE id=?1",
                [&request.direction_ref],
                |r| r.get(0),
            )
            .optional(),
        )?;
        if !grants_cover(&tx, session, std::slice::from_ref(&request.direction_ref))? {
            return Err(RefusalCode::Unavailable);
        }
        if current.as_deref().map(without_asks) != Some(without_asks(&request.expected_revision)) {
            return Err(RefusalCode::Conflict);
        }
        let mut stmt = db_error(tx.prepare("SELECT d.id,d.current_revision FROM decisions d JOIN decision_memberships m ON m.decision_id=d.id WHERE m.work_id=?1 AND m.end_revision IS NULL ORDER BY d.id"))?;
        let candidates = db_error(
            db_error(stmt.query_map([&request.direction_ref], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }))?
            .collect::<Result<Vec<_>, _>>(),
        )?;
        drop(stmt);
        let mut scope = None;
        for (decision, revision) in candidates {
            if matches_scope(
                &tx,
                session,
                &request.scope_ref,
                "decision",
                &decision,
                Some(&revision),
                now,
            )? {
                scope = Some((decision, revision));
                break;
            }
        }
        let affected = if let Some((decision, revision)) = scope {
            let visible =
                checked_scope(&tx, session, &request.scope_ref, &decision, &revision, now)?;
            if !visible.contains(&request.direction_ref) {
                return Err(RefusalCode::Conflict);
            }
            write(
                &tx,
                "INSERT INTO decision_revisions SELECT decision_id,?3,question,?4 FROM decision_revisions WHERE decision_id=?1 AND revision=?2",
                params![decision, revision, change, value_json(&request.change)?],
            )?;
            db_error(tx.execute("INSERT INTO decision_choices SELECT decision_id,?3,id,label,value FROM decision_choices WHERE decision_id=?1 AND revision=?2",params![decision,revision,change]))?;
            db_error(tx.execute("UPDATE decision_memberships SET end_revision=?2 WHERE decision_id=?1 AND end_revision IS NULL",params![decision,change]))?;
            for work in &visible {
                write(
                    &tx,
                    "INSERT INTO decision_memberships VALUES(?1,?2,?3,NULL)",
                    params![decision, work, change],
                )?;
            }
            write(
                &tx,
                "UPDATE decisions SET current_revision=?2 WHERE id=?1 AND current_revision=?3",
                params![decision, change, revision],
            )?;
            visible
        } else {
            let valid = matches_scope(
                &tx,
                session,
                &request.scope_ref,
                "direction",
                &request.direction_ref,
                None,
                now,
            )?;
            if !valid {
                return Err(RefusalCode::Conflict);
            }
            vec![request.direction_ref.clone()]
        };
        let mut channels = std::collections::BTreeSet::new();
        for (index, work) in affected.iter().enumerate() {
            channels.insert(advance_work(
                &tx,
                work,
                &format!("{change}_{index}"),
                &request.change,
                None,
            )?);
        }
        channels.extend(attempts::recheck(&tx, None)?);
        attempts::changes_in(&tx, &channels, &change)?;
        let receipt = finish(
            &tx,
            session,
            &request.command_id,
            &fingerprint,
            &change,
            (affected, vec![], vec![]),
            now,
        )?;
        db_error(tx.commit())?;
        Ok(receipt)
    }
}

pub(super) fn direction_scopes(
    db: &Connection,
    session: &Session,
    now: UnixMillis,
    work: &mut [Value],
) -> Result<(), RefusalCode> {
    for item in work {
        let work_id = item["workId"]
            .as_str()
            .ok_or(RefusalCode::StorageUnavailable)?;
        let id = scope_ref(db, session, "direction", work_id, None, scope_expiry(now))?;
        item["scopeRef"] = json!(id);
    }
    Ok(())
}

impl Store {
    pub(crate) fn decision_difference(
        &self,
        session: &Session,
        id: &str,
        decision: bool,
    ) -> Option<Value> {
        let db = self.db.lock().ok()?;
        let authority = ReadTx(&db).authority().ok()?;
        permitted(session, &authority).ok()?;
        let affected = if decision {
            members(&db, id).ok()?
        } else {
            vec![id.to_owned()]
        };
        let covered = if decision {
            covers(&db, session, id)
        } else {
            grants_cover(&db, session, &affected)
        };
        if !covered.ok()? {
            return None;
        }
        if decision {
            let revision: String = db
                .query_row(
                    "SELECT current_revision FROM decisions WHERE id=?1",
                    [id],
                    |r| r.get(0),
                )
                .ok()?;
            return Some(json!({"revision":revision,"members":affected}));
        }
        let mut revision: String = db
            .query_row("SELECT token FROM work WHERE id=?1", [id], |r| r.get(0))
            .ok()?;
        if !super::attempts::reads_dependencies(&db, session, id).ok()? {
            revision = without_asks(&revision).into();
        }
        Some(json!({"revision":revision,"members":affected}))
    }
}

pub(super) fn receipt(
    db: &Connection,
    session: &Session,
    command: &str,
) -> Result<Receipt, RefusalCode> {
    let current = ReadTx(db)
        .authority()
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    permitted(session, &current)?;
    let (_, receipt) = ReadTx(db)
        .receipt(&current, &session.actor, command)
        .map_err(|_| RefusalCode::StorageUnavailable)?
        .ok_or(RefusalCode::Unavailable)?;
    if receipt.interpretation != "applied" {
        return Err(RefusalCode::Unavailable);
    }
    readable(db, session, receipt)
}

/// What a session that cannot use every member may still know: the shared value
/// and the members it can use, with nothing to answer.
fn summary(
    db: &Connection,
    session: &Session,
    decision: &str,
    question: &str,
    value: &str,
) -> Result<Option<Value>, RefusalCode> {
    let mut stmt = db_error(db.prepare("SELECT m.work_id,w.channel_id FROM decision_memberships m JOIN work w ON w.id=m.work_id JOIN decision_shares s ON s.decision_id=m.decision_id AND s.channel_id=w.channel_id AND s.access='summary' WHERE m.decision_id=?1 AND m.end_revision IS NULL ORDER BY m.work_id"))?;
    let visible: Vec<String> = db_error(
        db_error(stmt.query_map([decision], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }))?
        .collect::<Result<Vec<_>, _>>(),
    )?
    .into_iter()
    .filter(|(_, channel)| session.grants.contains(channel))
    .map(|(work, _)| work)
    .collect();
    if visible.is_empty() {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(value).map_err(|_| RefusalCode::StorageUnavailable)?;
    let mut entry =
        json!({"decisionId":decision,"question":question,"value":value,"members":visible});
    entry["revision"] = json!(Sha256Fingerprint.fingerprint(&entry)?);
    Ok(Some(entry))
}

pub(super) fn restricted_questions(
    db: &Connection,
    session: &Session,
    state: &str,
) -> Result<Vec<Value>, RefusalCode> {
    let mut stmt = db_error(db.prepare("SELECT d.id,r.question,r.value FROM decisions d JOIN decision_revisions r ON r.decision_id=d.id AND r.revision=d.current_revision WHERE d.state=?1 AND EXISTS(SELECT 1 FROM decision_memberships m WHERE m.decision_id=d.id AND m.end_revision IS NULL) ORDER BY d.id"))?;
    let rows = db_error(
        db_error(stmt.query_map([state], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }))?
        .collect::<Result<Vec<_>, _>>(),
    )?;
    let mut questions = Vec::new();
    for (id, question, value) in rows {
        questions.extend(summary(db, session, &id, &question, &value)?);
    }
    Ok(questions)
}
