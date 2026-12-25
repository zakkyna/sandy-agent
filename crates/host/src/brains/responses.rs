//! The OpenAI "Responses" format: the talk as a request, the event stream as a
//! step.
use super::http;
use crate::workspace::base64;
use sandy_core::agent::{Call, Entry, Outcome, Step, ToolSpec, Trouble, Usage};
use sandy_core::ports::UnixMillis;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{BufRead, Read};
use std::time::{SystemTime, UNIX_EPOCH};

/// ChatGPT sign-in takes function tools only inside a group. llama-server takes
/// such a group and silently loses the tools, so a program on this computer gets
/// them one by one.
const GROUP: &str = "sandy";

/// The tools as they are sent. None when there are none.
pub fn tools(specs: &[ToolSpec], grouped: bool) -> Option<Value> {
    let flat: Vec<Value> = specs
        .iter()
        .map(|tool| {
            json!({"type":"function","name":tool.name,"description":tool.description,
                   "parameters":tool.parameters,"strict":false})
        })
        .collect();
    match (flat.is_empty(), grouped) {
        (true, _) => None,
        (false, true) => Some(json!([{"type":"namespace","name":GROUP,
            "description":"The tools of Sandy.","tools":flat}])),
        (false, false) => Some(flat.into()),
    }
}

/// The talk as input items.
pub fn input(talk: &[Entry], grouped: bool) -> Vec<Value> {
    let mut items = Vec::new();
    // Calls of the current step that went in with what the maker kept.
    let mut sent: HashSet<String> = HashSet::new();
    for (at, entry) in talk.iter().enumerate() {
        match entry {
            Entry::Person { text, files } => {
                sent.clear();
                let text = with_files(text, "Attached files", files);
                items.push(message("user", "input_text", text));
            }
            Entry::Said { text, files, keep } => {
                sent.clear();
                let kept: Option<Vec<Value>> =
                    keep.as_deref().and_then(|k| serde_json::from_str(k).ok());
                if let Some(kept) = kept {
                    // A call that the talk no longer has would wait for its
                    // outcome for ever, so it stays out.
                    let calls: HashSet<&str> = talk[at + 1..]
                        .iter()
                        .take_while(|e| matches!(e, Entry::Call(_) | Entry::Outcome { .. }))
                        .filter_map(|e| match e {
                            Entry::Call(call) => Some(call.id.as_str()),
                            _ => None,
                        })
                        .collect();
                    for item in kept {
                        if item["type"] == "function_call" {
                            let id = item["call_id"].as_str().unwrap_or_default();
                            if !calls.contains(id) {
                                continue;
                            }
                            sent.insert(id.to_owned());
                        }
                        items.push(item);
                    }
                } else if !text.is_empty() || !files.is_empty() {
                    let text = with_files(text, "Files handed over", files);
                    items.push(message("assistant", "output_text", text));
                }
            }
            Entry::Call(call) => {
                if sent.contains(&call.id) {
                    continue;
                }
                let arguments = match &call.arguments {
                    Value::String(unread) => unread.clone(),
                    other => other.to_string(),
                };
                let mut item = json!({"type":"function_call","call_id":call.id,
                    "name":call.tool,"arguments":arguments});
                if grouped {
                    item["namespace"] = GROUP.into();
                }
                items.push(item);
            }
            Entry::Outcome { call, outcome } => {
                let output = match outcome {
                    Outcome::Refused(words) => words.clone().into(),
                    Outcome::Done { text, pictures, .. } if pictures.is_empty() => {
                        text.clone().into()
                    }
                    Outcome::Done { text, pictures, .. } => {
                        let mut parts = vec![json!({"type":"input_text","text":text})];
                        parts.extend(pictures.iter().map(|picture| {
                            json!({"type":"input_image","image_url":format!(
                                "data:{};base64,{}", picture.media_type, base64(&picture.bytes))})
                        }));
                        Value::from(parts)
                    }
                };
                items.push(json!({"type":"function_call_output","call_id":call,"output":output}));
            }
            Entry::Sandy(text) => {
                sent.clear();
                // The templates of local models refuse a system or developer
                // message that is not the first one.
                let role = if grouped { "developer" } else { "user" };
                items.push(message(role, "input_text", text.clone()));
            }
        }
    }
    items
}

fn message(role: &str, kind: &str, text: String) -> Value {
    json!({"type":"message","role":role,"content":[{"type":kind,"text":text}]})
}

fn with_files(text: &str, label: &str, files: &[String]) -> String {
    if files.is_empty() {
        return text.to_owned();
    }
    format!("{text}\n\n{label}: {}", files.join(", "))
}

/// Why a request came to nothing.
#[derive(Debug)]
pub enum Failure {
    /// The token was not accepted.
    Unauthorized,
    /// The account may not be used by other apps.
    NotEligible,
    /// The model that was asked for is not to be had.
    Model,
    Trouble(Trouble),
}

impl From<Trouble> for Failure {
    fn from(trouble: Trouble) -> Self {
        Self::Trouble(trouble)
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The failure a status or an error object stands for. Only the status and the
/// code go to the log: a message can repeat what the person sent.
pub fn failure(status: Option<u16>, error: &Value, retry_after: Option<u64>) -> Failure {
    let word = |key: &str| error[key].as_str().unwrap_or_default();
    let code = [word("code"), word("type")]
        .into_iter()
        .find(|c| !c.is_empty())
        .unwrap_or_default();
    let logged: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(64)
        .collect();
    eprintln!("brain: request failed, status {status:?}, code {logged}");
    let limit = Failure::Trouble(Trouble::Limit {
        until: retry_after.map(|s| UnixMillis(now_ms().saturating_add(s.saturating_mul(1000)))),
    });
    match (code, status) {
        ("subscription_sharing_user_not_eligible", _) => Failure::NotEligible,
        ("subscription_sharing_usage_limit_exceeded" | "rate_limit_exceeded", _) => limit,
        ("context_length_exceeded" | "exceed_context_size_error", _) | (_, Some(413)) => {
            Trouble::TooLong.into()
        }
        ("model_not_found", _) => Failure::Model,
        ("subscription_sharing_unsupported_capability", _) if word("param") == "model" => {
            Failure::Model
        }
        (_, Some(401)) => Failure::Unauthorized,
        (_, Some(429)) => limit,
        (_, Some(500..)) => Trouble::Offline.into(),
        (
            "server_error"
            | "subscription_sharing_usage_unavailable"
            | "subscription_sharing_user_unavailable",
            _,
        ) => Trouble::Offline.into(),
        _ => Trouble::Broken.into(),
    }
}

/// Reads an answer. It is a step only once `response.completed` has arrived.
pub fn step(response: http::Response) -> Result<Step, Failure> {
    if response.status != 200 {
        let (status, retry) = (response.status, response.retry_after);
        let body = response.json().unwrap_or_default();
        return Err(failure(Some(status), &body["error"], retry));
    }
    const MOST: u64 = 32 << 20;
    let mut reader = response.body.take(MOST);
    let mut items: Vec<Value> = Vec::new();
    let mut data = String::new();
    loop {
        // One event is one line and holds a whole item, or the whole answer.
        let line = match http::line(&mut reader, MOST) {
            Ok(line) => line,
            Err(_) if reader.limit() == 0 => return Err(Trouble::TooLong.into()),
            // Cut off on the way.
            Err(_) if reader.fill_buf().is_ok_and(|rest| !rest.is_empty()) => {
                return Err(Trouble::Broken.into());
            }
            Err(_) => return Err(Trouble::Offline.into()),
        };
        if let Some(rest) = line.strip_prefix("data:") {
            data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
            continue;
        }
        if !line.is_empty() || data.is_empty() {
            continue;
        }
        let mut event: Value = serde_json::from_str(&data).unwrap_or_default();
        data.clear();
        match event["type"].as_str().unwrap_or_default() {
            "response.output_item.done" => items.push(event["item"].take()),
            "response.completed" => {
                let response = &mut event["response"];
                if items.is_empty() {
                    items = response["output"].as_array().cloned().unwrap_or_default();
                }
                let used = Usage {
                    input: response["usage"]["input_tokens"].as_u64().unwrap_or(0),
                    output: response["usage"]["output_tokens"].as_u64().unwrap_or(0),
                };
                return read(items, used);
            }
            "response.failed" => {
                return Err(failure(None, &event["response"]["error"], None));
            }
            "response.incomplete" => return Err(Trouble::Broken.into()),
            "error" => {
                let error = if event["error"].is_object() {
                    &event["error"]
                } else {
                    &event
                };
                return Err(failure(None, error, None));
            }
            _ => {}
        }
    }
}

fn read(items: Vec<Value>, used: Usage) -> Result<Step, Failure> {
    let mut said = Vec::new();
    let mut calls = Vec::new();
    for item in &items {
        match item["type"].as_str() {
            Some("message") => {
                let text: String = item["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|part| part["text"].as_str().or(part["refusal"].as_str()))
                    .collect();
                if !text.is_empty() {
                    said.push(text);
                }
            }
            Some("function_call") => {
                let (Some(id), Some(name)) = (item["call_id"].as_str(), item["name"].as_str())
                else {
                    return Err(Trouble::Broken.into());
                };
                let text = item["arguments"].as_str().unwrap_or_default();
                let arguments = serde_json::from_str::<Value>(text)
                    .ok()
                    .filter(Value::is_object)
                    .unwrap_or_else(|| text.into());
                calls.push(Call {
                    id: id.to_owned(),
                    tool: name.to_owned(),
                    arguments,
                });
            }
            _ => {}
        }
    }
    let say = said.join("\n\n");
    if say.is_empty() && calls.is_empty() {
        return Err(Trouble::Broken.into());
    }
    // With store:false the maker remembers nothing, so the reasoning that led to
    // a call has to go back with it, in the order it came.
    let keep = (!calls.is_empty()).then(|| Value::from(items).to_string());
    Ok(Step {
        say,
        calls,
        keep,
        used,
    })
}
