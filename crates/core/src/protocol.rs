use crate::protocol_chat::{BrainState, ChatView, ControlBrain, GetChat, ReadFile};
pub use crate::protocol_input::{InputState, PutInput, TransferState};
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::fmt;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProtocolVersion {
    pub major: u64,
    pub minor: u64,
}

pub const PROTOCOL: ProtocolVersion = ProtocolVersion { major: 1, minor: 0 };

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Query(Query),
    PutInput(Box<PutInput>),
    SubmitMessage(Box<SubmitMessage>),
    EditQueued(Box<EditQueued>),
    AnswerDecision(Box<crate::protocol_decisions::AnswerDecision>),
    ReviseDirection(Box<crate::protocol_decisions::ReviseDirection>),
    ControlWork(Box<crate::protocol_control::ControlWork>),
    ControlBrain(Box<ControlBrain>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    GetOverview {
        view_ref: String,
    },
    GetReceipt {
        command_id: String,
    },
    OpenResult {
        result_id: String,
        version: String,
    },
    ReadArtifact {
        result_id: String,
        version: String,
        offset: u64,
        length: u64,
    },
    /// The picture of one page of the file, read like the file itself.
    ReadPage {
        result_id: String,
        version: String,
        page: u64,
        offset: u64,
        length: u64,
    },
    GetChat {
        channel_id: String,
    },
    /// Part of a file Sandy made, or with `page` of that page's picture.
    ReadFile {
        file_id: String,
        page: Option<u64>,
        offset: u64,
        length: u64,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SubmitMessage {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub command_id: String,
    pub authority_generation: String,
    pub channel_id: String,
    pub client_message_id: String,
    pub draft: DraftRef,
    pub parts: Vec<MessagePart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timing: Option<SubmissionTiming>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SubmissionTiming {
    Now,
    QueueNext {
        target_work_id: String,
        target_revision: String,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct EditQueued {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub command_id: String,
    pub authority_generation: String,
    pub queue_entry_id: String,
    pub expected_revision: String,
    pub change: QueueChange,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum QueueChange {
    ReplaceParts { parts: Vec<MessagePart> },
    MoveBefore { queue_entry_id: String },
    MoveToEnd,
    Remove,
    SendNow,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DraftRef {
    pub draft_id: String,
    pub revision: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum MessagePart {
    Text {
        text: String,
        marks: Vec<Mark>,
    },
    Reference {
        target: ReferenceTarget,
        id: String,
        version: String,
    },
    Attachment {
        item_id: String,
        name: String,
        version: String,
        digest: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transfer_state: Option<String>,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceTarget {
    Skill,
    Result,
    Source,
    Project,
    Conversation,
    App,
    Tool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Mark {
    Simple(SimpleMark),
    Link(LinkMark),
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SimpleMark {
    Bold,
    Italic,
    Code,
    CodeBlock,
    Heading,
    Bullet,
    Quote,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LinkMark {
    pub kind: LinkKind,
    pub url: String,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Link,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetReceipt {
    pub protocol: ProtocolVersion,
    pub operation: String,
    pub command_id: String,
}

pub(crate) fn valid_id(s: &str) -> bool {
    (1..=128).contains(&s.len()) && s.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

fn valid_message(r: &SubmitMessage) -> bool {
    let ids = [
        &r.command_id,
        &r.authority_generation,
        &r.channel_id,
        &r.client_message_id,
        &r.draft.draft_id,
        &r.draft.revision,
    ];
    ids.into_iter().all(|id| valid_id(id))
        && r.reply_to.as_deref().is_none_or(valid_id)
        && r.timing.as_ref().is_none_or(|t| match t {
            SubmissionTiming::Now => true,
            SubmissionTiming::QueueNext {
                target_work_id,
                target_revision,
            } => valid_id(target_work_id) && valid_id(target_revision),
        })
        && valid_parts(&r.parts)
}

fn valid_parts(parts: &[MessagePart]) -> bool {
    parts.len() <= 200
        && parts
            .iter()
            .map(|part| match part {
                MessagePart::Text { text, .. } => text.len(),
                _ => 0,
            })
            .sum::<usize>()
            <= 48 * 1024
        && parts.iter().all(|part| match part {
            MessagePart::Attachment {
                item_id,
                version,
                digest,
                ..
            } => [item_id, version, digest]
                .into_iter()
                .all(|id| valid_id(id)),
            MessagePart::Reference { id, version, .. } => valid_id(id) && valid_id(version),
            _ => true,
        })
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RefusalCode {
    InvalidRequest,
    UnsupportedOperation,
    UpgradeRequired,
    Unavailable,
    Conflict,
    Expired,
    StorageUnavailable,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResultStatus {
    Draft,
    Checked,
    Incomplete,
    Historical,
    Unavailable,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Reply {
    Ok {
        protocol: ProtocolVersion,
        view: View,
    },
    #[serde(rename = "ok")]
    Accepted {
        protocol: ProtocolVersion,
        receipt: Receipt,
    },
    #[serde(rename = "ok")]
    Result {
        protocol: ProtocolVersion,
        result: Value,
    },
    #[serde(rename = "ok")]
    Artifact {
        protocol: ProtocolVersion,
        data: String,
    },
    #[serde(rename = "ok")]
    Input {
        protocol: ProtocolVersion,
        input: InputState,
    },
    #[serde(rename = "ok")]
    Chat {
        protocol: ProtocolVersion,
        chat: ChatView,
    },
    #[serde(rename = "ok")]
    Brain {
        protocol: ProtocolVersion,
        brain: BrainState,
    },
    Refused {
        protocol: ProtocolVersion,
        code: RefusalCode,
    },
    #[serde(rename = "refused")]
    Conflict {
        protocol: ProtocolVersion,
        code: RefusalCode,
        difference: Value,
    },
    #[serde(rename = "refused")]
    Started {
        protocol: ProtocolVersion,
        code: RefusalCode,
        started: bool,
        work: Value,
    },
}

impl<'de> Deserialize<'de> for Reply {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "status", rename_all = "snake_case")]
        enum WireReply {
            Ok {
                protocol: ProtocolVersion,
                view: Option<Box<View>>,
                receipt: Option<Box<Receipt>>,
                result: Option<Value>,
                data: Option<String>,
                input: Option<InputState>,
                chat: Option<Box<ChatView>>,
                brain: Option<BrainState>,
            },
            Refused {
                protocol: ProtocolVersion,
                code: RefusalCode,
                #[serde(default)]
                started: bool,
                #[serde(default)]
                work: Option<Value>,
                #[serde(default)]
                difference: Option<Value>,
            },
        }
        match WireReply::deserialize(deserializer)? {
            WireReply::Ok {
                protocol,
                view: Some(view),
                receipt: None,
                result: None,
                data: None,
                input: None,
                chat: None,
                brain: None,
            } => Ok(Self::Ok {
                protocol,
                view: *view,
            }),
            WireReply::Ok {
                protocol,
                view: None,
                receipt: Some(receipt),
                result: None,
                data: None,
                input: None,
                chat: None,
                brain: None,
            } => Ok(Self::Accepted {
                protocol,
                receipt: *receipt,
            }),
            WireReply::Ok {
                protocol,
                view: None,
                receipt: None,
                result: Some(result),
                data: None,
                input: None,
                chat: None,
                brain: None,
            } => {
                let status = result
                    .get("status")
                    .cloned()
                    .ok_or_else(|| de::Error::custom("missing result status"))?;
                let _: ResultStatus = serde_json::from_value(status).map_err(de::Error::custom)?;
                Ok(Self::Result { protocol, result })
            }
            WireReply::Ok {
                protocol,
                view: None,
                receipt: None,
                result: None,
                data: Some(data),
                input: None,
                chat: None,
                brain: None,
            } => Ok(Self::Artifact { protocol, data }),
            WireReply::Ok {
                protocol,
                view: None,
                receipt: None,
                result: None,
                data: None,
                input: Some(input),
                chat: None,
                brain: None,
            } => Ok(Self::Input { protocol, input }),
            WireReply::Ok {
                protocol,
                view: None,
                receipt: None,
                result: None,
                data: None,
                input: None,
                chat: Some(chat),
                brain: None,
            } => Ok(Self::Chat {
                protocol,
                chat: *chat,
            }),
            WireReply::Ok {
                protocol,
                view: None,
                receipt: None,
                result: None,
                data: None,
                input: None,
                chat: None,
                brain: Some(brain),
            } => Ok(Self::Brain { protocol, brain }),
            WireReply::Refused {
                protocol,
                code,
                started: true,
                work: Some(work),
                difference: None,
            } => Ok(Self::Started {
                protocol,
                code,
                started: true,
                work,
            }),
            WireReply::Refused {
                protocol,
                code,
                started: false,
                work: None,
                difference: None,
            } => Ok(Self::Refused { protocol, code }),
            WireReply::Refused {
                protocol,
                code: RefusalCode::Conflict,
                started: false,
                work: None,
                difference: Some(difference),
            } => Ok(Self::Conflict {
                protocol,
                code: RefusalCode::Conflict,
                difference,
            }),
            _ => Err(de::Error::custom("unsupported reply")),
        }
    }
}

impl Reply {
    pub fn refused(code: RefusalCode) -> Self {
        Self::Refused {
            protocol: PROTOCOL,
            code,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub command_id: String,
    pub change: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<MessageRef>,
    pub work: Vec<Value>,
    pub interpretation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<DraftRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<Value>,
}

impl Receipt {
    /// The channel of the stored message. A decision has none: its work may
    /// belong to several channels.
    pub fn channel_id(&self) -> Option<&str> {
        self.message
            .as_ref()
            .map(|message| message.channel_id.as_str())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MessageRef {
    pub message_id: String,
    pub channel_id: String,
    pub client_message_id: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub view_ref: String,
    pub revision: String,
    pub results: Vec<Value>,
    pub questions: Vec<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decisions: Vec<Value>,
    pub work: Vec<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<Value>,
    /// Sandy's answers, one per message at most.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReadArtifactRequest {
    protocol: ProtocolVersion,
    operation: String,
    result_id: String,
    version: String,
    offset: u64,
    length: u64,
    #[serde(default, deserialize_with = "not_null")]
    page: Option<u64>,
}

/// A field that may be left out, but not sent as null.
pub(crate) fn not_null<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u64>, D::Error> {
    u64::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct OpenResultRequest {
    protocol: ProtocolVersion,
    operation: String,
    result_id: String,
    version: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct OverviewRequest {
    protocol: ProtocolVersion,
    operation: String,
    view_ref: String,
}

// Preserve duplicate-key errors at every nesting level before schema validation.
struct UniqueValue(Value);
impl<'de> Deserialize<'de> for UniqueValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct UniqueVisitor;
        impl<'de> Visitor<'de> for UniqueVisitor {
            type Value = UniqueValue;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON value without duplicate keys")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::Bool(v)))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::from(v)))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::from(v)))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::from(v)))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::from(v)))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::from(v)))
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::Null))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(UniqueValue(value)) = seq.next_element()? {
                    values.push(value);
                }
                Ok(UniqueValue(Value::Array(values)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut values = Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if values.contains_key(&key) {
                        return Err(de::Error::custom("duplicate key"));
                    }
                    let UniqueValue(value) = map.next_value()?;
                    values.insert(key, value);
                }
                Ok(UniqueValue(Value::Object(values)))
            }
        }
        deserializer.deserialize_any(UniqueVisitor)
    }
}

pub fn decode_request(bytes: &[u8]) -> Result<Request, RefusalCode> {
    let UniqueValue(value) =
        serde_json::from_slice(bytes).map_err(|_| RefusalCode::InvalidRequest)?;
    let object = value.as_object().ok_or(RefusalCode::InvalidRequest)?;
    let version: ProtocolVersion = serde_json::from_value(
        object
            .get("protocol")
            .cloned()
            .ok_or(RefusalCode::InvalidRequest)?,
    )
    .map_err(|_| RefusalCode::InvalidRequest)?;
    let operation = object
        .get("operation")
        .and_then(Value::as_str)
        .ok_or(RefusalCode::InvalidRequest)?;
    if version.major != PROTOCOL.major {
        return Err(RefusalCode::UpgradeRequired);
    }
    match operation {
        "PutInput" => {
            let request: PutInput =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !request.valid() {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::PutInput(Box::new(request)))
        }
        "ControlWork" => {
            let request: crate::protocol_control::ControlWork =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if ![
                &request.command_id,
                &request.authority_generation,
                &request.work_id,
                &request.expected_revision,
            ]
            .into_iter()
            .all(|id| valid_id(id))
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlWork(Box::new(request)))
        }
        "GetChat" => {
            let request: GetChat =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.channel_id) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::Query(Query::GetChat {
                channel_id: request.channel_id,
            }))
        }
        "ReadFile" => {
            let request: ReadFile =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.file_id) || request.length > 32768 || request.page == Some(0) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::Query(Query::ReadFile {
                file_id: request.file_id,
                page: request.page,
                offset: request.offset,
                length: request.length,
            }))
        }
        "ControlBrain" => {
            let request: ControlBrain =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.authority_generation) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlBrain(Box::new(request)))
        }
        "GetOverview" => {
            let request: OverviewRequest =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            let _ = (request.protocol, request.operation);
            Ok(Request::Query(Query::GetOverview {
                view_ref: request.view_ref,
            }))
        }
        "ReadArtifact" => {
            let request: ReadArtifactRequest =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            let _ = (request.protocol, request.operation);
            if !valid_id(&request.result_id)
                || !valid_id(&request.version)
                || request.length > 32768
                || request.page == Some(0)
            {
                return Err(RefusalCode::InvalidRequest);
            }
            let ReadArtifactRequest {
                result_id,
                version,
                offset,
                length,
                page,
                ..
            } = request;
            Ok(Request::Query(match page {
                None => Query::ReadArtifact {
                    result_id,
                    version,
                    offset,
                    length,
                },
                Some(page) => Query::ReadPage {
                    result_id,
                    version,
                    page,
                    offset,
                    length,
                },
            }))
        }
        "OpenResult" => {
            let request: OpenResultRequest =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            let _ = (request.protocol, request.operation);
            if !valid_id(&request.result_id) || !valid_id(&request.version) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::Query(Query::OpenResult {
                result_id: request.result_id,
                version: request.version,
            }))
        }
        "GetReceipt" => {
            let request: GetReceipt =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            let _ = (request.protocol, request.operation);
            if !valid_id(&request.command_id) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::Query(Query::GetReceipt {
                command_id: request.command_id,
            }))
        }
        "EditQueued" => {
            let request: EditQueued =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if ![
                &request.command_id,
                &request.authority_generation,
                &request.queue_entry_id,
                &request.expected_revision,
            ]
            .into_iter()
            .all(|id| valid_id(id))
            {
                return Err(RefusalCode::InvalidRequest);
            }
            match &request.change {
                QueueChange::MoveBefore { queue_entry_id } if !valid_id(queue_entry_id) => {
                    return Err(RefusalCode::InvalidRequest);
                }
                QueueChange::ReplaceParts { parts } if !valid_parts(parts) => {
                    return Err(RefusalCode::InvalidRequest);
                }
                _ => {}
            }
            Ok(Request::EditQueued(Box::new(request)))
        }
        "AnswerDecision" => {
            let request: crate::protocol_decisions::AnswerDecision =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if ![
                &request.command_id,
                &request.authority_generation,
                &request.decision_id,
                &request.expected_revision,
                &request.scope_ref,
                &request.choice_id,
            ]
            .into_iter()
            .all(|id| valid_id(id))
                || !request.value.valid()
                || !request.included.iter().all(|id| valid_id(id))
                || !request.exceptions.iter().all(|exception| {
                    let id = match exception {
                        crate::protocol_decisions::DecisionException::Detach {
                            work_ref, ..
                        }
                        | crate::protocol_decisions::DecisionException::Value {
                            work_ref, ..
                        } => work_ref,
                    };
                    valid_id(id) && exception.value().valid()
                })
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::AnswerDecision(Box::new(request)))
        }
        "ReviseDirection" => {
            let request: crate::protocol_decisions::ReviseDirection =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if ![
                &request.command_id,
                &request.authority_generation,
                &request.direction_ref,
                &request.expected_revision,
                &request.scope_ref,
            ]
            .into_iter()
            .all(|id| valid_id(id))
                || !request.change.valid()
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ReviseDirection(Box::new(request)))
        }
        "SubmitMessage" => {
            let request: SubmitMessage =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_message(&request) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::SubmitMessage(Box::new(request)))
        }
        _ => Err(RefusalCode::UnsupportedOperation),
    }
}
