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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    GetOverview { view_ref: String },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RefusalCode {
    InvalidRequest,
    UnsupportedOperation,
    UpgradeRequired,
    Unavailable,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Reply {
    Ok {
        protocol: ProtocolVersion,
        view: View,
    },
    Refused {
        protocol: ProtocolVersion,
        code: RefusalCode,
    },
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
pub struct View {
    pub view_ref: String,
    pub revision: String,
    pub results: Vec<Value>,
    pub questions: Vec<Value>,
    pub work: Vec<Value>,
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
    if operation != "GetOverview" {
        return Err(RefusalCode::UnsupportedOperation);
    }
    let request: OverviewRequest =
        serde_json::from_value(value).map_err(|_| RefusalCode::InvalidRequest)?;
    let _ = (request.protocol, request.operation);
    Ok(Request::Query(Query::GetOverview {
        view_ref: request.view_ref,
    }))
}
