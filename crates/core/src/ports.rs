#[derive(Clone, Copy, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
pub struct UnixMillis(pub u64);

pub trait Clock {
    fn now(&self) -> UnixMillis;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub actor: String,
    pub device: String,
    pub device_generation: String,
    pub authority_generation: String,
    pub grants: Vec<String>,
}

impl Session {
    pub fn owner() -> Self {
        Self {
            actor: "owner".into(),
            device: "local".into(),
            device_generation: "1".into(),
            authority_generation: "1".into(),
            grants: vec!["general".into()],
        }
    }
}

use crate::protocol::{MessageRef, Receipt};

pub trait StoreTx {
    type Error;
    fn authority(&self) -> Result<String, Self::Error>;
    fn receipt(
        &self,
        authority: &str,
        actor: &str,
        command_id: &str,
    ) -> Result<Option<(String, Receipt)>, Self::Error>;
    fn message(
        &self,
        actor: &str,
        client_message_id: &str,
    ) -> Result<Option<(String, MessageRef)>, Self::Error>;
    fn target_available(&self, channel: &str, reply_to: Option<&str>) -> Result<bool, Self::Error>;
}

pub trait IdSource: Send + Sync {
    fn id(&self, prefix: &str) -> std::io::Result<String>;
}

pub trait Fingerprint {
    fn fingerprint(
        &self,
        value: &serde_json::Value,
    ) -> Result<String, crate::protocol::RefusalCode>;
}

#[derive(Clone, Debug)]
pub struct Artifact {
    pub digest: String,
    pub size: u64,
}

pub trait Artifacts {
    type Staged;
    fn stage(&self, bytes: &[u8]) -> std::io::Result<Self::Staged>;
    fn promote(&self, staged: Self::Staged) -> std::io::Result<Artifact>;
    fn open(&self, artifact: &Artifact) -> std::io::Result<Vec<u8>>;
}

pub trait Documents {
    fn read(&self, source_id: &str) -> Option<Vec<u8>>;
}
pub trait Cancellation {
    fn cancelled(&self) -> bool;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    ListPdf,
    ListTotalPdf,
}
impl Operation {
    pub const ALL: [Self; 2] = [Self::ListPdf, Self::ListTotalPdf];
    /// The stored word. The first one predates the second.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ListPdf => "menu_pdf",
            Self::ListTotalPdf => "list_total_pdf",
        }
    }
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == word)
    }
}
pub struct Assignment {
    pub work_id: String,
    pub attempt_id: String,
    pub generation: u64,
    pub direction_revision: String,
    pub instruction: String,
    pub operation: Operation,
    pub base: crate::work::menu::PriceList,
    /// The amounts Sandy read from the instruction, relative to `base`. An
    /// instruction may refer to the original file, which `base` does not show.
    pub changes: Vec<crate::work::menu::ProposedChange>,
    pub title: String,
    pub language: String,
    /// The sum Sandy added, when the list is to carry one.
    pub total: Option<crate::work::menu::Rupiah>,
    pub deadline: UnixMillis,
    pub max_output_bytes: usize,
}
pub struct WorkerProposal {
    pub proposal: crate::work::menu::Proposal,
    pub output: Vec<u8>,
}
pub enum WorkerReply {
    Proposal(WorkerProposal),
    Question(crate::work::menu::Question),
    Failed,
}
pub trait Worker {
    fn run(&self, assignment: &Assignment, cancellation: &dyn Cancellation) -> WorkerReply;
    /// Whether fixed rules make the output, not a model.
    fn scripted(&self) -> bool {
        false
    }
}

/// A file attached to a message, as far as Sandy could read it.
#[derive(Clone)]
pub struct HeardFile {
    pub source_id: String,
    pub name: String,
    pub list: Result<crate::work::menu::PriceList, crate::work::menu::Question>,
}
/// A message before anyone decided what it asks for.
pub struct Heard {
    pub text: String,
    pub output_language: Option<String>,
    pub files: Vec<HeardFile>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Reading {
    MakeList {
        source_id: String,
        language: String,
        with_total: bool,
    },
    /// A change to a list that already exists.
    Change,
    Say(Said),
}
/// Why Sandy answers instead of starting work. The app writes the sentence, so
/// this carries no prose.
#[derive(Debug, PartialEq, Eq)]
pub enum Said {
    /// A file came without a word about what to do with it.
    WhatToDo {
        name: String,
    },
    NeedsFile,
    /// With the thing that does work here: a list from the file `name`, or with
    /// `amount` too, a new price for the item `name`.
    CannotDoYet {
        name: Option<String>,
        amount: Option<String>,
    },
    /// Nothing works here, though the file `name` was sent.
    NothingForFile {
        name: String,
    },
    /// The list of the file `name` is asked for, and it is already made.
    AlreadyMade {
        name: String,
    },
    /// The list is asked for while a question about it waits.
    StillAsking,
    OneFileOnly,
    FileUnclear {
        name: String,
        reason: serde_json::Value,
    },
    ListStopped,
    /// Every price the sentence asks for is already so.
    Unchanged {
        name: String,
        amount: String,
    },
    WhichFile {
        choices: Vec<ListChoice>,
    },
}
/// A finished list the person may have meant.
#[derive(Debug, PartialEq, Eq)]
pub struct ListChoice {
    pub result_id: String,
    pub version: String,
    pub title: String,
    pub name: String,
}
impl Said {
    /// The answer as the app receives it, without the message it answers.
    pub fn body(&self, scripted: bool) -> serde_json::Value {
        use serde_json::json;
        let mut body = match self {
            Self::WhatToDo { name } => json!({"code":"what_to_do","name":name}),
            Self::NeedsFile => json!({"code":"needs_file"}),
            Self::CannotDoYet { name, amount } => match (name, amount) {
                (None, _) => json!({"code":"cannot_do_yet","can":[]}),
                (Some(name), None) => {
                    json!({"code":"cannot_do_yet","can":["list_from_file"],"name":name})
                }
                (Some(name), Some(amount)) => {
                    json!({"code":"cannot_do_yet","can":["change_amount"],"name":name,"amount":amount})
                }
            },
            Self::NothingForFile { name } => {
                json!({"code":"cannot_do_yet","can":[],"name":name})
            }
            Self::AlreadyMade { name } => json!({"code":"already_made","name":name}),
            Self::StillAsking => json!({"code":"still_asking"}),
            Self::OneFileOnly => json!({"code":"one_file_only"}),
            Self::FileUnclear { name, reason } => {
                let mut body = json!({"code":"file_unclear","name":name,"reason":reason["code"]});
                for amount in ["stated", "sum", "item"] {
                    if let Some(value) = reason.get(amount) {
                        body[amount] = value.clone();
                    }
                }
                body
            }
            Self::ListStopped => json!({"code":"list_stopped"}),
            Self::Unchanged { name, amount } => {
                json!({"code":"already","name":name,"amount":amount})
            }
            Self::WhichFile { choices } => {
                let choices: Vec<_> = choices
                    .iter()
                    .map(|c| json!({"resultId":c.result_id,"version":c.version,"title":c.title,"name":c.name}))
                    .collect();
                json!({"code":"which_file","choices":choices})
            }
        };
        body["scripted"] = scripted.into();
        body
    }
}
/// The model that reads a message. It proposes; the host decides what runs.
pub trait Interpreter {
    fn interpret(&self, heard: &Heard) -> Reading;
    /// Whether the answers come from fixed rules and not from a model.
    fn scripted(&self) -> bool;
}
