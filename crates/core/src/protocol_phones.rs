//! The computer alone sees invitations or changes its list of phones.
use crate::ports::UnixMillis;
use crate::protocol::{ProtocolVersion, not_null, valid_id};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    OpenCode,
    CloseCode,
    Confirm,
    Decline,
    Disconnect,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "operation",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum PhoneRequest {
    GetPhones {
        protocol: ProtocolVersion,
    },
    ControlPhones {
        protocol: ProtocolVersion,
        authority_generation: String,
        control: Control,
        #[serde(default, deserialize_with = "not_null")]
        asking_id: Option<String>,
        #[serde(default, deserialize_with = "not_null")]
        phone_id: Option<String>,
    },
}
impl PhoneRequest {
    pub(crate) fn valid(&self) -> bool {
        let Self::ControlPhones {
            authority_generation,
            control,
            asking_id,
            phone_id,
            ..
        } = self
        else {
            return true;
        };
        valid_id(authority_generation)
            && match (control, asking_id, phone_id) {
                (Control::OpenCode | Control::CloseCode, None, None) => true,
                (Control::Confirm | Control::Decline, Some(id), None)
                | (Control::Disconnect, None, Some(id)) => valid_id(id),
                _ => false,
            }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct PhoneView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<Invitation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asking: Option<Asking>,
    pub devices: Vec<Device>,
    /// Until the phone hears about removal it may still have older copies.
    pub gone: Vec<Removed>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Invitation {
    pub ticket: String,
    pub expires: UnixMillis,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Asking {
    pub asking_id: String,
    pub name: String,
    pub number: String,
    pub expires: UnixMillis,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub phone_id: String,
    pub name: String,
    pub since: UnixMillis,
    pub connected: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    pub phone_id: String,
    pub name: String,
}
