//! The only send Sandy can propose is a free simulation to made-up addresses.
use super::address::invisible;
use serde::{Deserialize, Serialize};

pub const ACCOUNT: &str = "sandy@example.invalid";
pub const VALID_MS: u64 = 15 * 60 * 1000;

pub fn readable(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= 8000
        && text
            .chars()
            .all(|c| matches!(c, '\n' | '\t') || !invisible(c))
}

/// A short list of distinct, plainly written, fictional destinations.
pub fn recipients(names: &[String]) -> bool {
    (1..=20).contains(&names.len())
        && names.iter().enumerate().all(|(i, name)| {
            !names[..i]
                .iter()
                .any(|earlier| earlier.eq_ignore_ascii_case(name))
                && name
                    .to_ascii_lowercase()
                    .strip_suffix("@example.invalid")
                    .is_some_and(|who| {
                        (1..=64).contains(&who.len())
                            && who.as_bytes()[0].is_ascii_alphanumeric()
                            && who.bytes().all(|c| {
                                c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'+' | b'.')
                            })
                    })
        })
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Attachment {
    pub name: String,
    pub size: u64,
    pub digest: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preview {
    pub account: String,
    pub recipients: Vec<String>,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub cost: u64,
    pub expires_at: u64,
    pub may_have_sent: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Simulation {
    Send(Preview),
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Accepted,
    Declined,
    Canceled,
    Uncertain,
}

/// The simulator reports what it observed. Only the exact attempt and
/// approved envelope can establish acceptance.
pub enum Observation {
    NotHandedOver,
    Receipt { attempt: String, digest: String },
    Missing,
}

impl Observation {
    pub fn status(&self, id: &str, approved: &str) -> Status {
        match self {
            Self::NotHandedOver => Status::Canceled,
            Self::Receipt { attempt, digest } if attempt == id && digest == approved => {
                Status::Accepted
            }
            _ => Status::Uncertain,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SimulatedSend {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    pub question_id: String,
    pub at: u64,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<Preview>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fault U04: a missing, stale or wrong receipt is never proof.
    #[test]
    fn only_a_receipt_for_this_attempt_and_content_counts() {
        let receipt = Observation::Receipt {
            attempt: "q2".into(),
            digest: "approved".into(),
        };
        assert_eq!(receipt.status("q2", "approved"), Status::Accepted);
        assert_eq!(receipt.status("q1", "approved"), Status::Uncertain);
        assert_eq!(receipt.status("q2", "changed"), Status::Uncertain);
        assert_eq!(
            Observation::Missing.status("q2", "approved"),
            Status::Uncertain
        );
        assert_eq!(
            Observation::NotHandedOver.status("q2", "approved"),
            Status::Canceled
        );
    }
}
