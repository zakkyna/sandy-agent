use crate::protocol::{ProtocolVersion, valid_id};
use serde::{Deserialize, Serialize};

pub const MAX_INPUT_BYTES: u64 = 20 * 1024 * 1024;

/// Editable words supplied with one copy of a voice note. These are file
/// contents, never permission to use a recognizer or instructions to Sandy.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Transcript {
    pub item_id: String,
    pub version: String,
    pub digest: String,
    pub language: String,
    pub text: String,
}

pub fn voice_note(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        matches!(
            extension.to_ascii_lowercase().as_str(),
            "wav" | "m4a" | "mp3" | "aac" | "caf" | "aif" | "aiff"
        )
    })
}

impl Transcript {
    pub fn matches(&self, item: &str, version: &str, digest: &str, name: &str) -> bool {
        self.item_id == item
            && self.version == version
            && self.digest == digest
            && valid_digest(digest)
            && voice_note(name)
            && matches!(self.language.as_str(), "en" | "id")
            && !self.text.trim().is_empty()
            && self.text.len() <= 16 * 1024
            && !self.text.contains('\0')
    }
}

fn valid_digest(digest: &str) -> bool {
    digest.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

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
            && valid_digest(&self.digest)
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
