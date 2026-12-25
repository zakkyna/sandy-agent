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
