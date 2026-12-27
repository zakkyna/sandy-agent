//! A private capability is described by the reviewed package, never by the
//! model's choice of a tool name. A setup has no authority over later inputs.
use super::address::invisible;
use serde::{Deserialize, Serialize};

pub const LIFETIME: u64 = 15 * 60 * 1000;
pub const MAX_PACKAGE: u64 = 4 * 1024 * 1024;
pub const MAX_DATA: usize = 8 * 1024 * 1024;

pub fn tool_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn digest(value: &str) -> bool {
    value.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

pub fn label(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 240 && !text.chars().any(invisible)
}

fn types(list: &[String]) -> bool {
    (1..=16).contains(&list.len())
        && list.iter().all(|mime| {
            mime.split_once('/').is_some_and(|(major, minor)| {
                [major, minor].into_iter().all(|word| {
                    (1..=100).contains(&word.len())
                        && word.bytes().all(|b| {
                            b.is_ascii_lowercase()
                                || b.is_ascii_digit()
                                || matches!(b, b'.' | b'-' | b'+')
                        })
                })
            })
        })
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub tool_id: String,
    pub name: String,
    pub publisher: String,
    /// Internal source reference with the exact tool and pinned version.
    pub source: String,
    pub license: String,
    pub version: String,
    pub digest: String,
    pub size: u64,
    pub cost: u64,
    pub purpose: String,
    pub computer: String,
    pub access: String,
    pub network: bool,
    pub accepts: Vec<String>,
    pub produces: Vec<String>,
}

impl Package {
    pub fn eligible(&self) -> bool {
        tool_id(&self.tool_id)
            && [&self.name, &self.publisher, &self.license, &self.purpose]
                .into_iter()
                .all(|s| label(s))
            && self.version.split('.').count() == 3
            && self
                .version
                .split('.')
                .all(|v| (1..=9).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()))
            && self
                .source
                .split_once(':')
                .is_some_and(|(registry, pinned)| {
                    tool_id(registry) && pinned == format!("{}@{}", self.tool_id, self.version)
                })
            && digest(&self.digest)
            && (1..=MAX_PACKAGE).contains(&self.size)
            && self.cost == 0
            && !self.network
            && self.computer == "local"
            && self.access == "selected_files"
            && types(&self.accepts)
            && types(&self.produces)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Selected {
    pub name: String,
    pub media_type: String,
    pub size: u64,
    pub digest: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    #[serde(flatten)]
    pub package: Package,
    pub files: Vec<Selected>,
    pub output: String,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolQuestion {
    Install(Preview),
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ready,
    Declined,
    Canceled,
    Unavailable,
    Uncertain,
    Removed,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ToolSetup {
    pub message_id: String,
    pub question_id: String,
    pub tool_id: String,
    pub name: String,
    pub version: String,
    pub digest: String,
    pub status: Status,
}
