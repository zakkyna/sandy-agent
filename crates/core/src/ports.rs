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
    /// The channel of the message a piece of work belongs to.
    fn work_channel(&self, work_id: &str) -> Result<Option<String>, Self::Error>;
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

pub trait Cancellation {
    fn cancelled(&self) -> bool;
}
