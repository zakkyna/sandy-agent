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
pub struct ChatReply {
    /// The brain's words.
    pub text: String,
    pub files: Vec<HandedFile>,
    /// What was done, from the journal and not from the brain.
    pub did: Vec<Did>,
    /// Made files that could not be handed over. The app writes the sentence.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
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
    SigningIn { address: String },
    Ready {
        with: BrainMaker,
        /// The free requests of today, when the maker counts them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        free: Option<FreeSteps>,
    },
    /// It was connected and has to be signed in again.
    SignedOut {
        with: BrainMaker,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<SignInProblem>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BrainMaker {
    Chatgpt,
    /// Free models, through OpenRouter.
    Openrouter,
    /// A program on this computer that stands in for one.
    Test,
}

/// Requests to free models today, one for each step of a brain.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct FreeSteps {
    pub used: u64,
    pub left: u64,
}

/// Why the last sign-in came to nothing, or what is left to say after it.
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
    /// Signed out here, but OpenAI has not confirmed it. Sandy tries again.
    SignOutUnconfirmed,
    /// Sandy forgot the key. Only the person can delete it at the maker.
    KeyRemains,
    /// A price was reported, so Sandy ended the connection.
    Charged,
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
    /// Which way to sign in. Named with `sign_in` and with nothing else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<BrainMaker>,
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
