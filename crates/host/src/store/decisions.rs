use super::*;
use sandy_core::policy::scope::{ScopeSnapshot, covers_exactly};
use sandy_core::ports::IdSource;
use sandy_core::protocol_decisions::{AnswerDecision, DecisionException, ReviseDirection};
use sandy_core::work::decisions::DecisionValue;
use serde_json::{Value, json};

fn db_error<T>(r: rusqlite::Result<T>) -> Result<T, RefusalCode> {
    r.map_err(|_| RefusalCode::StorageUnavailable)
}
fn members(db: &Connection, decision: &str) -> Result<Vec<String>, RefusalCode> {
    let mut stmt = db_error(db.prepare("SELECT work_id FROM decision_memberships WHERE decision_id=?1 AND end_revision IS NULL ORDER BY work_id"))?;
    db_error(db_error(stmt.query_map([decision], |r| r.get(0)))?.collect())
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
    ids: &dyn IdSource,
    now: UnixMillis,
) -> Result<Vec<Value>, RefusalCode> {
    if session.actor != "owner" {
        return Ok(vec![]);
    }
    let mut stmt = db_error(db.prepare("SELECT d.id,d.current_revision,r.question,r.value FROM decisions d JOIN decision_revisions r ON r.decision_id=d.id AND r.revision=d.current_revision WHERE NOT EXISTS(SELECT 1 FROM decision_answers a WHERE a.decision_id=d.id AND a.revision=d.current_revision) ORDER BY d.id"))?;
    let rows = db_error(
        db_error(stmt.query_map([], |r| {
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
        let mut choices = db_error(db.prepare("SELECT id,label,value FROM decision_choices WHERE decision_id=?1 AND revision=?2 ORDER BY id"))?;
        let choices = db_error(db_error(choices.query_map(params![decision,revision], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))))?.collect::<Result<Vec<_>,_>>())?.into_iter().map(|(id,label,value)| Ok(json!({"choiceId":id,"labelKey":label,"value":serde_json::from_str::<Value>(&value).map_err(|_|RefusalCode::StorageUnavailable)?}))).collect::<Result<Vec<_>,RefusalCode>>()?;
        let scope = ids
            .id("scope_")
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        db_error(db.execute(
            "INSERT INTO decision_scopes(id,actor,device,device_generation,authority_generation,decision_id,revision,members,expires) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                scope,
                session.actor,
                session.device,
                session.device_generation,
                session.authority_generation,
                decision,
                revision,
                serde_json::to_string(&membership).map_err(|_| RefusalCode::StorageUnavailable)?,
                now.0.saturating_add(300_000) as i64
            ],
        ))?;
        result.push(json!({"decisionId":decision,"revision":revision,"question":question,"value":serde_json::from_str::<Value>(&value).map_err(|_|RefusalCode::StorageUnavailable)?,"members":membership,"choices":choices,"scopeRef":scope}));
    }
    Ok(result)
}

fn checked_scope(
    tx: &Connection,
    session: &Session,
    scope: &str,
    decision: &str,
    expected: &str,
    now: UnixMillis,
) -> Result<Vec<String>, RefusalCode> {
    let row: Option<(String,String,String,i64,bool)> = db_error(tx.query_row("SELECT decision_id,revision,members,expires,invalidated FROM decision_scopes WHERE id=?1 AND actor=?2 AND device=?3 AND device_generation=?4 AND authority_generation=?5",params![scope,session.actor,session.device,session.device_generation,session.authority_generation], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional())?;
    let (scope_decision, revision, encoded, expires, invalidated) =
        row.ok_or(RefusalCode::Conflict)?;
    let current: Option<String> = db_error(
        tx.query_row(
            "SELECT current_revision FROM decisions WHERE id=?1",
            [decision],
            |r| r.get(0),
        )
        .optional(),
    )?;
    let visible: Vec<String> =
        serde_json::from_str(&encoded).map_err(|_| RefusalCode::StorageUnavailable)?;
    let snapshot = ScopeSnapshot {
        decision: scope_decision,
        revision,
        members: visible,
        expires: u64::try_from(expires).map_err(|_| RefusalCode::StorageUnavailable)?,
        invalidated,
    };
    if !snapshot.is_current(
        decision,
        expected,
        current.as_deref(),
        &members(tx, decision)?,
        now.0,
    ) {
        return Err(RefusalCode::Conflict);
    }
    Ok(snapshot.members)
}

fn replay(
    tx: &Connection,
    session: &Session,
    command: &str,
    fingerprint: &str,
) -> Result<Option<Receipt>, RefusalCode> {
    let receipt = ReadTx(tx)
        .receipt(&session.authority_generation, &session.actor, command)
        .map_err(|_| RefusalCode::StorageUnavailable)?;
    match receipt {
        Some((previous, receipt)) if previous == fingerprint => Ok(Some(receipt)),
        Some(_) => Err(RefusalCode::Conflict),
        None => Ok(None),
    }
}
fn advance_work(
    tx: &Transaction<'_>,
    work: &str,
    revision: &str,
    value: &DecisionValue,
) -> Result<String, RefusalCode> {
    let channel: Option<String> = db_error(
        tx.query_row("SELECT channel_id FROM work WHERE id=?1", [work], |r| {
            r.get(0)
        })
        .optional(),
    )?;
    let channel = channel.ok_or(RefusalCode::Unavailable)?;
    db_error(tx.execute("UPDATE decision_scopes SET invalidated=1 WHERE invalidated=0 AND EXISTS(SELECT 1 FROM json_each(decision_scopes.members) WHERE value=?1)",[work]))?;
    write(
        tx,
        "INSERT INTO directions(work_id,revision,body) VALUES(?1,?2,?3)",
        params![work, revision, value_json(value)?],
    )?;
    write(
        tx,
        "UPDATE work SET revision=?2,state='changed' WHERE id=?1",
        params![work, revision],
    )?;
    db_error(tx.execute(
        "UPDATE previews SET state='invalidated' WHERE work_id=?1 AND state='active'",
        [work],
    ))?;
    write(
        tx,
        "INSERT INTO pending_work(work_id,revision,state) VALUES(?1,?2,'queued')",
        params![work, revision],
    )?;
    Ok(channel)
}
fn finish(
    tx: &Transaction<'_>,
    session: &Session,
    command: &str,
    fingerprint: &str,
    change: &str,
    references: (Vec<String>, Vec<String>),
    now: UnixMillis,
) -> Result<Receipt, RefusalCode> {
    let receipt = Receipt {
        command_id: command.into(),
        change: change.into(),
        message: None,
        work: vec![],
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
fn authorize_tx(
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
        migrate::ensure_decisions(&mut db, now.0).map_err(|_| RefusalCode::StorageUnavailable)?;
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
                        "INSERT INTO decisions VALUES(?1,?2)",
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
            )?);
            if index == 0
                && std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    (self.hook)("decision_after_one_member")
                }))
                .is_err()
            {
                return Err(RefusalCode::StorageUnavailable);
            }
        }
        write(
            &tx,
            "UPDATE decisions SET current_revision=?2 WHERE id=?1 AND current_revision=?3",
            params![request.decision_id, change, request.expected_revision],
        )?;
        channels.insert("general".into());
        for (i, channel) in channels.iter().enumerate() {
            write(
                &tx,
                "INSERT INTO changes(change_id,channel_id) VALUES(?1,?2)",
                params![format!("{change}_c{i}"), channel],
            )?;
        }
        let receipt = finish(
            &tx,
            session,
            &request.command_id,
            &fingerprint,
            &change,
            (request.included.clone(), exceptions),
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
        migrate::ensure_decisions(&mut db, now.0).map_err(|_| RefusalCode::StorageUnavailable)?;
        let tx = db_error(db.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize_tx(&tx, session, &request.authority_generation, self)?;
        if let Some(receipt) = replay(&tx, session, &request.command_id, &fingerprint)? {
            return Ok(receipt);
        }
        let change = change.map_err(|_| RefusalCode::StorageUnavailable)?;
        let current: Option<String> = db_error(
            tx.query_row(
                "SELECT revision FROM work WHERE id=?1",
                [&request.direction_ref],
                |r| r.get(0),
            )
            .optional(),
        )?;
        if current.as_deref() != Some(&request.expected_revision) {
            return Err(RefusalCode::Conflict);
        }
        let scope: Option<(String, String)> = db_error(
            tx.query_row(
                "SELECT decision_id,revision FROM decision_scopes WHERE id=?1",
                [&request.scope_ref],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional(),
        )?;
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
            let valid: bool = db_error(tx.query_row("SELECT EXISTS(SELECT 1 FROM direction_scopes WHERE id=?1 AND actor=?2 AND device=?3 AND device_generation=?4 AND authority_generation=?5 AND work_id=?6 AND revision=?7 AND expires>?8)",params![request.scope_ref,session.actor,session.device,session.device_generation,session.authority_generation,request.direction_ref,request.expected_revision,now.0 as i64],|r|r.get(0)))?;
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
            )?);
        }
        channels.insert("general".into());
        for (i, channel) in channels.iter().enumerate() {
            write(
                &tx,
                "INSERT INTO changes(change_id,channel_id) VALUES(?1,?2)",
                params![format!("{change}_c{i}"), channel],
            )?;
        }
        let receipt = finish(
            &tx,
            session,
            &request.command_id,
            &fingerprint,
            &change,
            (affected, vec![]),
            now,
        )?;
        db_error(tx.commit())?;
        Ok(receipt)
    }
}

pub(super) fn direction_scopes(
    db: &Connection,
    session: &Session,
    ids: &dyn IdSource,
    now: UnixMillis,
    work: &mut [Value],
) -> Result<(), RefusalCode> {
    for item in work {
        let work_id = item["workId"]
            .as_str()
            .ok_or(RefusalCode::StorageUnavailable)?;
        let revision = item["revision"]
            .as_str()
            .ok_or(RefusalCode::StorageUnavailable)?;
        let id = ids
            .id("scope_")
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        db_error(db.execute(
            "INSERT INTO direction_scopes VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                id,
                session.actor,
                session.device,
                session.device_generation,
                session.authority_generation,
                work_id,
                revision,
                now.0.saturating_add(300_000) as i64
            ],
        ))?;
        item["scopeRef"] = json!(id);
    }
    Ok(())
}

impl Store {
    pub(crate) fn decision_difference(&self, session: &Session, scope: &str) -> Option<Value> {
        let db = self.db.lock().ok()?;
        let authority = ReadTx(&db).authority().ok()?;
        permitted(session, &authority).ok()?;
        let decision: Option<String> = db.query_row("SELECT decision_id FROM decision_scopes WHERE id=?1 AND actor=?2 AND device=?3 AND device_generation=?4 AND authority_generation=?5",params![scope,session.actor,session.device,session.device_generation,session.authority_generation],|r|r.get(0)).optional().ok()?;
        if let Some(decision) = decision {
            let revision: String = db
                .query_row(
                    "SELECT current_revision FROM decisions WHERE id=?1",
                    [&decision],
                    |r| r.get(0),
                )
                .ok()?;
            let members = members(&db, &decision).ok()?;
            return Some(json!({"revision":revision,"members":members}));
        }
        let work: Option<String> = db.query_row("SELECT work_id FROM direction_scopes WHERE id=?1 AND actor=?2 AND device=?3 AND device_generation=?4 AND authority_generation=?5",params![scope,session.actor,session.device,session.device_generation,session.authority_generation],|r|r.get(0)).optional().ok()?;
        let work = work?;
        let revision: String = db
            .query_row("SELECT revision FROM work WHERE id=?1", [&work], |r| {
                r.get(0)
            })
            .ok()?;
        Some(json!({"revision":revision,"members":[work]}))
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
    Ok(receipt)
}

pub(super) fn restricted_questions(
    db: &Connection,
    session: &Session,
) -> Result<Vec<Value>, RefusalCode> {
    let mut stmt = db_error(db.prepare("SELECT d.id,r.question,r.value FROM decisions d JOIN decision_revisions r ON r.decision_id=d.id AND r.revision=d.current_revision WHERE NOT EXISTS(SELECT 1 FROM decision_answers a WHERE a.decision_id=d.id AND a.revision=d.current_revision) ORDER BY d.id"))?;
    let rows = db_error(
        db_error(stmt.query_map([], |r| {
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
        let mut members_stmt = db_error(db.prepare("SELECT m.work_id,w.channel_id FROM decision_memberships m JOIN work w ON w.id=m.work_id JOIN decision_shares s ON s.decision_id=m.decision_id AND s.channel_id=w.channel_id AND s.access='summary' WHERE m.decision_id=?1 AND m.end_revision IS NULL ORDER BY m.work_id"))?;
        let visible: Vec<String> = db_error(
            db_error(members_stmt.query_map([&id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }))?
            .collect::<Result<Vec<_>, _>>(),
        )?
        .into_iter()
        .filter(|(_, channel)| session.grants.contains(channel))
        .map(|(work, _)| work)
        .collect();
        if visible.is_empty() {
            continue;
        }
        let value: Value =
            serde_json::from_str(&value).map_err(|_| RefusalCode::StorageUnavailable)?;
        let projection =
            json!({"decisionId":id,"question":question,"value":value,"members":visible});
        let revision = Sha256Fingerprint.fingerprint(&projection)?;
        let mut projection = projection;
        projection["revision"] = json!(revision);
        questions.push(projection);
    }
    Ok(questions)
}
