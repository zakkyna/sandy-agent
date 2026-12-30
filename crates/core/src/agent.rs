//! What the loop, a brain and the tools hand to one another.
use crate::policy::gate::Kind;
use crate::policy::internet::Reach;
use crate::ports::{Cancellation, UnixMillis};
use crate::protocol::{Pace, Transcript};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

/// The model that decides the next step. It keeps nothing between two steps.
pub trait Brain: Send + Sync {
    /// `rules` is the general prompt, the same for every request. Every call in
    /// `talk` is followed by its outcome. A reply that broke off or has nothing
    /// in it is a step too, which the loop goes on from. Once `stop` is set the result does not matter, but it
    /// has to come within a second.
    fn next(
        &self,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
    ) -> Result<Step, Trouble>;

    /// The same at the pace of the request. `writing` is given the words of the
    /// reply piece by piece as they arrive, and None when those so far are not
    /// the answer after all: the reply asks for a tool, or another one begins.
    /// A brain that has one pace and gives its words whole needs only `next`.
    fn next_at(
        &self,
        _pace: Pace,
        rules: &str,
        talk: &[Entry],
        tools: &[ToolSpec],
        stop: &dyn Cancellation,
        _writing: &dyn Fn(Option<&str>),
    ) -> Result<Step, Trouble> {
        self.next(rules, talk, tools, stop)
    }

    /// The name of an AI the person chose that has a research of its own.
    fn researcher(&self) -> Option<String> {
        None
    }

    /// Its whole report on `question`, with the addresses of its sources. It
    /// gets nothing but the question and searches the internet by itself.
    fn research(&self, _question: &str, _stop: &dyn Cancellation) -> Result<String, Trouble> {
        Err(Trouble::NeedsBrain)
    }

    /// Whether work that waits for a brain may go on. False after `next` said
    /// [`Trouble::SignedOut`] or [`Trouble::NeedsBrain`], until the person acts.
    fn ready(&self) -> bool;

    /// Moves when the person signs in or out, so that what an earlier
    /// connection was refused does not hold up work.
    fn connection(&self) -> u64 {
        0
    }
}

/// One line of the conversation, as a brain is shown it.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    /// What the person wrote. Files are paths in the job folder.
    Person {
        text: String,
        files: Vec<String>,
    },
    /// What the brain said, with the files that were handed over with it.
    Said {
        text: String,
        files: Vec<String>,
        keep: Option<String>,
    },
    Call(Call),
    /// What came of the call with this id.
    Outcome {
        call: String,
        outcome: Outcome,
    },
    /// Sandy's own words to the brain, such as a made file that does not open.
    Sandy(String),
}

/// One step of a brain. Without calls, `say` is the answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub say: String,
    pub calls: Vec<Call>,
    /// What the brain's maker wants back unchanged with the next request, such as
    /// sealed reasoning. Only the adapter that wrote it reads it.
    pub keep: Option<String>,
    pub used: Usage,
    /// The reply broke off before its end, so no call of it runs.
    pub cut: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub id: String,
    pub tool: String,
    /// The object the brain sent. One that cannot be read stays the text it was.
    pub arguments: Value,
}

/// Tokens of one step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
}

/// Why there is no step. The app writes the sentence.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Trouble {
    /// No brain is connected, or the connected account may not be used for this.
    NeedsBrain,
    /// The account has to be signed in again.
    SignedOut,
    /// The maker's limit is reached, until this time when the maker says it.
    /// For free models it is the day's limit.
    Limit {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<UnixMillis>,
    },
    /// Too many requests within one minute.
    MinuteLimit {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<UnixMillis>,
    },
    /// Whoever runs the model has no room for it now.
    Busy {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<UnixMillis>,
    },
    /// No model that Sandy may use can take the request.
    NoModel {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<UnixMillis>,
    },
    /// The maker wants money first.
    NoCredit,
    /// No request was sent because the route could incur extra costs.
    BillingUnknown,
    /// The maker would not answer this request.
    Blocked,
    /// A price was reported where none may be.
    Charged,
    Offline,
    /// The maker was reached and no step came of it. The person is told what
    /// [`Trouble::Offline`] says.
    Failed,
    /// More than the brain or one job can hold.
    TooLong,
    /// Too long for one model, while the others are busy until this time, or
    /// failed when there is none. A shorter talk may still be taken, and is
    /// tried before this is waited out.
    Crowded {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<UnixMillis>,
    },
    Broken,
}

/// A tool as the brain is told about it.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// A JSON Schema of the arguments.
    pub parameters: Value,
    pub kind: Kind,
}

/// Only this message's accepted transcripts, keyed by path of the verified copy.
/// A model cannot add one to the arguments of a tool call.
pub type Transcripts<'a> = std::collections::HashMap<&'a str, &'a Transcript>;

/// The general tools. The loop asks the gate first, so a tool only guards its
/// paths: everything it touches lies in the job folder.
pub trait Tools: Send + Sync {
    fn specs(&self) -> Vec<ToolSpec>;

    /// The files a call is about, for the line "Reading bill.pdf": names alone,
    /// and for reading only names that are in the folder, so that no sentence of
    /// a brain gets there.
    fn about(&self, folder: &Path, call: &Call) -> Vec<String>;

    /// The text of a file as lines, to compare a made file with the one it was
    /// made from. None for a file that cannot be compared.
    fn lines(&self, _file: &Path, _stop: &dyn Cancellation) -> Option<Vec<String>> {
        None
    }

    /// Of the files a message brings, as paths in the job folder, those the
    /// loop reads with `read_file` before the brain is first asked.
    fn to_read_first(&self, _folder: &Path, _files: &[String]) -> Vec<String> {
        Vec::new()
    }

    /// What this call wants from the internet: `run` with the same call sends
    /// just that and nothing else. None for one that reaches nothing. The error
    /// is for the brain, when what it asks for can never be reached.
    fn reaches(&self, _call: &Call) -> Result<Option<Reach>, String> {
        Ok(None)
    }

    /// Runs one call. When `stop` is set it ends everything it started and
    /// returns. The outcome is then not used.
    fn run(&self, folder: &Path, call: &Call, stop: &dyn Cancellation) -> Outcome;

    /// Provide reviewed file contents separately from the model's arguments.
    fn run_with_transcripts(
        &self,
        folder: &Path,
        call: &Call,
        stop: &dyn Cancellation,
        _transcripts: &Transcripts<'_>,
    ) -> Outcome {
        self.run(folder, call, stop)
    }

    /// Opens a made file before the person gets it. The error is for the brain.
    fn open(&self, file: &Path, stop: &dyn Cancellation) -> Result<Opened, String>;

    /// Ends whatever still runs for this job folder. False when something could
    /// not be ended.
    fn end(&self, _folder: &Path) -> bool {
        true
    }
}

/// How the outcome of a program begins that ran to its end without an error.
pub const RAN_WELL: &str = "exit: 0\n";
/// How it begins when the time limit ended the program.
pub const TIMED_OUT: &str = "stopped after 120 s";

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// It ran, also when a program ended with an error.
    Done {
        text: String,
        pictures: Vec<Picture>,
        /// The drafts it made or changed, as names in `out/`.
        made: Vec<String>,
        /// Of the files the call is about, those that could not be read.
        unread: Vec<String>,
        /// What went over the internet. Always there when anything did, also
        /// when nothing came of it, and for a search that could not be made.
        web: Option<Box<Web>>,
    },
    /// It did not run, and nothing left this computer. In words for the brain.
    Refused(String),
}

/// What one call did on the internet, for the journal and for the person.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Web {
    /// The words of a search. None for a page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// The companies that were sent the words, in that order. None when all of
    /// them had just failed.
    pub asked: Vec<String>,
    /// No result or page came of it.
    pub failed: bool,
    /// The results of a search, or the page that was opened. Without those of a
    /// company whose results cannot be told from what a page wrote into them.
    pub pages: Vec<Page>,
    /// Every host that was dialled for a page, the last one being whose it is.
    pub hosts: Vec<String>,
    /// A question that was looked into. What that sent is in `more`, one after
    /// another, and nothing of it is here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    /// The AI that did it with a research of its own. The pages are those its
    /// report names: no address in it counts as known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<Web>,
    /// The service where the person has an account that it went to instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    /// What was begun there that may have changed something, as the service calls
    /// it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub did: Option<String>,
    /// The kind of work that the AI in `by` does on a project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<crate::protocol_chat::Role>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Page {
    /// As [`crate::policy::address::Address::text`] has it.
    pub address: String,
    pub title: String,
}

/// A picture for the brain to look at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// What it shows: a path in the job folder, with the page when it is one of
    /// a file, such as "attached/bill.pdf, page 2". Said right before it.
    pub name: String,
    pub media_type: String,
    pub bytes: Vec<u8>,
}

/// What a file turned out to be when it was opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub media_type: String,
    /// How many pages can be pictured. None for a file without pages.
    pub pages: Option<u32>,
}
