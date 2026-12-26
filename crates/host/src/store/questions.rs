//! What went to the internet, what the person was asked first, and what they
//! said.
use super::journal::{Job, SENT};
use super::*;
use crate::tools::search::READERS;
use sandy_core::agent::Web;
use sandy_core::policy::address::Address;
use sandy_core::policy::internet::{Answer, Asked, Known, Question, SearchState, Why};
use sandy_core::protocol_chat::{QuestionView, Searched, Source, WebView};
use sandy_core::protocol_control::{AnswerQuestion, ControlSearch};

/// The most sources of an answer, unless more pages were opened.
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
fn sent(db: &Connection, work: &str) -> Result<Vec<Web>, RefusalCode> {
    let mut statement = err(db.prepare("SELECT web,step AS at,ordinal FROM calls WHERE work_id=?1 AND web IS NOT NULL AND ended IS NOT NULL UNION ALL SELECT say,seq,0 FROM steps WHERE work_id=?1 AND speaker='sandy' AND keep=?2 ORDER BY at,ordinal"))?;
    let rows: Vec<String> = err(err(statement.query_map([work, SENT], |r| r.get(0)))?.collect())?;
    rows.iter().map(|web| stored(web)).collect()
}

/// Notes what was sent before the steps that sent it are thrown away.
pub(super) fn keep_sent(tx: &Transaction<'_>, work: &str) -> Result<(), RefusalCode> {
    // One that was cut off may have been sent as well.
    err(tx.execute(
        "INSERT INTO steps(work_id,seq,speaker,say,keep,created) SELECT ?1,(SELECT MAX(seq) FROM steps WHERE work_id=?1)+ROW_NUMBER() OVER (ORDER BY step,ordinal),'sandy',web,?2,begun FROM calls WHERE work_id=?1 AND web IS NOT NULL",
        [work, SENT],
    ))?;
    Ok(())
}

/// What a read brought, by the file of the person it came from. Drafts and pages
/// that were saved are none.
fn by_file(files: &[String], text: &str) -> Vec<(String, String)> {
    let text = format!("\n{text}");
    let sections: Vec<&str> = text.split("\n== ").skip(1).collect();
    if let ([file], 0 | 1) = (files, sections.len()) {
        return vec![(file.clone(), text)];
    }
    let from = |section: &&str| {
        let path = section.lines().next()?;
        let path = path.strip_prefix("./").unwrap_or(path);
        if !["attached/", "results/"]
            .iter()
            .any(|own| path.starts_with(own))
        {
            return None;
        }
        files.iter().find(|file| path.contains(file.as_str()))
    };
    sections
        .iter()
        .filter_map(|section| Some((from(section)?.clone(), section.to_string())))
        .collect()
}

/// What waits for an answer in a job, in the order it was asked.
pub(super) fn open_questions(
    db: &Connection,
    work: &str,
) -> Result<Vec<QuestionView>, RefusalCode> {
    let mut statement = err(db.prepare(
        "SELECT id,shown FROM questions WHERE work_id=?1 AND answer IS NULL ORDER BY ordinal",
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

fn add<T: PartialEq>(to: &mut Vec<T>, one: T) {
    if !to.contains(&one) {
        to.push(one);
    }
}

/// What the person is told of the internet under an answer. None when nothing
/// went out and nothing was asked.
pub(super) fn web_view(
    db: &Connection,
    work: &str,
    text: &str,
) -> Result<Option<WebView>, RefusalCode> {
    let mut view = WebView {
        searches: Vec::new(),
        sources: Vec::new(),
        declined: Vec::new(),
        search_declined: false,
        unread: Vec::new(),
    };
    let sent = sent(db, work)?;
    let of = |page: &str| Address::parse(page).ok();
    let host = |page: &str| of(page).map(|address| address.host().to_string());
    let add_source = |sources: &mut Vec<Source>, source: Source| {
        let same = |other: &Source| match (of(&other.address), of(&source.address)) {
            (Some(one), Some(other)) => one.same(&other),
            _ => other.address == source.address,
        };
        if !sources.iter().any(same) {
            sources.push(source);
        }
    };
    for web in &sent {
        if let Some(words) = &web.words {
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
            for page in &web.pages {
                // Whose page it was in the end.
                let site = web.hosts.last().cloned().or_else(|| host(&page.address));
                let source = Source {
                    address: page.address.clone(),
                    site: site.unwrap_or_default(),
                    title: page.title.clone(),
                    opened: true,
                };
                add_source(&mut view.sources, source);
            }
        }
    }
    // Something was sent to every page that was opened, so none is left out.
    let most = view.sources.len().max(MOST_SOURCES);
    for page in sent
        .iter()
        .filter(|web| web.words.is_some())
        .flat_map(|web| &web.pages)
    {
        if let Some(address) = of(&page.address).filter(|address| address.stands_in(text)) {
            let source = Source {
                address: page.address.clone(),
                site: address.host().into(),
                title: page.title.clone(),
                opened: false,
            };
            add_source(&mut view.sources, source);
        }
    }
    view.sources.truncate(most);
    // One that answered another time was read after all.
    let sources = &view.sources;
    view.unread
        .retain(|site| !sources.iter().any(|source| source.site == *site));
    let mut statement = err(
        db.prepare("SELECT shown FROM questions WHERE work_id=?1 AND answer='no' ORDER BY ordinal")
    )?;
    let declined: Vec<String> = err(err(statement.query_map([work], |r| r.get(0)))?.collect())?;
    for shown in &declined {
        match stored(shown)? {
            Question::Search { .. } => view.search_declined = true,
            Question::Address { site, .. } => add(&mut view.declined, site),
        }
    }
    Ok((!sent.is_empty() || !declined.is_empty()).then_some(view))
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
fn go_on(tx: &Transaction<'_>) -> Result<(), RefusalCode> {
    err(tx.execute("UPDATE work SET state='pending' WHERE state='needs_permission' AND NOT EXISTS(SELECT 1 FROM questions WHERE work_id=work.id AND answer IS NULL)", []))?;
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
            // Without the steps that were thrown away: what those found is gone.
            used: err(db.query_row(
                "SELECT COUNT(*) FROM calls WHERE work_id=?1 AND web IS NOT NULL AND ended IS NOT NULL",
                [&job.id],
                |r| r.get::<_, i64>(0),
            ))? as usize,
            ..Known::default()
        };
        let mut statement =
            err(db.prepare("SELECT parts FROM messages WHERE channel_id=?1 ORDER BY seq"))?;
        let messages: Vec<String> =
            err(err(statement.query_map([&job.channel], |r| r.get(0)))?.collect())?;
        for parts in &messages {
            for part in stored::<Vec<MessagePart>>(parts)? {
                match part {
                    MessagePart::Text { text, .. } => known.typed.push(text),
                    MessagePart::Attachment { name, .. } => known.read.push((name, String::new())),
                    MessagePart::Reference { .. } => {}
                }
            }
        }
        let mut statement = err(db.prepare("SELECT c.files,c.outcome FROM calls c JOIN work w ON w.id=c.work_id JOIN messages m ON m.id=w.message_id WHERE m.channel_id=?1 AND c.kind='read' AND c.refused=0 AND c.files<>'[]' ORDER BY m.seq,c.step,c.ordinal"))?;
        let reads: Vec<(String, String)> = err(err(
            statement.query_map([&job.channel], |r| Ok((r.get(0)?, r.get(1)?)))
        )?
        .collect())?;
        for (files, text) in &reads {
            known
                .read
                .extend(by_file(&stored::<Vec<String>>(files)?, text));
        }
        let mut statement = err(db.prepare("SELECT w.id FROM work w JOIN messages m ON m.id=w.message_id WHERE m.channel_id=?1 ORDER BY m.seq"))?;
        let jobs: Vec<String> =
            err(err(statement.query_map([&job.channel], |r| r.get(0)))?.collect())?;
        for work in &jobs {
            let searches = sent(&db, work)?
                .into_iter()
                .filter(|web| web.words.is_some());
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
        request: &AnswerQuestion,
        change: io::Result<String>,
        now: UnixMillis,
    ) -> Result<Receipt, RefusalCode> {
        let fingerprint = Sha256Fingerprint.fingerprint(
            &serde_json::to_value(request).map_err(|_| RefusalCode::InvalidRequest)?,
        )?;
        let mut db = self.db()?;
        let tx = self.write_tx(&mut db)?;
        let authority = ReadTx(&tx)
            .authority()
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        submit_message::authorize(session, &authority)?;
        if request.authority_generation != authority {
            return Err(RefusalCode::Expired);
        }
        type Target = (String, String, bool, i64, String, String);
        let target: Option<Target> = err(tx.query_row("SELECT q.work_id,q.shown,q.answer IS NULL,w.revision,w.state,m.channel_id FROM questions q JOIN work w ON w.id=q.work_id JOIN messages m ON m.id=w.message_id WHERE q.id=?1", [&request.question_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).optional())?;
        // Hidden and unknown questions are refused alike.
        let (work_id, shown, open, revision, state, _) = target
            .filter(|(.., channel)| session.grants.contains(channel))
            .ok_or(RefusalCode::Unavailable)?;
        if let Some((old, receipt)) = ReadTx(&tx)
            .receipt(&authority, &session.actor, &request.command_id)
            .map_err(|_| RefusalCode::StorageUnavailable)?
        {
            return if old == fingerprint {
                Ok(receipt)
            } else {
                Err(RefusalCode::Conflict)
            };
        }
        let current = revision.to_string() == request.expected_revision;
        if !current || !open || state != "needs_permission" {
            return Err(RefusalCode::Conflict);
        }
        write(
            &tx,
            "UPDATE questions SET answer=?2,answered=?3 WHERE id=?1",
            params![request.question_id, word(request.answer), now.0 as i64],
        )?;
        // A yes to the first search lasts, for the companies that were named.
        if let (
            Answer::Yes,
            Question::Search {
                why: Why::First,
                readers,
                ..
            },
        ) = (request.answer, stored(&shown)?)
            && readers == READERS
        {
            keep_lasting(&tx, true, now)?;
            settle(&tx, Answer::Yes, now)?;
        }
        go_on(&tx)?;
        let state: String = err(tx.query_row(
            "SELECT state FROM work WHERE id=?1",
            [&work_id],
            |r| r.get(0),
        ))?;
        let receipt = Receipt {
            command_id: request.command_id.clone(),
            change: change.map_err(|_| RefusalCode::StorageUnavailable)?,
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
    // in the page is not said to stand in the letter.
    #[test]
    fn a_read_is_told_apart_by_its_files() {
        let letter = vec!["surat.pdf".to_string()];
        assert_eq!(by_file(&letter, "a.example")[0].0, "surat.pdf");
        let both = "Files: work/page-1.txt (9 characters), attached/surat.pdf (9 characters).\n== work/page-1.txt\na.example\n== attached/surat.pdf\nb.example";
        let parts = by_file(&letter, both);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].0, "surat.pdf");
        assert!(parts[0].1.contains("b.example") && !parts[0].1.contains("a.example"));
    }
}
