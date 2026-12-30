//! What went to the internet, what the person was asked first, and what they
//! said.
use super::journal::{Job, SENT};
use super::*;
use crate::agent::USE_SERVICE;
use crate::tools::search::READERS;
use sandy_core::agent::Web;
use sandy_core::policy::address::Address;
use sandy_core::policy::internet::{Answer, Asked, Known, Question, SearchState, Why};
use sandy_core::protocol_chat::{QuestionView, Searched, Source, WebView};
use sandy_core::protocol_control::{AnswerQuestion, ControlSearch, ReviseSend};
use serde::Serialize;

/// Both replies name exactly the question shown. Only Answer can grant access.
#[derive(Serialize, Clone, Copy)]
#[serde(untagged)]
pub(crate) enum Response<'a> {
    Answer(&'a AnswerQuestion),
    Revise(&'a ReviseSend),
}

/// The most sources of an answer, unless it opened or names more.
const MOST_SOURCES: usize = 8;

fn stored<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, RefusalCode> {
    serde_json::from_str(text).map_err(|_| RefusalCode::StorageUnavailable)
}
fn json(value: &impl serde::Serialize) -> Result<String, RefusalCode> {
    serde_json::to_string(value).map_err(|_| RefusalCode::StorageUnavailable)
}
fn answer(said: &str) -> Answer {
    // Everything that is not a yes is a no.
    match said {
        "yes" => Answer::Yes,
        _ => Answer::No,
    }
}
fn word(answer: Answer) -> &'static str {
    match answer {
        Answer::Yes => "yes",
        Answer::No => "no",
    }
}

/// How many files a read asked for. A brain may send the list as text.
pub(super) const ASKED_FOR: &str = "COALESCE(json_array_length(CASE WHEN json_valid(arguments->>'$.paths') THEN arguments->>'$.paths' ELSE json_array(arguments->>'$.paths') END),1)";

pub(super) fn search_state(db: &Connection) -> Result<SearchState, RefusalCode> {
    let row: Option<(bool, String)> = err(db
        .query_row(
            "SELECT allowed,readers FROM lasting WHERE what='search'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional())?;
    Ok(match row {
        Some((false, _)) => SearchState::Off,
        // A yes holds for the companies it was said of.
        Some((true, readers)) if stored::<Vec<String>>(&readers)? == READERS => SearchState::On,
        _ => SearchState::Ask,
    })
}

/// What the calls of a job sent, in order, with those of steps thrown away.
pub(super) fn sent(db: &Connection, work: &str) -> Result<Vec<Web>, RefusalCode> {
    let mut statement = err(db.prepare("SELECT web,step AS at,ordinal FROM calls WHERE work_id=?1 AND web IS NOT NULL AND ended IS NOT NULL UNION ALL SELECT say,seq,0 FROM steps WHERE work_id=?1 AND speaker='sandy' AND keep=?2 ORDER BY at,ordinal"))?;
    let rows: Vec<String> = err(err(statement.query_map([work, SENT], |r| r.get(0)))?.collect())?;
    let mut sent = Vec::new();
    for web in rows {
        let web: Web = stored(&web)?;
        match web.question {
            Some(_) => sent.extend(web.more),
            None => sent.push(web),
        }
    }
    Ok(sent)
}

impl Store {
    /// What steps that were thrown away began at the services of the person.
    pub(crate) fn did_before(&self, work: &str) -> Result<Vec<String>, RefusalCode> {
        let db = self.db()?;
        let mut statement = err(db.prepare("SELECT say->>'$.did'||' at '||(say->>'$.service') FROM steps WHERE work_id=?1 AND speaker='sandy' AND keep=?2 AND say->>'$.did' IS NOT NULL ORDER BY seq"))?;
        err(err(statement.query_map([work, SENT], |r| r.get(0)))?.collect())
    }
}

/// Notes what was sent before the steps that sent it are thrown away.
pub(super) fn keep_sent(db: &Connection, work: &str) -> rusqlite::Result<()> {
    // One that was cut off may have been sent as well.
    db.execute(
        "INSERT INTO steps(work_id,seq,speaker,say,keep,created) SELECT ?1,(SELECT MAX(seq) FROM steps WHERE work_id=?1)+ROW_NUMBER() OVER (ORDER BY step,ordinal),'sandy',web,?2,begun FROM calls WHERE work_id=?1 AND web IS NOT NULL",
        [work, SENT],
    )?;
    Ok(())
}

/// The parts of what read_file gave, each with the path of its file. A file can
/// hold lines that look like the head of another part, so they are cut by the
/// lengths that the first line names. None where those do not fit.
fn parts(text: &str) -> Option<Vec<(&str, &str)>> {
    // "Files: a.txt (12 characters), b.txt (9 characters)."
    let (first, mut rest) = text.split_once('\n')?;
    let named = first.strip_prefix("Files")?.strip_suffix(" characters).")?;
    let mut parts = Vec::new();
    for named in named.split(" characters)") {
        let (path, length) = named.get(2..)?.rsplit_once(" (")?;
        let end = rest.char_indices().nth(length.parse().ok()?);
        let (part, after) = rest.split_at(end.map_or(rest.len(), |(at, _)| at));
        part.strip_prefix("== ")?.strip_prefix(path)?;
        parts.push((path, part));
        rest = after;
    }
    Some(parts)
}

/// What a read brought, by the file of the person it came from. Drafts and pages
/// that were saved are none. `named` is how many files the call named.
fn by_file(files: &[String], named: usize, text: &str) -> Vec<(String, String)> {
    if let ([file], 1) = (files, named) {
        return vec![(file.clone(), text.into())];
    }
    let Some(parts) = parts(text) else {
        // Which of them it is from is not certain. That it is from one of the
        // person's is certain only when the call named no other file.
        let own = files.len() == named;
        return Vec::from_iter(own.then(|| (String::new(), text.into())));
    };
    parts
        .into_iter()
        .filter_map(|(path, part)| {
            let path = path.strip_prefix("./").unwrap_or(path);
            let own = path.starts_with("attached/") || path.starts_with("results/");
            let name = path.rsplit('/').next().filter(|_| own)?;
            Some((name.into(), part.into()))
        })
        .collect()
}

/// What waits for an answer in a job, in the order it was asked.
pub(super) fn open_questions(
    db: &Connection,
    work: &str,
) -> Result<Vec<QuestionView>, RefusalCode> {
    let mut statement = err(db.prepare(
        "SELECT id,shown FROM (
            SELECT id,shown,ordinal FROM questions WHERE work_id=?1 AND answer IS NULL
            UNION ALL SELECT id,shown,ordinal FROM simulated_sends WHERE work_id=?1 AND status='waiting'
            UNION ALL SELECT id,shown,ordinal FROM tool_setups WHERE work_id=?1 AND status='waiting'
         ) ORDER BY ordinal",
    ))?;
    let rows: Vec<(String, String)> =
        err(err(statement.query_map([work], |r| Ok((r.get(0)?, r.get(1)?))))?.collect())?;
    rows.into_iter()
        .map(|(question_id, shown)| {
            Ok(QuestionView {
                question_id,
                question: stored(&shown)?,
            })
        })
        .collect()
}

pub(super) fn add<T: PartialEq>(to: &mut Vec<T>, one: T) {
    if !to.contains(&one) {
        to.push(one);
    }
}

/// The pages that something sent brought.
pub(super) fn sources(web: &Web) -> impl Iterator<Item = Source> + '_ {
    web.pages.iter().map(|page| {
        let host = || Some(Address::parse(&page.address).ok()?.host().to_string());
        // Whose page it was in the end.
        let site = web.hosts.last().cloned().or_else(host);
        Source {
            address: page.address.clone(),
            site: site.unwrap_or_default(),
            title: page.title.clone(),
            opened: web.words.is_none(),
        }
    })
}

/// What the person is told of the internet under an answer: what was `sent` for
/// it, and the sources of `earlier` requests that it names. None when nothing went
/// out, nothing was asked and it names none.
pub(super) fn web_view(
    db: &Connection,
    work: &str,
    sent: &[Web],
    earlier: &[Source],
    text: &str,
) -> Result<Option<WebView>, RefusalCode> {
    let mut view = WebView {
        searches: Vec::new(),
        sources: Vec::new(),
        declined: Vec::new(),
        search_declined: false,
        declined_words: Vec::new(),
        unread: Vec::new(),
        passed: Vec::new(),
        services: Vec::new(),
    };
    let of = |page: &str| Address::parse(page).ok();
    let add_source = |sources: &mut Vec<Source>, source: Source| {
        let same = |other: &Source| match (of(&other.address), of(&source.address)) {
            (Some(one), Some(other)) => one.same(&other),
            _ => other.address == source.address,
        };
        if !sources.iter().any(same) {
            sources.push(source);
        }
    };
    for web in sent {
        if let Some(service) = &web.service {
            add(&mut view.services, service.clone());
        } else if let Some(words) = &web.words {
            match view.searches.iter_mut().find(|done| done.words == *words) {
                Some(done) => {
                    web.asked
                        .iter()
                        .for_each(|name| add(&mut done.with, name.clone()));
                    done.failed &= web.failed;
                }
                None => view.searches.push(Searched {
                    words: words.clone(),
                    with: web.asked.clone(),
                    failed: web.failed,
                }),
            }
        } else if web.pages.is_empty() {
            web.hosts
                .last()
                .into_iter()
                .for_each(|site| add(&mut view.unread, site.clone()));
        } else {
            sources(web).for_each(|source| add_source(&mut view.sources, source));
        }
    }
    // Then what the answer names, however much it is. Each address is read once: the
    // answer can be long, and the pages many.
    let read = |source: Source| Some((of(&source.address)?, source));
    let searches = sent.iter().filter(|web| web.words.is_some());
    let found: Vec<_> = searches.flat_map(sources).filter_map(read).collect();
    let earlier: Vec<_> = earlier.iter().cloned().filter_map(read).collect();
    let named = Address::named_in(text);
    let mut listed: Vec<Address> = view.sources.iter().filter_map(|s| of(&s.address)).collect();
    // A page that was opened can have led to another site.
    let ends: Vec<_> = view.sources.iter().filter_map(|s| of(&s.site)).collect();
    let mut list = |listed: &mut Vec<Address>, (page, source): &(Address, Source)| {
        if !listed.iter().any(|other| other.same(page)) {
            listed.push(page.clone());
            view.sources.push(source.clone());
        }
    };
    for one in found.iter().chain(&earlier) {
        if named.iter().any(|name| name.same(&one.0)) {
            list(&mut listed, one);
        }
    }
    let settled: Vec<_> = ends.into_iter().chain(listed.iter().cloned()).collect();
    // Of a site that is named without a page nobody knows which one was meant. So
    // one is listed, its own before one of a part of it, and more while there is room.
    let mut more = Vec::new();
    for name in &named {
        if settled.iter().any(|page| name.is_site_of(page)) {
            continue;
        }
        let there = |one: &&(Address, Source)| name.is_site_of(&one.0);
        let of_a_part = |one: &&(Address, Source)| !one.0.same_site(name);
        let mut pages: Vec<_> = found.iter().filter(there).collect();
        pages.sort_by_key(of_a_part);
        let before = || earlier.iter().rev().filter(there).min_by_key(of_a_part);
        if let Some(one) = pages.first().copied().or_else(before) {
            list(&mut listed, one);
        }
        more.extend(pages.into_iter().skip(1));
    }
    for one in more {
        if listed.len() < MOST_SOURCES {
            list(&mut listed, one);
        }
    }
    let sources = &view.sources;
    let read = |site: &String| {
        let mut opened = sources.iter().filter(|source| source.opened);
        opened.any(|source| source.site == *site)
    };
    // One that answered another time was read after all.
    view.unread.retain(|site| !read(site));
    for site in sent.iter().flat_map(|web| &web.hosts) {
        if !read(site) && !view.unread.contains(site) {
            add(&mut view.passed, site.clone());
        }
    }
    let mut statement = err(
        db.prepare("SELECT shown FROM questions WHERE work_id=?1 AND answer='no' ORDER BY ordinal")
    )?;
    let declined: Vec<String> = err(err(statement.query_map([work], |r| r.get(0)))?.collect())?;
    for shown in &declined {
        match stored(shown)? {
            Question::Search {
                why: Why::Private,
                words,
                ..
            } => add(&mut view.declined_words, words),
            Question::Search { .. } => view.search_declined = true,
            Question::Address { site, .. } => add(&mut view.declined, site),
            // The card of the change says so, and the answer does.
            Question::Connect { .. } | Question::Change { .. } => {}
        }
    }
    let told = !sent.is_empty() || !declined.is_empty() || !view.sources.is_empty();
    Ok(told.then_some(view))
}

/// Gives one answer to every open question about searching that it is an answer
/// to: a yes only for the companies it was said of.
fn settle(tx: &Transaction<'_>, answer: Answer, now: UnixMillis) -> Result<(), RefusalCode> {
    // After a no nothing is searched for, so nothing about it is left to ask.
    err(tx.execute(
        "UPDATE questions SET answer=?1,answered=?2 WHERE answer IS NULL AND kind='search' AND (?1='no' OR (json_extract(shown,'$.why')='first' AND json_extract(shown,'$.readers')=json(?3)))",
        params![word(answer), now.0 as i64, json(&READERS)?],
    ))?;
    Ok(())
}

/// What the person said of searching for good.
fn keep_lasting(tx: &Transaction<'_>, allowed: bool, now: UnixMillis) -> Result<(), RefusalCode> {
    write(
        tx,
        "INSERT INTO lasting(what,allowed,readers,at) VALUES('search',?1,?2,?3) ON CONFLICT(what) DO UPDATE SET allowed=excluded.allowed,readers=excluded.readers,at=excluded.at",
        params![allowed, json(&READERS)?, now.0 as i64],
    )
}

/// Lets every job go on that has no open question left.
pub(super) fn go_on(tx: &Transaction<'_>) -> Result<(), RefusalCode> {
    err(tx.execute(
        "UPDATE work SET state='pending' WHERE state='needs_permission'
         AND NOT EXISTS(SELECT 1 FROM questions WHERE work_id=work.id AND answer IS NULL)
         AND NOT EXISTS(SELECT 1 FROM simulated_sends WHERE work_id=work.id AND status='waiting')
         AND NOT EXISTS(SELECT 1 FROM tool_setups WHERE work_id=work.id AND status='waiting')",
        [],
    ))?;
    Ok(())
}

impl Store {
    pub(crate) fn search(&self) -> Result<SearchState, RefusalCode> {
        search_state(&*self.db()?)
    }

    /// What a decision about a call of this job rests on.
    pub(crate) fn known(&self, job: &Job) -> Result<Known, RefusalCode> {
        let db = self.db()?;
        let mut known = Known {
            search: search_state(&db)?,
            readers: READERS.map(String::from).into(),
            // One that Sandy handed over, or, below, one that the person sent. Which
            // tool read it does not count: a program can read the whole folder.
            // A newer answer can still quote the file of a request that was deleted.
            files: err(db.query_row(
                "SELECT EXISTS(SELECT 1 FROM files WHERE channel_id=?1) OR EXISTS(SELECT 1 FROM forgotten) OR EXISTS(SELECT 1 FROM calls c JOIN work w ON w.id=c.work_id JOIN messages m ON m.id=w.message_id WHERE m.channel_id=?1 AND c.tool=?2 AND c.begun IS NOT NULL)",
                // What stands at a service of the person is as private as a file.
                [&*job.channel, USE_SERVICE],
                |r| r.get(0),
            ))?,
            // Without the steps that were thrown away: what those found is gone.
            used: err(db.query_row(
                "SELECT COALESCE(SUM(MAX(1,COALESCE(json_array_length(web,'$.more'),0))),0) FROM calls WHERE work_id=?1 AND web IS NOT NULL AND ended IS NOT NULL AND json_extract(web,'$.service') IS NULL",
                [&job.id],
                |r| r.get::<_, i64>(0),
            ))? as usize,
            research: job.research,
            ..Known::default()
        };
        let mut statement =
            err(db.prepare("SELECT parts,seq>(SELECT restored FROM workspace) AND clock IS NULL AND NOT EXISTS(SELECT 1 FROM guest_sends g JOIN work w ON w.id=g.work_id WHERE w.message_id=messages.id) FROM messages WHERE channel_id=?1 ORDER BY seq"))?;
        let messages: Vec<(String, bool)> = err(err(
            statement.query_map(params![job.channel], |r| Ok((r.get(0)?, r.get(1)?)))
        )?
        .collect())?;
        for (parts, typed_here) in &messages {
            for part in stored::<Vec<MessagePart>>(parts)? {
                match part {
                    MessagePart::Text { text, .. } if *typed_here => known.typed.push(text),
                    MessagePart::Text { .. } => {}
                    MessagePart::Attachment { .. } => known.files = true,
                    MessagePart::Reference { .. } => {}
                }
            }
        }
        // Not of a comparison, which also shows what stands only in the draft.
        let mut statement = err(db.prepare(&format!("SELECT c.files,{ASKED_FOR},c.outcome FROM calls c JOIN work w ON w.id=c.work_id JOIN messages m ON m.id=w.message_id WHERE m.channel_id=?1 AND m.seq>(SELECT restored FROM workspace) AND c.tool='read_file' AND c.refused=0 AND c.files<>'[]' ORDER BY m.seq,c.step,c.ordinal")))?;
        let reads: Vec<(String, i64, String)> = err(err(
            statement.query_map([&job.channel], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        )?
        .collect())?;
        for (files, named, text) in &reads {
            let files = stored::<Vec<String>>(files)?;
            known.read.extend(by_file(&files, *named as usize, text));
        }
        let mut statement = err(db.prepare("SELECT w.id FROM work w JOIN messages m ON m.id=w.message_id WHERE m.channel_id=?1 AND m.seq>(SELECT restored FROM workspace) ORDER BY m.seq"))?;
        let jobs: Vec<String> =
            err(err(statement.query_map([&job.channel], |r| r.get(0)))?.collect())?;
        for work in &jobs {
            let searches = sent(&db, work)?
                .into_iter()
                .filter(|web| web.words.is_some() && web.by.is_none());
            let found = searches.flat_map(|web| web.pages);
            known
                .found
                .extend(found.filter_map(|page| Address::parse(&page.address).ok()));
        }
        let mut statement = err(db.prepare("SELECT q.shown,q.answer,q.work_id=?2 FROM questions q JOIN work w ON w.id=q.work_id JOIN messages m ON m.id=w.message_id WHERE m.channel_id=?1 ORDER BY m.seq,q.ordinal"))?;
        type Row = (String, Option<String>, bool);
        let asked: Vec<Row> = err(err(statement.query_map([&job.channel, &job.id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        }))?
        .collect())?;
        for (shown, said, now) in asked {
            known.asked.push(Asked {
                question: stored(&shown)?,
                answer: said.as_deref().map(answer),
                now,
            });
        }
        Ok(known)
    }

    /// Puts these questions to the person. The job waits from the same write on.
    pub(crate) fn ask(
        &self,
        job: &Job,
        questions: &[(String, Question)],
        now: UnixMillis,
    ) -> Result<Option<()>, RefusalCode> {
        let asked = self.change(job, |tx| {
            for (id, question) in questions {
                let (kind, exact) = question.exact();
                // The same thing is asked twice in a job only when the first
                // answer was about other companies.
                write(
                    tx,
                    "INSERT INTO questions(id,work_id,ordinal,kind,exact,shown,asked) SELECT ?1,?2,COALESCE(MAX(ordinal),0)+1,?3,?4,?5,?6 FROM questions WHERE work_id=?2 ON CONFLICT(work_id,kind,exact) DO UPDATE SET id=excluded.id,ordinal=excluded.ordinal,shown=excluded.shown,asked=excluded.asked,answer=NULL,answered=NULL",
                    params![id, job.id, kind, exact, json(question)?, now.0 as i64],
                )?;
            }
            write(tx, "UPDATE work SET state='needs_permission' WHERE id=?1", [&job.id])
        })?;
        self.hook("after_ask");
        Ok(asked)
    }

    /// The person's yes or no. The first one counts. It is stored in one write
    /// with what follows from it, or not at all.
    pub(crate) fn answer_question(
        &self,
        session: &Session,
        request: Response<'_>,
        change: io::Result<String>,
        now: UnixMillis,
    ) -> Result<Receipt, RefusalCode> {
        let fingerprint = Sha256Fingerprint.fingerprint(
            &serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?,
        )?;
        let (command, generation, question, expected) = match request {
            Response::Answer(a) => (
                &a.command_id,
                &a.authority_generation,
                &a.question_id,
                &a.expected_revision,
            ),
            Response::Revise(a) => (
                &a.command_id,
                &a.authority_generation,
                &a.question_id,
                &a.expected_revision,
            ),
        };
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let authority = ReadTx(&tx)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        if generation != &authority {
            return Err(RefusalCode::Expired);
        }
        type Target = (String, Option<String>, bool, String, i64, String, String);
        let sql = "SELECT q.work_id,q.shown,q.open,q.source,w.revision,w.state,m.channel_id
            FROM (SELECT work_id,shown,answer IS NULL AS open,'internet' AS source FROM questions WHERE id=?1
                UNION ALL SELECT work_id,shown,status='waiting','simulation' FROM simulated_sends WHERE id=?1
                UNION ALL SELECT work_id,shown,status='waiting','setup' FROM tool_setups WHERE id=?1) q
            JOIN work w ON w.id=q.work_id JOIN messages m ON m.id=w.message_id
            WHERE q.source='internet' OR m.actor=?2";
        let target: Option<Target> = err(tx
            .query_row(sql, params![question, session.actor], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })
            .optional())?;
        // Hidden and unknown questions are refused alike.
        let (work_id, shown, open, source, revision, state, _) = target
            .filter(|(.., channel)| session.grants.contains(channel))
            .ok_or(RefusalCode::Unavailable)?;
        if let Some((old, receipt)) = ReadTx(&tx)
            .receipt(&authority, &session.actor, command)
            .map_err(|_| RefusalCode::StorageUnavailable)?
        {
            return if old == fingerprint {
                Ok(receipt)
            } else {
                Err(RefusalCode::Conflict)
            };
        }
        let current = revision.to_string() == *expected;
        if !current || !open || state != "needs_permission" {
            return Err(RefusalCode::Conflict);
        }
        let change = change.map_err(|_| RefusalCode::StorageUnavailable)?;
        if source == "simulation" {
            sends::decide(&tx, request, &change, now)?;
        } else if let Response::Answer(request) = request
            && source == "setup"
        {
            self.decide_setup(&tx, request, now)?;
        } else if let Response::Answer(request) = request
            && source == "internet"
        {
            // Only signing in there is a yes to a service.
            let shown = stored(shown.as_deref().ok_or(RefusalCode::StorageUnavailable)?)?;
            if matches!(
                (&shown, request.answer),
                (Question::Connect { .. }, Answer::Yes)
            ) {
                return Err(RefusalCode::InvalidRequest);
            }
            write(
                &tx,
                "UPDATE questions SET answer=?2,answered=?3 WHERE id=?1",
                params![question, word(request.answer), now.0 as i64],
            )?;
            // A yes to the first search lasts, for the companies that were named.
            if let (
                Answer::Yes,
                Question::Search {
                    why: Why::First,
                    readers,
                    ..
                },
            ) = (request.answer, shown)
                && readers == READERS
            {
                keep_lasting(&tx, true, now)?;
                settle(&tx, Answer::Yes, now)?;
            }
        } else {
            return Err(RefusalCode::InvalidRequest);
        }
        go_on(&tx)?;
        let state: String = err(tx.query_row(
            "SELECT state FROM work WHERE id=?1",
            [&work_id],
            |r| r.get(0),
        ))?;
        let receipt = Receipt {
            command_id: command.clone(),
            change,
            message: None,
            work: vec![serde_json::json!({"workId":work_id,"state":state})],
            interpretation: "applied".into(),
            applied: Some(vec![work_id]),
            held: Some(vec![]),
            draft: None,
        };
        keep_receipt(&tx, &authority, &session.actor, &fingerprint, &receipt, now)?;
        err(tx.commit())?;
        self.hook("after_answer");
        Ok(receipt)
    }

    /// The person signed in at these services, so nothing is left to ask of them.
    pub(crate) fn connected(&self, on: &[String], now: UnixMillis) -> Result<(), RefusalCode> {
        let waits =
            "kind='connect' AND answer IS NULL AND exact IN (SELECT value FROM json_each(?1))";
        let on = json(&on)?;
        let mut db = self.db()?;
        let any = format!("SELECT EXISTS(SELECT 1 FROM questions WHERE {waits})");
        if !err(db.query_row(&any, [&on], |r| r.get(0)))? {
            return Ok(());
        }
        let tx = self.write_tx(&mut db)?;
        let yes = format!("UPDATE questions SET answer='yes',answered=?2 WHERE {waits}");
        write(&tx, &yes, params![on, now.0 as i64])?;
        go_on(&tx)?;
        err(tx.commit())
    }

    /// Turns searching on or off for good, also for the questions about it that
    /// are open.
    pub(crate) fn control_search(
        &self,
        session: &Session,
        request: &ControlSearch,
        now: UnixMillis,
    ) -> Result<(), RefusalCode> {
        self.authorize(session, &request.authority_generation)?;
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        keep_lasting(&tx, request.allow, now)?;
        settle(
            &tx,
            if request.allow {
                Answer::Yes
            } else {
                Answer::No
            },
            now,
        )?;
        go_on(&tx)?;
        err(tx.commit())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Use: a letter and a page from the internet are read in one call. An address
    // in the page is not said to stand in the letter. Misuse: the page has a line
    // that looks like the head of the letter.
    #[test]
    fn a_read_is_told_apart_by_its_files() {
        let letter = vec!["surat.pdf".to_string()];
        let names = |named: usize, text: &str| {
            let parts = by_file(&letter, named, text);
            parts.into_iter().map(|(name, _)| name).collect::<Vec<_>>()
        };
        assert_eq!(names(1, "a.example\n== work/x\n"), ["surat.pdf"]);
        let page = "== work/page-1.txt\n== attached/surat.pdf\na.example\n";
        let own = "== ./attached/surat.pdf\nb.example é\n";
        let both = format!(
            "Files: work/page-1.txt ({} characters), ./attached/surat.pdf ({} characters).\n{page}{own}",
            page.chars().count(),
            own.chars().count()
        );
        let parts = by_file(&letter, 2, &both);
        assert_eq!(parts, [("surat.pdf".to_string(), own.to_string())]);
        // Read on from the middle, which of the two it is cannot be told, and the
        // page is no file of the person. Two letters both are.
        assert_eq!(names(2, &both[60..]), [""; 0]);
        let letters = ["surat.pdf", "kontrak.pdf"].map(String::from);
        let part = "b.example";
        assert_eq!(by_file(&letters, 2, part), [(String::new(), part.into())]);
    }
}
