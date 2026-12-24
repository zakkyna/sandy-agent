use serde::{Deserialize, Serialize};

use crate::protocol::ProtocolVersion;
use crate::work::decisions::DecisionValue;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnswerDecision {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub command_id: String,
    pub authority_generation: String,
    pub decision_id: String,
    pub expected_revision: String,
    pub scope_ref: String,
    pub choice_id: String,
    pub value: DecisionValue,
    pub included: Vec<String>,
    pub exceptions: Vec<DecisionException>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DecisionException {
    Detach {
        work_ref: String,
        value: DecisionValue,
    },
    Value {
        work_ref: String,
        value: DecisionValue,
    },
}

impl DecisionException {
    pub fn value(&self) -> &DecisionValue {
        match self {
            Self::Detach { value, .. } | Self::Value { value, .. } => value,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviseDirection {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub command_id: String,
    pub authority_generation: String,
    pub direction_ref: String,
    pub expected_revision: String,
    pub change: DecisionValue,
    pub scope_ref: String,
}
