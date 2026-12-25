use crate::agent::Trouble;
use crate::policy::gate::Kind;
use crate::protocol::{MessagePart, ProtocolVersion};
use crate::work::state::WorkState;
use serde::{Deserialize, Serialize};

/// A chat as the person sees it, oldest message first.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChatView {
    pub channel_id: String,
    /// Moves when anything shown here moves.
    pub revision: String,
    pub brain: BrainState,
    pub turns: Vec<Turn>,
}

/// One message and what came of it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub message_id: String,
    pub parts: Vec<MessagePart>,
    /// Missing while the message waits behind other work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work: Option<WorkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued: Option<QueuedView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<ChatReply>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkView {
    pub work_id: String,
    pub state: WorkState,
    pub revision: String,
    /// Missing while the brain thinks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<Doing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<Trouble>,
}

/// What Sandy is doing now. The app writes the sentence.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Doing {
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QueuedView {
    pub queue_entry_id: String,
    pub revision: String,
    pub held: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChatReply {
    /// The brain's words.
    pub text: String,
    pub files: Vec<HandedFile>,
    /// What was done, from the journal and not from the brain.
    pub did: Vec<Did>,
}

/// A file Sandy made. Every version has its own id.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HandedFile {
    pub file_id: String,
    pub name: String,
    pub version: u32,
    pub media_type: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<u32>,
}

/// How often a kind of tool ran, and the files it read or made.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Did {
    pub kind: Kind,
    pub times: u32,
    pub files: Vec<String>,
}

/// The connection to the brain. It never carries a token.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BrainState {
    Missing {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<SignInProblem>,
    },
    /// The person is signing in at this address.
    SigningIn {
        address: String,
    },
    Ready {
        with: BrainMaker,
    },
    /// It was connected and has to be signed in again.
    SignedOut {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<SignInProblem>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BrainMaker {
    Chatgpt,
    /// A program on this computer that stands in for one.
    Test,
}

/// Why the last sign-in came to nothing.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SignInProblem {
    /// The person said no, or no to using their plan.
    Declined,
    /// The account may not be used by other apps.
    NotAllowed,
    TimedOut,
    Offline,
    Failed,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BrainControl {
    SignIn,
    Cancel,
    SignOut,
}

/// It has no command id: repeating one is harmless. A second `sign_in` gives the
/// address of the one under way.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlBrain {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    pub control: BrainControl,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetChat {
    #[serde(rename = "protocol")]
    _protocol: ProtocolVersion,
    #[serde(rename = "operation")]
    _operation: String,
    pub channel_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReadFile {
    #[serde(rename = "protocol")]
    _protocol: ProtocolVersion,
    #[serde(rename = "operation")]
    _operation: String,
    pub file_id: String,
    #[serde(default, deserialize_with = "crate::protocol::not_null")]
    pub page: Option<u64>,
    pub offset: u64,
    pub length: u64,
}
