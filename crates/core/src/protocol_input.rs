use crate::protocol::{ProtocolVersion, valid_id};
use serde::{Deserialize, Serialize};

pub const MAX_INPUT_BYTES: u64 = 20 * 1024 * 1024;

/// One chunk of an attached file. It has no command id: repeating a chunk is
/// harmless, because the host says where to continue.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PutInput {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub authority_generation: String,
    pub item_id: String,
    pub version: String,
    /// Shown to the person. It is never used as a path.
    pub name: String,
    pub size: u64,
    pub digest: String,
    pub offset: u64,
    pub data: String,
}

impl PutInput {
    pub(crate) fn valid(&self) -> bool {
        [&self.authority_generation, &self.item_id, &self.version]
            .into_iter()
            .all(|id| valid_id(id))
            && (1..=255).contains(&self.name.len())
            && !self.name.chars().any(char::is_control)
            && !self.name.contains(['/', '\\'])
            && self.name != "."
            && self.name != ".."
            && (1..=MAX_INPUT_BYTES).contains(&self.size)
            && self.digest.strip_prefix("sha256:").is_some_and(|hex| {
                hex.len() == 64
                    && hex
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
            && self.offset <= self.size
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TransferState {
    Pending,
    Available,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InputState {
    pub item_id: String,
    pub version: String,
    pub received: u64,
    pub state: TransferState,
}
