use crate::policy::internet::Answer;
use crate::protocol::ProtocolVersion;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkControl {
    Pause,
    Resume,
    Stop,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlWork {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub command_id: String,
    pub authority_generation: String,
    pub work_id: String,
    pub expected_revision: String,
    pub control: WorkControl,
}

/// The person's yes or no to one question. It does not move the revision, so
/// that several questions can be answered one after the other.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnswerQuestion {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub command_id: String,
    pub authority_generation: String,
    pub question_id: String,
    /// The revision of the work the question belongs to.
    pub expected_revision: String,
    pub answer: Answer,
}

/// A new preview, never a yes. The old question cannot be answered afterwards.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviseSend {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub command_id: String,
    pub authority_generation: String,
    pub question_id: String,
    pub expected_revision: String,
    pub text: String,
}

/// Removal names the exact setup, even if a newer copy has the same name.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveTool {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub command_id: String,
    pub authority_generation: String,
    pub question_id: String,
    pub tool_id: String,
    pub digest: String,
}

/// Turns searching on or off for good. It has no command id: repeating one is
/// harmless.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlSearch {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    pub allow: bool,
}

/// Keeps what the person brought from another assistant, in place of what came from
/// there before. Empty words forget it. It has no command id: repeating one is
/// harmless.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlMemory {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    pub source: crate::protocol_chat::MemorySource,
    /// Has the program of `source` on this computer answer this from what it kept
    /// there, and keeps the answer. The text is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
    /// The note of Sandy to forget. Its text is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub text: String,
}

/// Tells which skills there are. With `keep` Sandy first copies those with these
/// names as they are now, and lets go of the others it has. `keepPlugins` does the
/// same for plugins. It has no command id: repeating one is harmless.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlSkills {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_plugins: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ServiceControl {
    /// Opens the sign-in of the service in the browser of the computer.
    Connect,
    Cancel,
    Disconnect,
}

/// Tells which services there are, after what `control` does to the one at
/// `address`. It has no command id: repeating one is harmless.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlServices {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<ServiceControl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProjectControl {
    /// Let Sandy work on the person's `folder`, in a copy.
    Add,
    /// Bring the changes into the person's folder. A new project goes into the
    /// `folder` that is named.
    Accept,
    /// Throw the changes away.
    Cancel,
    /// Start it and show it in the browser of the computer.
    Open,
    Close,
}

/// What the person does with a project. It has no command id: what was accepted
/// or cancelled is not done twice.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlProject {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    pub control: ProjectControl,
    /// Named with everything but `add`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleControl {
    On,
    Off,
    Delete,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlSchedule {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    pub schedule_id: String,
    pub control: ScheduleControl,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WayControl {
    Keep,
    Delete,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlWay {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    pub way_id: String,
    pub control: WayControl,
    /// The rules in the person's own words, when they changed them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how: Option<String>,
    /// The revision on the card the person kept, declined or deleted.
    pub seen: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ForgetRequest {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    pub channel_id: String,
    pub message_id: String,
}
