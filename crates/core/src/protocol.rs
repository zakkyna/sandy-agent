use crate::protocol_chat::{
    BrainControl, BrainMaker, BrainView, ChatView, ControlBrain, ControlReview, Find, Found,
    GetChat, ReadFile, ReviewControl,
};
pub use crate::protocol_input::{
    InputState, MAX_INPUT_BYTES, PutInput, Transcript, TransferState, voice_note,
};
use crate::protocol_phones::{PhoneRequest, PhoneView};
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
    Phones(Box<PhoneRequest>),
    PutInput(Box<PutInput>),
    SubmitMessage(Box<SubmitMessage>),
    ControlWork(Box<crate::protocol_control::ControlWork>),
    AnswerQuestion(Box<crate::protocol_control::AnswerQuestion>),
    ReviseSend(Box<crate::protocol_control::ReviseSend>),
    RemoveTool(Box<crate::protocol_control::RemoveTool>),
    ControlSearch(Box<crate::protocol_control::ControlSearch>),
    ControlSchedule(Box<crate::protocol_control::ControlSchedule>),
    ControlWay(Box<crate::protocol_control::ControlWay>),
    ControlMemory(Box<crate::protocol_control::ControlMemory>),
    ControlSkills(Box<crate::protocol_control::ControlSkills>),
    ControlServices(Box<crate::protocol_control::ControlServices>),
    ControlProject(Box<crate::protocol_control::ControlProject>),
    ForgetRequest(Box<crate::protocol_control::ForgetRequest>),
    ControlBrain(Box<ControlBrain>),
    ControlReview(Box<ControlReview>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    GetReceipt {
        command_id: String,
    },
    GetChat {
        channel_id: String,
    },
    /// Earlier requests with these words, those before the one named `before`.
    Find {
        channel_id: String,
        words: String,
        before: Option<String>,
    },
    /// Part of a file Sandy made, or with `page` of that page's picture. With
    /// `version` it is a file that the person gave.
    ReadFile {
        file_id: String,
        version: Option<String>,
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
    /// For this message alone. Missing means careful.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace: Option<Pace>,
    /// For this message alone: look into it thoroughly on the internet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub research: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewChoice>,
    /// Consent to send this exact text to the free guest route, once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<GuestGrant>,
}

/// The pinned offer of the free guest route. A grant adds a colon and 32 lower-case hex characters.
pub const GUEST_OFFER: &str = "kilo-free-text-v1";

/// The most bytes of text a guest request may carry.
pub const MAX_GUEST_BYTES: usize = 12000;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GuestGrant {
    pub offer: String,
    pub digest: String,
}

impl SubmitMessage {
    /// The text a guest request may send, when the message has the allowed shape.
    /// The grant itself is not checked here.
    pub fn guest_text(&self) -> Option<&str> {
        let [MessagePart::Text { text, marks }] = self.parts.as_slice() else {
            return None;
        };
        (self.channel_id == "general"
            && marks.is_empty()
            && !text.trim().is_empty()
            && text.len() <= MAX_GUEST_BYTES
            && self.review.is_none()
            && self.intent.is_none()
            && self.research != Some(true)
            && self.reply_to.is_none()
            && self.output_language.is_none())
        .then_some(text.as_str())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReviewChoice {
    Single {},
    Once { seen: String },
}

/// How the person wants a request done.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    /// The quick models first.
    Quick,
    #[default]
    Careful,
}

impl Pace {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Quick => "quick",
            Self::Careful => "careful",
        }
    }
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transcript: Option<Box<Transcript>>,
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

fn twice<T: PartialEq>(named: &[T]) -> bool {
    let mut each = named.iter().enumerate();
    each.any(|(at, one)| named[..at].contains(one))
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
        && !matches!(&r.review, Some(ReviewChoice::Once { seen }) if !valid_id(seen))
        && r.reply_to.as_deref().is_none_or(valid_id)
        && valid_parts(&r.parts)
        && r.guest.as_ref().is_none_or(|grant| valid_guest(r, grant))
}

fn lower_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn valid_guest(r: &SubmitMessage, grant: &GuestGrant) -> bool {
    grant
        .offer
        .strip_prefix(GUEST_OFFER)
        .and_then(|rest| rest.strip_prefix(':'))
        .is_some_and(|id| lower_hex(id, 32))
        && grant
            .digest
            .strip_prefix("sha256:")
            .is_some_and(|hex| lower_hex(hex, 64))
        && r.guest_text().is_some()
}

fn valid_parts(parts: &[MessagePart]) -> bool {
    parts.len() <= 200
        && parts
            .iter()
            .map(|part| match part {
                MessagePart::Text { text, .. } => text.len(),
                MessagePart::Attachment { transcript: Some(note), .. } => note.text.len(),
                _ => 0,
            })
            .sum::<usize>()
            <= 48 * 1024
        && parts.iter().all(|part| match part {
            MessagePart::Attachment {
                item_id,
                version,
                digest,
                name,
                transcript,
                ..
            } => [item_id, version, digest]
                .into_iter()
                .all(|id| valid_id(id))
                && transcript.as_ref().is_none_or(|note| {
                    note.matches(item_id, version, digest, name)
                    // A shared path cannot have two different transcripts.
                    && parts.iter().filter(|other| matches!(other, MessagePart::Attachment { name: n, digest: d, .. }
                            if n == name && d == digest)).count() == 1
                }),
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

// One is made and sent at a time.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Reply {
    #[serde(rename = "ok")]
    Accepted {
        protocol: ProtocolVersion,
        receipt: Receipt,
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
        brain: BrainView,
    },
    #[serde(rename = "ok")]
    Found {
        protocol: ProtocolVersion,
        found: Found,
    },
    #[serde(rename = "ok")]
    Skills {
        protocol: ProtocolVersion,
        skills: Vec<crate::protocol_chat::SkillView>,
        plugins: Vec<crate::protocol_chat::PluginView>,
    },
    Services {
        protocol: ProtocolVersion,
        services: Vec<crate::protocol_chat::ServiceView>,
    },
    /// The projects after what was asked, and why it was not done.
    #[serde(rename = "ok")]
    Projects {
        protocol: ProtocolVersion,
        projects: Vec<crate::protocol_chat::ProjectView>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<crate::protocol_chat::ProjectProblem>,
    },
    #[serde(rename = "ok")]
    Phones {
        protocol: ProtocolVersion,
        phones: PhoneView,
    },
    Refused {
        protocol: ProtocolVersion,
        code: RefusalCode,
    },
}

impl<'de> Deserialize<'de> for Reply {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "status", rename_all = "snake_case")]
        enum WireReply {
            Ok {
                protocol: ProtocolVersion,
                receipt: Option<Box<Receipt>>,
                data: Option<String>,
                input: Option<InputState>,
                chat: Option<Box<ChatView>>,
                brain: Option<Box<BrainView>>,
                found: Option<Found>,
                phones: Option<Box<PhoneView>>,
            },
            Refused {
                protocol: ProtocolVersion,
                code: RefusalCode,
            },
        }
        match WireReply::deserialize(deserializer)? {
            WireReply::Ok {
                protocol,
                receipt: Some(receipt),
                data: None,
                input: None,
                chat: None,
                brain: None,
                found: None,
                phones: None,
            } => Ok(Self::Accepted {
                protocol,
                receipt: *receipt,
            }),
            WireReply::Ok {
                protocol,
                receipt: None,
                data: Some(data),
                input: None,
                chat: None,
                brain: None,
                found: None,
                phones: None,
            } => Ok(Self::Artifact { protocol, data }),
            WireReply::Ok {
                protocol,
                receipt: None,
                data: None,
                input: Some(input),
                chat: None,
                brain: None,
                found: None,
                phones: None,
            } => Ok(Self::Input { protocol, input }),
            WireReply::Ok {
                protocol,
                receipt: None,
                data: None,
                input: None,
                chat: Some(chat),
                brain: None,
                found: None,
                phones: None,
            } => Ok(Self::Chat {
                protocol,
                chat: *chat,
            }),
            WireReply::Ok {
                protocol,
                receipt: None,
                data: None,
                input: None,
                chat: None,
                brain: Some(brain),
                found: None,
                phones: None,
            } => Ok(Self::Brain {
                protocol,
                brain: *brain,
            }),
            WireReply::Ok {
                protocol,
                receipt: None,
                data: None,
                input: None,
                chat: None,
                brain: None,
                found: Some(found),
                phones: None,
            } => Ok(Self::Found { protocol, found }),
            WireReply::Ok {
                protocol,
                receipt: None,
                data: None,
                input: None,
                chat: None,
                brain: None,
                found: None,
                phones: Some(phones),
            } => Ok(Self::Phones {
                protocol,
                phones: *phones,
            }),
            WireReply::Refused { protocol, code } => Ok(Self::Refused { protocol, code }),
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
}

impl Receipt {
    /// The channel of the stored message. A receipt for a control has none.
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

/// A field that may be left out, but not sent as null.
pub(crate) fn not_null<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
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
        "GetPhones" | "ControlPhones" => {
            let request: PhoneRequest =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !request.valid() {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::Phones(Box::new(request)))
        }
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
        "AnswerQuestion" => {
            let request: crate::protocol_control::AnswerQuestion =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if ![
                &request.command_id,
                &request.authority_generation,
                &request.question_id,
                &request.expected_revision,
            ]
            .into_iter()
            .all(|id| valid_id(id))
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::AnswerQuestion(Box::new(request)))
        }
        "ReviseSend" => {
            let request: crate::protocol_control::ReviseSend =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if ![
                &request.command_id,
                &request.authority_generation,
                &request.question_id,
                &request.expected_revision,
            ]
            .into_iter()
            .all(|id| valid_id(id))
                || !crate::policy::simulation::readable(&request.text)
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ReviseSend(Box::new(request)))
        }
        "RemoveTool" => {
            let r: crate::protocol_control::RemoveTool =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if ![&r.command_id, &r.authority_generation, &r.question_id]
                .into_iter()
                .all(|s| valid_id(s))
                || !crate::policy::capability::tool_id(&r.tool_id)
                || !crate::policy::capability::digest(&r.digest)
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::RemoveTool(Box::new(r)))
        }
        "ForgetRequest" => {
            let request: crate::protocol_control::ForgetRequest =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if ![
                &request.authority_generation,
                &request.channel_id,
                &request.message_id,
            ]
            .into_iter()
            .all(|id| valid_id(id))
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ForgetRequest(Box::new(request)))
        }
        "ControlSchedule" => {
            let request: crate::protocol_control::ControlSchedule =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.authority_generation) || !valid_id(&request.schedule_id) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlSchedule(Box::new(request)))
        }
        "ControlWay" => {
            let request: crate::protocol_control::ControlWay =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.authority_generation) || !valid_id(&request.way_id) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlWay(Box::new(request)))
        }
        "ControlMemory" => {
            let request: crate::protocol_control::ControlMemory =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.authority_generation) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlMemory(Box::new(request)))
        }
        "ControlSkills" => {
            let request: crate::protocol_control::ControlSkills =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.authority_generation) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlSkills(Box::new(request)))
        }
        "ControlServices" => {
            let request: crate::protocol_control::ControlServices =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.authority_generation)
                || request.control.is_some() != request.address.is_some()
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlServices(Box::new(request)))
        }
        "ControlProject" => {
            use crate::protocol_control::{ControlProject, ProjectControl};
            let request: ControlProject =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            let adds = request.control == ProjectControl::Add;
            let named = request.folder.is_some();
            if !valid_id(&request.authority_generation)
                || request
                    .project_id
                    .as_deref()
                    .is_some_and(|id| !valid_id(id))
                || request.project_id.is_none() != adds
                || adds && !named
                || named && !adds && request.control != ProjectControl::Accept
                || request
                    .folder
                    .as_deref()
                    .is_some_and(|path| !path.starts_with('/') || path.len() > 4096)
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlProject(Box::new(request)))
        }
        "ControlSearch" => {
            let request: crate::protocol_control::ControlSearch =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.authority_generation) {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlSearch(Box::new(request)))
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
        "Find" => {
            let request: Find =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.channel_id)
                || request.words.len() > 256
                || request.words.split_whitespace().count() > 16
                || request.before.as_deref().is_some_and(|id| !valid_id(id))
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::Query(Query::Find {
                channel_id: request.channel_id,
                words: request.words,
                before: request.before,
            }))
        }
        "ReadFile" => {
            let request: ReadFile =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            if !valid_id(&request.file_id)
                || request.version.as_deref().is_some_and(|id| !valid_id(id))
                || request.length > 32768
                || request.page == Some(0)
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::Query(Query::ReadFile {
                file_id: request.file_id,
                version: request.version,
                page: request.page,
                offset: request.offset,
                length: request.length,
            }))
        }
        "ControlBrain" => {
            let request: ControlBrain =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            let named = matches!(
                request.with,
                Some(BrainMaker::Chatgpt | BrainMaker::Openrouter)
            );
            let one = matches!(
                request.control,
                BrainControl::OpenSignIn | BrainControl::Install
            );
            if !valid_id(&request.authority_generation)
                || named != (request.control == BrainControl::SignIn)
                || (!named && request.with.is_some())
                || request.assistants.is_some() != (one || request.control == BrainControl::Choose)
                || (one && request.assistants.as_ref().map(Vec::len) != Some(1))
                || request.assistants.as_deref().is_some_and(twice)
                || request.roles.is_some() != (request.control == BrainControl::Roles)
                || request.roles.as_ref().is_some_and(|roles| {
                    let named: Vec<_> = roles.iter().map(|of| of.role).collect();
                    twice(&named) || roles.iter().any(|of| twice(&of.order))
                })
            {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlBrain(Box::new(request)))
        }
        "ControlReview" => {
            let request: ControlReview =
                serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
            let valid_way = match request.control {
                ReviewControl::SignIn => matches!(
                    request.with,
                    Some(BrainMaker::Chatgpt | BrainMaker::Openrouter)
                ),
                _ => request.with.is_none(),
            };
            if !valid_id(&request.authority_generation) || !valid_id(&request.seen) || !valid_way {
                return Err(RefusalCode::InvalidRequest);
            }
            Ok(Request::ControlReview(Box::new(request)))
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
        "SubmitMessage" => {
            if object.get("review").is_some_and(Value::is_null)
                || object.get("guest").is_some_and(Value::is_null)
            {
                return Err(RefusalCode::InvalidRequest);
            }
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
