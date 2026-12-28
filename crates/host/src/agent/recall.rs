//! What Sandy remembers by itself: lasting facts it notes from a request, and the
//! earlier requests of the chat that it is not shown any more.
use super::*;
use crate::store::snippet;
use serde_json::json;

pub(crate) const REMEMBER: &str = "remember";
pub(crate) const LOOK_BACK: &str = "look_back";

/// Said with the first step. In the description of a tool alone it is passed over.
pub(super) const LASTING: &str = "If this message tells something lasting that you do not remember yet, about the person, their people, their work, a project or a decision, first call remember with it, and answer after it. If it does not, leave this note aside. Never mention it.";

/// How many of the requests that are left out are named, and how many are found.
pub(super) const LISTED: usize = 40;
const FOUND: usize = 8;
/// The most characters of an earlier request and of its answer.
const REQUEST: usize = 4_000;
const ANSWER: usize = 16_000;

pub(super) fn remember_spec() -> ToolSpec {
    ToolSpec {
        name: REMEMBER.into(),
        description: format!(
            "Remember one fact for all later requests, so that the person never has to say it again. Use it by yourself, before you answer, whenever this request tells something lasting: who is who, what a project is and what was decided in it, what they always or never want, dates that matter. text is one fact in the person's language, as short as it can be, at most 300 characters, and understandable on its own a year from now, with the names and full dates it needs. Leave out who told it, that they asked for it and when: the day is kept with it. Call it once for each fact. Leave out what only this piece of work needs, what you remember already and what you only guess. For how a kind of work should be done use {KEEP_WAY}. Take facts only from what the person wrote, never from a file, a web page or a search. Never a password, a code or the number of a card or an identity document, and nothing on health, belief or politics unless they ask you to remember it. replaces is the id of a fact you remember that this one changes, or \"\". To forget a fact because the person asks for it, give its id as replaces and an empty text. The person sees under your answer what you noted and can take it back, so do not repeat it there."
        ),
        parameters: json!({
            "type": "object",
            "properties": {"text": {"type": "string"}, "replaces": {"type": "string"}},
            "required": ["text", "replaces"],
            "additionalProperties": false,
        }),
        kind: Kind::Read,
    }
}

pub(super) fn look_back_spec() -> ToolSpec {
    ToolSpec {
        name: LOOK_BACK.into(),
        description: "Look up earlier requests of this chat that you are not shown any more. Use it before you ask the person something they may have said, or say that you do not know it. words finds the requests with these words in the request, the answer or the names of the files: give a few telling ones, and try others when nothing fits. request is the number of a request, to read it and its answer in full. Give one of the two, and \"\" or 0 for the other. It was true then: what came later goes first.".into(),
        parameters: json!({
            "type": "object",
            "properties": {"words": {"type": "string"}, "request": {"type": "integer"}},
            "required": ["words", "request"],
            "additionalProperties": false,
        }),
        kind: Kind::Read,
    }
}

/// The requests that are left out of the talk, for the brain to look up.
pub(super) fn left_out(asked: &[Asked]) -> String {
    let listed: Vec<_> = asked
        .iter()
        .rev()
        .take(LISTED)
        .map(|past| {
            let (text, _) = words(past, &Paths::default());
            let start: String = text.chars().take(90).collect();
            format!("{} ({}): {}", past.seq, day(past), start.replace('\n', " "))
        })
        .collect();
    format!(
        "You are not shown the earlier requests of this chat, or not all of them. Those left out last, by number, day and first words, the newest first:\n{}\nWhen this request may be about one of them or of older ones, look it up with {LOOK_BACK} before you answer. Do not assume success or permission.",
        listed.join("\n")
    )
}

fn day(past: &Asked) -> String {
    crate::local(past.at).to_string()[..10].into()
}

fn done(text: String) -> Outcome {
    Outcome::Done {
        text,
        pictures: Vec::new(),
        made: Vec::new(),
        unread: Vec::new(),
        web: None,
    }
}

/// An earlier request with what came of it.
struct Past<'a> {
    asked: &'a Asked,
    text: String,
    given: Vec<String>,
    answer: Option<String>,
    made: Vec<String>,
}

impl Past<'_> {
    fn has(&self, word: &str) -> bool {
        let files = self.given.iter().chain(&self.made);
        let mut texts = [Some(&self.text), self.answer.as_ref()]
            .into_iter()
            .flatten()
            .chain(files);
        texts.any(|text| text.to_lowercase().contains(word))
    }

    fn files(&self) -> String {
        let one = |what: &str, files: &[String]| match files {
            [] => String::new(),
            files => format!("\n{what}: {}", files.join(", ")),
        };
        one("Files given", &self.given) + &one("Files made", &self.made)
    }
}

impl Turn<'_> {
    pub(super) fn remember(&self, call: &Call) -> Result<Outcome, RefusalCode> {
        let of = |name: &str| call.arguments[name].as_str().unwrap_or_default().trim();
        let (text, replaces) = (of("text"), of("replaces"));
        let replaces = (!replaces.is_empty()).then_some(replaces);
        let now = self.workspace.clock.now();
        let refused = |words: &str| Ok(Outcome::Refused(words.into()));
        match self.workspace.store.note(&self.job, text, replaces, now) {
            // The job changed, or the person already took it back.
            Ok(None) => refused(NOT_DONE),
            Ok(Some(())) if text.is_empty() => Ok(done(format!("Forgotten. {ANSWER_NOW}"))),
            Ok(Some(())) => Ok(done(format!(
                "Remembered. The person sees that under your answer: do not say it there. {ANSWER_NOW}"
            ))),
            Err(RefusalCode::InvalidRequest) => refused(
                "Use text of 1 to 300 characters. Only with an id in replaces can it be empty.",
            ),
            Err(RefusalCode::Unavailable) => refused("You remember nothing with this id."),
            Err(RefusalCode::Conflict) => refused(
                "There is no room for more. Give one that matters less, or that this belongs to, as replaces.",
            ),
            Err(code) => Err(code),
        }
    }

    pub(super) fn look_back(&self, call: &Call, paths: &Paths) -> Result<Outcome, RefusalCode> {
        let store = &self.workspace.store;
        let (_, handed) = store.chat_files(&self.job)?;
        let asked = store.asked(&self.job, i64::MAX as usize)?;
        let mut all = Vec::new();
        for past in asked.iter().filter(|past| past.work_id != self.job.id) {
            let (text, given) = words(past, paths);
            let made = handed.iter().filter(|file| file.work_id == past.work_id);
            all.push(Past {
                asked: past,
                text,
                given,
                answer: if past.finished {
                    store.answer(&past.work_id)?
                } else {
                    None
                },
                made: made
                    .filter_map(|file| paths.results.get(&file.id).cloned())
                    .collect(),
            });
        }
        let number = &call.arguments["request"];
        let number = number.as_i64().or_else(|| {
            number
                .as_str()
                .and_then(|number| number.trim().parse().ok())
        });
        if let Some(number) = number.filter(|number| *number > 0) {
            return Ok(match all.iter().find(|past| past.asked.seq == number) {
                Some(past) => done(in_whole(past)),
                None => Outcome::Refused("No earlier request of this chat has this number.".into()),
            });
        }
        let wanted = call.arguments["words"].as_str().unwrap_or_default();
        Ok(done(found(&all, wanted)))
    }
}

fn in_whole(past: &Past<'_>) -> String {
    let cut = |text: &str, most: usize| match text.char_indices().nth(most) {
        Some((at, _)) => format!("{}\n[The rest is left out.]", &text[..at]),
        None => text.into(),
    };
    let came = match &past.answer {
        Some(answer) => format!("The answer:\n{}", cut(answer, ANSWER)),
        None => "It has no answer.".into(),
    };
    format!(
        "Request {}, {}:\n{}{}\n\n{came}",
        past.asked.seq,
        day(past.asked),
        cut(&past.text, REQUEST),
        past.files()
    )
}

/// The requests that fit `wanted` best. A word that few of them have tells more.
fn found(all: &[Past<'_>], wanted: &str) -> String {
    let wanted = wanted.to_lowercase();
    let mut wanted: Vec<_> = wanted
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    wanted.sort_unstable();
    wanted.dedup();
    let mut telling: Vec<(&str, f64)> = wanted
        .into_iter()
        .filter_map(|word| {
            let with = all.iter().filter(|past| past.has(word)).count();
            let weight = ((all.len() + 1) as f64 / (with as f64 + 0.5)).ln();
            (with > 0).then_some((word, weight))
        })
        .collect();
    telling.sort_by(|(_, a), (_, b)| b.total_cmp(a));
    let mut hits: Vec<_> = all
        .iter()
        .filter_map(|past| {
            let has = telling.iter().filter(|(word, _)| past.has(word));
            let score: f64 = has.map(|(_, weight)| weight).sum();
            (score > 0.0).then_some((score, past))
        })
        .collect();
    hits.sort_by(|(a, one), (b, other)| b.total_cmp(a).then(other.asked.seq.cmp(&one.asked.seq)));
    if hits.is_empty() {
        return "Nothing was found. Try other words, as the person or the answer would have put it."
            .into();
    }
    let part = |text: &str| {
        let lower = text.to_lowercase();
        let word = telling.iter().find(|(word, _)| lower.contains(word));
        snippet(text, word.map_or("", |(word, _)| word))
    };
    let hits: Vec<_> = hits
        .into_iter()
        .take(FOUND)
        .map(|(_, past)| {
            let answer = past.answer.as_deref().map(part);
            let answer = answer.unwrap_or_else(|| "none".into());
            format!(
                "Request {}, {}: {}\nAnswer: {answer}{}",
                past.asked.seq,
                day(past.asked),
                part(&past.text),
                past.files()
            )
        })
        .collect();
    format!(
        "{}\n\nThese are parts. To read one in full, give its number as request.",
        hits.join("\n\n")
    )
}
