#[path = "common/launch.rs"]
mod launch;
use launch::Launch;
use sandy_core::ports::Session;
use sandy_core::protocol::{RefusalCode, Reply};
use sandy_core::work::state::WorkState;

#[test]
fn commits_the_split_once() {
    let fixture = Launch::new(true);
    let session = launch::owner();
    let overview = fixture.overview(&session);
    let scope = overview["view"]["questions"][0]["scopeRef"]
        .as_str()
        .unwrap();
    let answer = fixture.answer(&session, scope, "answer-1");
    let db = fixture.db();
    let reply = fixture
        .workspace
        .submit(&session, &serde_json::to_vec(&answer).unwrap());
    let store_revision: String = db
        .query_row("SELECT revision FROM work WHERE id='store'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_ne!(
        store_revision, "1",
        "Store must move with the answered decision"
    );
    assert_ne!(reply, Reply::refused(RefusalCode::UnsupportedOperation));
    assert_eq!(fixture.value("store"), launch::date(26));
    assert_eq!(fixture.value("app"), launch::date(26));
    assert_eq!(
        fixture.value("book"),
        serde_json::json!({"kind":"month","year":2027,"month":4})
    );
    assert_eq!(fixture.value("home"), launch::date(12));
    assert_eq!(
        fixture
            .workspace
            .submit(&session, &serde_json::to_vec(&answer).unwrap()),
        reply
    );
    let receipt = serde_json::to_value(&reply).unwrap();
    assert!(receipt["receipt"].get("message").is_none());
    assert_eq!(
        receipt["receipt"]["applied"],
        serde_json::json!(["store", "app"])
    );
    assert_eq!(receipt["receipt"]["held"], serde_json::json!(["book"]));
    assert_eq!(fixture.count("decision_answers"), 1);
    assert_eq!(fixture.count("pending_work"), 3);
}

#[test]
fn the_overview_never_shows_an_unknown_work_state() {
    let fixture = Launch::new(true);
    fixture
        .db()
        .execute("UPDATE work SET state='mystery' WHERE id='store'", [])
        .unwrap();
    let owner = fixture.overview(&launch::owner());
    let mut viewer = launch::owner();
    viewer.actor = "viewer".into();
    viewer.grants.push("summary".into());
    let summary = fixture.overview(&viewer);
    for view in [&owner, &summary] {
        let work = view["view"]["work"].as_array().unwrap();
        assert_eq!(
            work.iter().find(|item| item["workId"] == "store").unwrap()["state"],
            "needs_review"
        );
        assert!(work.iter().all(|item| {
            WorkState::parse(item["state"].as_str().unwrap())
                .is_some_and(|state| WorkState::ALL.contains(&state))
        }));
    }
}

fn question<'a>(view: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    view["view"]["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["decisionId"] == id)
        .unwrap()
}
fn decision<'a>(view: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    view["view"]["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["decisionId"] == id)
        .unwrap()
}
fn scope(view: &serde_json::Value) -> &str {
    question(view, "launch")["scopeRef"].as_str().unwrap()
}

#[test]
fn a_failure_after_one_member_changes_nothing() {
    let fixture = Launch::new(true);
    let owner = launch::owner();
    let overview = fixture.overview(&owner);
    let answer = fixture.answer(&owner, scope(&overview), "fault");
    let db = fixture.db();
    let changes = fixture.count("changes");
    db.execute_batch("CREATE TRIGGER fail_second BEFORE INSERT ON directions WHEN (SELECT count(*) FROM directions WHERE revision != '1') = 1 BEGIN SELECT RAISE(ABORT, 'injected failure'); END;").unwrap();
    assert_eq!(fixture.send(&owner, &answer)["code"], "storage_unavailable");
    for work in ["store", "app", "book", "home"] {
        assert_eq!(fixture.value(work), launch::date(12));
    }
    for table in [
        "decision_answers",
        "decision_exclusions",
        "pending_work",
        "receipts",
    ] {
        assert_eq!(fixture.count(table), 0, "{table}");
    }
    assert_eq!(fixture.count("decision_memberships"), 3);
    let active: Vec<String> = db.prepare("SELECT work_id FROM decision_memberships WHERE decision_id='launch' AND end_revision IS NULL ORDER BY work_id").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap();
    assert_eq!(active, ["app", "book", "store"]);
    assert_eq!(fixture.count("changes"), changes);
    let invalid: i64 = db
        .query_row(
            "SELECT count(*) FROM previews WHERE state='invalidated'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(invalid, 0);
    db.execute_batch("DROP TRIGGER fail_second").unwrap();
    let committed = fixture.send(&owner, &answer);
    assert_eq!(committed["status"], "ok");
    assert_eq!(fixture.send(&owner, &answer), committed);
    assert_eq!(fixture.count("decision_answers"), 1);
    assert_eq!(fixture.count("pending_work"), 3);
}

#[test]
fn applies_the_second_change_to_the_remaining_group() {
    let fixture = Launch::new(true);
    let owner = launch::owner();
    let before = fixture.overview(&owner);
    let answer = fixture.answer(&owner, scope(&before), "first");
    assert_eq!(fixture.send(&owner, &answer)["status"], "ok");
    let current = fixture.overview(&owner);
    let question = decision(&current, "launch");
    assert_eq!(question["members"], serde_json::json!(["app", "store"]));
    let revision: String = fixture
        .db()
        .query_row("SELECT revision FROM work WHERE id='store'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let change = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"second","authorityGeneration":"1","directionRef":"store","expectedRevision":revision,"scopeRef":question["scopeRef"],"change":launch::march(5)});
    assert_eq!(fixture.send(&owner, &change)["status"], "ok");
    assert_eq!(fixture.value("store"), launch::march(5));
    assert_eq!(fixture.value("app"), launch::march(5));
    assert_eq!(
        fixture.value("book"),
        serde_json::json!({"kind":"month","year":2027,"month":4})
    );
    assert_eq!(fixture.value("home"), launch::date(12));
    let cover: (String, String) = fixture
        .db()
        .query_row(
            "SELECT result_id,result_version FROM current_results WHERE work_id='book'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(cover, ("cover".into(), "1".into()));
    let mut book_owner = owner.clone();
    book_owner.grants.push("book".into());
    let read = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ReadArtifact","resultId":"cover","version":"1","offset":0,"length":100});
    assert_eq!(
        fixture.send(&book_owner, &read)["data"],
        "ZmluaXNoZWQgY292ZXI="
    );
    let db = fixture.db();
    let sends:i64=db.query_row("SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN ('permissions','outgoing_actions')",[],|r|r.get(0)).unwrap();
    assert_eq!(sends, 0);
}

#[test]
fn equal_dates_do_not_link() {
    let fixture = Launch::new(true);
    let owner = launch::owner();
    let view = fixture.overview(&owner);
    assert_eq!(
        fixture.send(&owner, &fixture.answer(&owner, scope(&view), "first"))["status"],
        "ok"
    );
    assert_eq!(fixture.value("home"), launch::date(12));
    let linked: i64 = fixture
        .db()
        .query_row(
            "SELECT count(*) FROM decision_memberships WHERE work_id='home'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(linked, 0);
}

#[test]
fn a_restricted_viewer_cannot_authorize_or_learn_the_hidden_scope() {
    let worlds = [Launch::new(true), Launch::new(false)];
    let mut restricted = launch::owner();
    restricted.actor = "viewer".into();
    restricted.grants = vec!["general".into(), "summary".into(), "store".into()];
    let views: Vec<_> = worlds.iter().map(|f| f.overview(&restricted)).collect();
    assert_eq!(
        serde_json::to_vec(&views[0]).unwrap(),
        serde_json::to_vec(&views[1]).unwrap()
    );
    let questions = views[0]["view"]["questions"].as_array().unwrap();
    assert_eq!(questions.len(), 1);
    assert_eq!(questions[0]["members"], serde_json::json!(["store"]));
    assert_eq!(questions[0]["value"], launch::date(12));
    assert!(questions[0].get("scopeRef").is_none());
    let replies: Vec<_> = worlds
        .iter()
        .map(|f| {
            let view = f.overview(&launch::owner());
            let answer = f.answer(&restricted, scope(&view), "unauthorized");
            f.send(&restricted, &answer)
        })
        .collect();
    assert_eq!(
        serde_json::to_vec(&replies[0]).unwrap(),
        serde_json::to_vec(&replies[1]).unwrap()
    );
    assert_eq!(replies[0]["code"], "unavailable");
    let stale_replies: Vec<_> = worlds
        .iter()
        .map(|f| {
            let view = f.overview(&launch::owner());
            let mut answer = f.answer(&restricted, scope(&view), "stale-restricted");
            answer["expectedRevision"] = serde_json::json!("old");
            f.send(&restricted, &answer)
        })
        .collect();
    assert_eq!(
        serde_json::to_vec(&stale_replies[0]).unwrap(),
        serde_json::to_vec(&stale_replies[1]).unwrap()
    );
    assert_eq!(stale_replies[0]["code"], "unavailable");
    worlds[0].db().execute("UPDATE decision_memberships SET end_revision='1' WHERE decision_id='launch' AND work_id='book'",[]).unwrap();
    assert_eq!(
        serde_json::to_vec(&worlds[0].overview(&restricted)).unwrap(),
        serde_json::to_vec(&views[0]).unwrap()
    );
}

#[test]
fn refuses_a_date_without_a_year_and_a_month_with_a_day() {
    let fixture = Launch::new(true);
    let owner = launch::owner();
    let view = fixture.overview(&owner);
    let mut answer = fixture.answer(&owner, scope(&view), "invalid-date");
    answer["value"].as_object_mut().unwrap().remove("year");
    assert_eq!(fixture.send(&owner, &answer)["code"], "invalid_request");
    answer["value"] = launch::date(26);
    answer["exceptions"][0]["value"]["day"] = serde_json::json!(1);
    assert_eq!(fixture.send(&owner, &answer)["code"], "invalid_request");
    assert_eq!(fixture.count("decision_answers"), 0);
}

#[test]
fn exactly_one_valid_answer_wins() {
    use std::sync::atomic::Ordering;
    let started = std::time::Instant::now();
    std::thread::scope(|threads| {
        for worker in 0..8u64 {
            threads.spawn(move || {
                let fixture=Launch::new(true);
                let desktop=launch::owner();
                let mut phone=desktop.clone(); phone.device="phone".into();
                for iteration in 0..125u64 {
                    let seed=worker*125+iteration;
                    fixture.reset_decision();
                    let old=fixture.overview(&desktop);
                    let old_scope=scope(&old).to_owned();
                    fixture.clock.0.store(361_235,Ordering::SeqCst);
                    let a=fixture.overview(&desktop); let b=fixture.overview(&phone);
                    let first=fixture.answer(&desktop,scope(&a),&format!("a-{seed}"));
                    let mut second=fixture.answer(&phone,scope(&b),&format!("b-{seed}"));
                    second["choiceId"]=serde_json::json!("same-label-other-id");
                    let mut bad_choice=first.clone(); bad_choice["commandId"]=serde_json::json!(format!("choice-{seed}")); bad_choice["choiceId"]=serde_json::json!("launch.choice");
                    let mut bad_destination=first.clone(); bad_destination["commandId"]=serde_json::json!(format!("destination-{seed}")); bad_destination["included"]=serde_json::json!(["store","home"]);
                    let mut changed_retry=first.clone(); changed_retry["included"]=serde_json::json!(["store","home"]);
                    let mut expired=first.clone(); expired["commandId"]=serde_json::json!(format!("expired-{seed}")); expired["scopeRef"]=serde_json::json!(old_scope);
                    let mut stale=first.clone(); stale["commandId"]=serde_json::json!(format!("stale-{seed}")); stale["expectedRevision"]=serde_json::json!("old");
                    let valid=seed%5!=0;
                    let mut requests=vec![(desktop.clone(),bad_choice),(desktop.clone(),bad_destination),(desktop.clone(),changed_retry),(desktop.clone(),expired),(desktop.clone(),stale)];
                    if valid { requests.extend([(desktop.clone(),first.clone()),(phone.clone(),second),(desktop.clone(),first)]); }
                    let mut state=seed.wrapping_add(1);
                    for i in (1..requests.len()).rev() { state=state.wrapping_mul(6364136223846793005).wrapping_add(1); requests.swap(i,(state as usize)%(i+1)); }
                    let mut winner=None;
                    for (session,request) in requests {
                        let reply=fixture.send(&session,&request);
                        if reply["status"]=="ok" {
                            assert!(request["included"] == serde_json::json!(["store","app"]) && (request["commandId"] == format!("a-{seed}") || request["commandId"] == format!("b-{seed}")), "seed={seed} accepted invalid request: {request} answers={} receipts={}",fixture.count("decision_answers"),fixture.count("receipts"));
                            if winner.is_none() { winner=Some((session,request,reply)); }
                        }
                    }
                    let count=fixture.count("decision_answers");
                    assert_eq!(count,i64::from(valid),"seed={seed} answers={count} pending={} receipts={}",fixture.count("pending_work"),fixture.count("receipts"));
                    if let Some((session,request,receipt))=winner {
                        let view=fixture.overview(&desktop);
                        let q=decision(&view,"launch");
                        let revision:String=fixture.db().query_row("SELECT revision FROM work WHERE id='store'",[],|r|r.get(0)).unwrap();
                        let revise=serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":format!("revise-{seed}"),"authorityGeneration":"1","directionRef":"store","expectedRevision":revision,"scopeRef":q["scopeRef"],"change":launch::march(5)});
                        assert_eq!(fixture.send(&desktop,&revise)["status"],"ok","seed={seed} answers={} pending={} receipts={}",fixture.count("decision_answers"),fixture.count("pending_work"),fixture.count("receipts"));
                        assert_eq!(fixture.send(&session,&request),receipt,"seed={seed} answers={} pending={} receipts={}",fixture.count("decision_answers"),fixture.count("pending_work"),fixture.count("receipts"));
                        let lookup=serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":request["commandId"]});
                        assert_eq!(fixture.send(&session,&lookup),receipt,"seed={seed} answers={} pending={} receipts={}",fixture.count("decision_answers"),fixture.count("pending_work"),fixture.count("receipts"));
                        assert_eq!(fixture.count("decision_answers"),1,"seed={seed} pending={} receipts={}",fixture.count("pending_work"),fixture.count("receipts"));
                    } else { assert!(!valid,"seed={seed} answers={} pending={} receipts={}",fixture.count("decision_answers"),fixture.count("pending_work"),fixture.count("receipts")); }
                }
            });
        }
    });
    assert!(
        started.elapsed().as_secs() < 60,
        "1000 schedules took {:?}",
        started.elapsed()
    );
}

#[test]
fn refuses_stale_changed_and_incomplete_scopes() {
    let fixture = Launch::new(true);
    let owner = launch::owner();
    let first = fixture.overview(&owner);
    let mut request = fixture.answer(&owner, scope(&first), "missing");
    request["included"] = serde_json::json!(["store"]);
    let reply = fixture.send(&owner, &request);
    assert_eq!(reply["code"], "conflict");
    assert_eq!(
        reply["difference"]["members"],
        serde_json::json!(["app", "book", "store"])
    );
    let mut unknown = fixture.answer(&owner, scope(&first), "unknown");
    unknown["choiceId"] = serde_json::json!("launch.choice");
    assert_eq!(fixture.send(&owner, &unknown)["code"], "invalid_request");
    fixture.db().execute("UPDATE decision_memberships SET end_revision='1' WHERE decision_id='launch' AND work_id='book'",[]).unwrap();
    let mut stale = fixture.answer(&owner, scope(&first), "changed-members");
    stale["exceptions"] = serde_json::json!([]);
    let reply = fixture.send(&owner, &stale);
    assert_eq!(reply["code"], "conflict");
    assert_eq!(
        reply["difference"]["members"],
        serde_json::json!(["app", "store"])
    );
    assert_eq!(fixture.count("decision_answers"), 0);
}

#[test]
fn revises_one_direction_without_changing_the_group() {
    let fixture = Launch::new(true);
    let owner = launch::owner();
    let view = fixture.overview(&owner);
    let work = view["view"]["work"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["workId"] == "home")
        .unwrap();
    let request = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"home-only","authorityGeneration":"1","directionRef":"home","expectedRevision":"1","scopeRef":work["scopeRef"],"change":launch::march(5)});
    assert_eq!(fixture.send(&owner, &request)["status"], "ok");
    assert_eq!(fixture.value("home"), launch::march(5));
    assert_eq!(fixture.value("store"), launch::date(12));
    let mut retry = request.clone();
    retry["commandId"] = serde_json::json!("stale-home");
    assert_eq!(fixture.send(&owner, &retry)["code"], "conflict");
}

#[test]
fn a_value_exception_stays_out_of_later_group_changes() {
    let fixture = Launch::new(true);
    let owner = launch::owner();
    let view = fixture.overview(&owner);
    let mut answer = fixture.answer(&owner, scope(&view), "value-exception");
    answer["exceptions"][0]["kind"] = serde_json::json!("value");
    assert_eq!(fixture.send(&owner, &answer)["status"], "ok");
    let view = fixture.overview(&owner);
    assert_eq!(
        decision(&view, "launch")["members"],
        serde_json::json!(["app", "store"])
    );
    let revision: String = fixture
        .db()
        .query_row("SELECT revision FROM work WHERE id='store'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let change = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"later","authorityGeneration":"1","directionRef":"store","expectedRevision":revision,"scopeRef":decision(&view,"launch")["scopeRef"],"change":launch::march(5)});
    assert_eq!(fixture.send(&owner, &change)["status"], "ok");
    assert_eq!(
        fixture.value("book"),
        serde_json::json!({"kind":"month","year":2027,"month":4})
    );
}

#[test]
fn a_scope_expires_when_a_member_direction_changes() {
    let fixture = Launch::new(true);
    let owner = launch::owner();
    let before = fixture.overview(&owner);
    let store = before["view"]["work"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["workId"] == "store")
        .unwrap();
    let single = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"single-first","authorityGeneration":"1","directionRef":"store","expectedRevision":"1","scopeRef":store["scopeRef"],"change":launch::march(5)});
    assert_eq!(fixture.send(&owner, &single)["status"], "ok");
    let revision: String = fixture
        .db()
        .query_row("SELECT revision FROM work WHERE id='store'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let group = serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":"old-scope","authorityGeneration":"1","directionRef":"store","expectedRevision":revision,"scopeRef":scope(&before),"change":launch::date(26)});
    assert_eq!(fixture.send(&owner, &group)["code"], "conflict");
    assert_eq!(fixture.value("app"), launch::date(12));
}

#[test]
fn a_summary_needs_explicit_decision_sharing() {
    let fixture = Launch::new(true);
    let mut viewer = launch::owner();
    viewer.actor = "viewer".into();
    viewer.grants = vec!["general".into(), "summary".into(), "store".into()];
    assert_eq!(
        fixture.overview(&viewer)["view"]["questions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    fixture
        .db()
        .execute(
            "DELETE FROM decision_shares WHERE decision_id='launch' AND channel_id='store'",
            [],
        )
        .unwrap();
    assert!(
        fixture.overview(&viewer)["view"]["questions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn reading_the_overview_writes_nothing() {
    let fixture = Launch::new(true);
    let owner = launch::owner();
    let db = fixture.db();
    let version = || {
        db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0))
            .unwrap()
    };
    let rows = || {
        let mut stmt = db.prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name").unwrap();
        let names = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        names
            .iter()
            .map(|name| {
                db.query_row(&format!("SELECT count(*) FROM \"{name}\""), [], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap()
            })
            .sum::<i64>()
    };
    let before_version = version();
    let before_rows = rows();
    let replies: Vec<_> = (0..20)
        .map(|_| serde_json::to_vec(&fixture.overview(&owner)).unwrap())
        .collect();
    assert_eq!(version(), before_version, "overview must not write");
    assert_eq!(rows(), before_rows, "overview must not add rows");
    assert!(
        replies.windows(2).all(|pair| pair[0] == pair[1]),
        "overview replies must be identical"
    );
}

#[test]
fn an_answered_question_leaves_the_list() {
    let f = Launch::new(true);
    let owner = launch::owner();
    let before = f.overview(&owner);
    assert_eq!(
        f.send(&owner, &f.answer(&owner, scope(&before), "answer"))["status"],
        "ok"
    );
    let view = f.overview(&owner);
    assert!(view["view"]["questions"].as_array().unwrap().is_empty());
    let decisions = view["view"]["decisions"].as_array().unwrap();
    assert_eq!(decisions.len(), 2);
    let group = decisions
        .iter()
        .find(|d| d["decisionId"] == "launch")
        .unwrap();
    assert_eq!(group["members"], serde_json::json!(["app", "store"]));
    let book = decisions
        .iter()
        .find(|d| d["members"] == serde_json::json!(["book"]))
        .unwrap();
    assert_eq!(
        book["value"],
        serde_json::json!({"kind":"month","year":2027,"month":4})
    );
}

#[test]
fn answering_a_settled_decision_is_refused() {
    let f = Launch::new(true);
    let owner = launch::owner();
    let before = f.overview(&owner);
    assert_eq!(
        f.send(&owner, &f.answer(&owner, scope(&before), "answer"))["status"],
        "ok"
    );
    let view = f.overview(&owner);
    let q = decision(&view, "launch");
    let mut answer = f.answer(&owner, q["scopeRef"].as_str().unwrap(), "again");
    answer["expectedRevision"] = q["revision"].clone();
    answer["exceptions"] = serde_json::json!([]);
    assert_eq!(f.send(&owner, &answer)["code"], "conflict");
}

#[test]
fn a_scope_from_before_any_member_change_is_refused() {
    for change in ["direction", "membership", "device", "authority"] {
        let f = Launch::new(true);
        let owner = launch::owner();
        let view = f.overview(&owner);
        let mut session = owner.clone();
        match change {
            "direction" => {
                f.db()
                    .execute("UPDATE work SET revision='changed' WHERE id='app'", [])
                    .unwrap();
            }
            "membership" => {
                f.db().execute("UPDATE decision_memberships SET end_revision='1' WHERE decision_id='launch' AND work_id='book'", []).unwrap();
            }
            "device" => session.device_generation = "2".into(),
            "authority" => session.authority_generation = "2".into(),
            _ => unreachable!(),
        }
        let reply = f.send(&session, &f.answer(&session, scope(&view), "changed"));
        assert_ne!(reply["status"], "ok", "{change}");
        assert_eq!(f.count("decision_answers"), 0, "{change}");
    }
}

#[test]
fn a_direction_without_any_decision_has_a_scope() {
    let f = Launch::new(true);
    f.db().execute_batch("DELETE FROM decision_shares; DELETE FROM decision_memberships; DELETE FROM decision_choices; DELETE FROM decision_revisions; DELETE FROM decisions;").unwrap();
    let view = f.overview(&launch::owner());
    let home = view["view"]["work"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["workId"] == "home")
        .unwrap();
    assert!(
        home["scopeRef"].is_string(),
        "a direction has its own scope even without decisions"
    );
}

#[test]
fn restricted_viewers_see_only_their_settled_decisions() {
    let f = Launch::new(true);
    let owner = launch::owner();
    let before = f.overview(&owner);
    assert_eq!(
        f.send(&owner, &f.answer(&owner, scope(&before), "settle"))["status"],
        "ok"
    );
    let mut viewer = owner;
    viewer.actor = "viewer".into();
    viewer.grants = vec!["general".into(), "summary".into(), "store".into()];
    let view = f.overview(&viewer);
    assert!(view["view"]["questions"].as_array().unwrap().is_empty());
    let decisions = view["view"]["decisions"].as_array().unwrap();
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0]["members"], serde_json::json!(["store"]));
    assert!(decisions[0].get("scopeRef").is_none());
}

#[test]
fn a_scope_that_outlives_any_read_is_refused() {
    use std::sync::atomic::Ordering;
    let fixture = Launch::new(true);
    let owner = launch::owner();
    fixture.clock.0.store(3_600_000, Ordering::SeqCst);
    let read = fixture.overview(&owner);
    let request = fixture.answer(&owner, scope(&read), "too-long");
    // Seen from an hour earlier, the reference claims more time than a read gives.
    fixture.clock.0.store(1_000, Ordering::SeqCst);
    assert_eq!(fixture.send(&owner, &request)["code"], "conflict");
    assert_eq!(fixture.count("decision_answers"), 0);
    fixture.clock.0.store(3_600_000, Ordering::SeqCst);
    assert!(fixture.send(&owner, &request)["receipt"].is_object());
}

fn receipt_of(fixture: &Launch, session: &Session, command: &str) -> serde_json::Value {
    fixture.send(session, &serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"GetReceipt","commandId":command}))
}

#[test]
fn a_device_sees_only_the_channels_it_was_given() {
    let fixture = Launch::new(true);
    let narrow = launch::granted(&["general", "store"]);
    let view = fixture.overview(&narrow);
    let text = view.to_string();
    for hidden in ["\"app\"", "\"book\"", "\"home\""] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    let work: Vec<_> = view["view"]["work"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["workId"].as_str().unwrap())
        .collect();
    assert!(work.contains(&"store") && work.contains(&"ready1"));
    // The shared date stays useful, but this device cannot answer for the rest.
    let shared = question(&view, "launch");
    assert_eq!(shared["members"], serde_json::json!(["store"]));
    assert!(shared.get("scopeRef").is_none() && shared.get("choices").is_none());
}

#[test]
fn a_channel_removed_after_reading_refuses_the_change() {
    let fixture = Launch::new(true);
    let before = fixture.overview(&launch::owner());
    let answer = fixture.answer(&launch::owner(), scope(&before), "late-answer");
    let direction = |command: &str, work: &str, scope: &serde_json::Value| serde_json::json!({"protocol":{"major":1,"minor":0},"operation":"ReviseDirection","commandId":command,"authorityGeneration":"1","directionRef":work,"expectedRevision":"1","scopeRef":scope,"change":launch::march(5)});
    let group = direction(
        "late-group",
        "store",
        &question(&before, "launch")["scopeRef"],
    );
    let home = before["view"]["work"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["workId"] == "home")
        .unwrap();
    let single = direction("late-home", "home", &home["scopeRef"]);
    let narrow = launch::granted(&["general", "store", "app"]);
    for request in [&answer, &group, &single] {
        let reply = fixture.send(&narrow, request);
        assert_eq!(reply["code"], "unavailable", "{reply}");
        assert!(reply.get("difference").is_none(), "{reply}");
    }
    // An unknown reference looks the same as a hidden one.
    let mut unknown = answer.clone();
    unknown["decisionId"] = serde_json::json!("nothing");
    assert_eq!(
        fixture.send(&narrow, &unknown),
        fixture.send(&narrow, &answer)
    );
    assert_eq!(fixture.count("decision_answers"), 0);
    assert_eq!(fixture.count("pending_work"), 0);
    assert_eq!(fixture.count("receipts"), 0);
    assert!(fixture.send(&launch::owner(), &answer)["receipt"].is_object());
}

#[test]
fn a_receipt_names_nothing_the_device_may_not_use() {
    let fixture = Launch::new(true);
    let owner = launch::owner();
    let view = fixture.overview(&owner);
    let answer = fixture.answer(&owner, scope(&view), "split");
    let accepted = fixture.send(&owner, &answer);
    assert!(accepted["receipt"].is_object());
    let narrow = launch::granted(&["general", "store", "app"]);
    assert_eq!(fixture.send(&narrow, &answer)["code"], "unavailable");
    assert_eq!(
        receipt_of(&fixture, &narrow, "split")["code"],
        "unavailable"
    );
    assert_eq!(fixture.send(&owner, &answer), accepted);
    assert_eq!(
        receipt_of(&fixture, &owner, "split")["receipt"],
        accepted["receipt"]
    );
}
