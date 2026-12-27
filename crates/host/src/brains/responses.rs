//! The OpenAI "Responses" format: the talk as a request, the event stream as a
//! step.
use super::{http, mend};
use crate::workspace::base64;
use sandy_core::agent::{Call, Entry, Outcome, Step, ToolSpec, Trouble, Usage};
use sandy_core::ports::UnixMillis;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::Read;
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

/// Who the talk is written for.
#[derive(Clone, Copy)]
pub enum Way<'a> {
    Chatgpt,
    /// A program on this computer. The templates of its models refuse a system
    /// or developer message that is not the first one.
    Local,
    /// A free model. Everything said before needs an id and a state, and only
    /// the model that reasoned can read its reasoning again. With `apart` the
    /// pictures of an outcome go after it, as the person's.
    Openrouter {
        model: &'a str,
        apart: bool,
    },
}

/// What a step keeps to be sent back, when `way` made it.
fn kept(keep: &str, way: Way) -> Option<Vec<Value>> {
    let value: Value = serde_json::from_str(keep).ok()?;
    match way {
        Way::Openrouter { model, .. } => (value["model"] == model)
            .then(|| value["items"].as_array().cloned())
            .flatten(),
        _ => value.as_array().cloned(),
    }
}

/// The talk as input items.
pub fn input(talk: &[Entry], way: Way) -> Vec<Value> {
    let grouped = matches!(way, Way::Chatgpt);
    let apart = matches!(way, Way::Openrouter { apart: true, .. });
    // Who Sandy speaks as.
    let sandy = if grouped { "developer" } else { "user" };
    let mut items = Vec::new();
    // Pictures that wait until every outcome of their step has been sent.
    let mut held: Vec<Value> = Vec::new();
    // Calls of the current step that went in with what the maker kept.
    let mut sent: HashSet<String> = HashSet::new();
    for (at, entry) in talk.iter().enumerate() {
        if !matches!(entry, Entry::Call(_) | Entry::Outcome { .. }) {
            show(&mut items, &mut held);
        }
        match entry {
            Entry::Person { text, files } => {
                sent.clear();
                let text = with_files(text, files);
                items.push(message("user", "input_text", text));
            }
            Entry::Said { text, files, keep } => {
                sent.clear();
                if let Some(kept) = keep.as_deref().and_then(|keep| kept(keep, way)) {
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
                } else if !text.is_empty() {
                    items.push(message("assistant", "output_text", text.clone()));
                }
                // A note of the program's, never words of the assistant: it
                // would copy them into its answers.
                if !files.is_empty() {
                    let note = format!(
                        "A note from Sandy, not part of any answer: the files handed over with the answer above are {}",
                        files.join(", ")
                    );
                    items.push(message(sandy, "input_text", note));
                }
            }
            Entry::Call(call) => {
                if sent.contains(&call.id) {
                    continue;
                }
                // Arguments that could not be read are kept as their text,
                // which a server could refuse.
                let arguments = match &call.arguments {
                    Value::String(_) => "{}".to_owned(),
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
                        // The name right before each picture, so that no model
                        // takes one for another.
                        let shown = pictures.iter().flat_map(|picture| {
                            let mut part = json!({"type":"input_image","image_url":format!(
                                "data:{};base64,{}", picture.media_type, base64(&picture.bytes))});
                            if matches!(way, Way::Openrouter { .. }) {
                                part["detail"] = "auto".into();
                            }
                            // One stored before pictures had names has none.
                            let name = (!picture.name.is_empty()).then(|| {
                                let name = format!("Picture: {}", picture.name);
                                json!({"type":"input_text","text":name})
                            });
                            name.into_iter().chain([part])
                        });
                        if apart {
                            held.extend(shown);
                            text.clone().into()
                        } else {
                            let mut parts = vec![json!({"type":"input_text","text":text})];
                            parts.extend(shown);
                            Value::from(parts)
                        }
                    }
                };
                items.push(json!({"type":"function_call_output","call_id":call,"output":output}));
            }
            Entry::Sandy(text) => {
                sent.clear();
                items.push(message(sandy, "input_text", text.clone()));
            }
        }
    }
    show(&mut items, &mut held);
    if matches!(way, Way::Openrouter { .. }) {
        for (at, item) in items.iter_mut().enumerate() {
            let said = item["role"] == "assistant" || item["type"] == "function_call";
            if said {
                if item["id"].is_null() {
                    item["id"] = format!("sandy_{at}").into();
                }
                item["status"] = "completed".into();
            }
        }
    }
    items
}

fn show(items: &mut Vec<Value>, held: &mut Vec<Value>) {
    if held.is_empty() {
        return;
    }
    let mut content =
        vec![json!({"type":"input_text","text":"The pictures of the tool results above."})];
    content.append(held);
    items.push(json!({"type":"message","role":"user","content":content}));
}

fn message(role: &str, kind: &str, text: String) -> Value {
    json!({"type":"message","role":role,"content":[{"type":kind,"text":text}]})
}

fn with_files(text: &str, files: &[String]) -> String {
    if files.is_empty() {
        return text.to_owned();
    }
    format!("{text}\n\nAttached files: {}", files.join(", "))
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
pub fn failure(status: Option<u16>, error: &Value, retry_after: Option<u64>, now: u64) -> Failure {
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
        until: retry_after.map(|s| UnixMillis(now.saturating_add(s.saturating_mul(1000)))),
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
        (_, Some(500..)) => Trouble::Failed.into(),
        (
            "server_error"
            | "subscription_sharing_usage_unavailable"
            | "subscription_sharing_user_unavailable",
            _,
        ) => Trouble::Failed.into(),
        _ => Trouble::Broken.into(),
    }
}

/// How an answer ended.
pub enum End {
    /// The items and the closing `response` object.
    Done(Vec<Value>, Value),
    /// The status was not 200; this is its body.
    Refused(Value),
    /// The stream itself said that it failed.
    Failed(Value),
    Lost(Trouble),
}

/// Who is given the words of a reply as they arrive, as
/// [`sandy_core::agent::Brain::next_at`] says it.
pub type Words<'a> = &'a dyn Fn(Option<&str>);

/// Reads an answer. It is whole only once one of the events named in `ends` has
/// arrived. `heard` is called for every event that brings something of the
/// answer, and `words` gets what is written to the person. What is thought, and
/// what is called, is none of it.
pub fn answer(response: http::Response, ends: &[&str], heard: &dyn Fn(), words: Words) -> End {
    if response.status != 200 {
        return End::Refused(response.json().unwrap_or_default());
    }
    const MOST: u64 = 32 << 20;
    let mut reader = response.body.take(MOST);
    let mut items: Vec<Value> = Vec::new();
    let mut data = String::new();
    // Whether the reply asks for a tool, whether what is written now is only
    // said on the way, and the item that words last came of.
    let (mut calls, mut aside, mut last) = (false, false, None);
    loop {
        // One event is one line and holds a whole item, or the whole answer.
        let line = match http::line(&mut reader, MOST) {
            Ok(line) => line,
            Err(_) if reader.limit() == 0 => return End::Lost(Trouble::TooLong),
            // Cut off on the way.
            Err(_) => return End::Lost(Trouble::Failed),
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
        let kind = event["type"].as_str().unwrap_or_default();
        // These only say that the request was taken.
        if !matches!(
            kind,
            "" | "response.created" | "response.in_progress" | "response.queued"
        ) {
            heard();
        }
        let item = &event["item"];
        if !calls && item["type"] == "function_call" {
            calls = true;
            words(None);
        }
        match kind {
            "response.output_item.added" => aside = item["phase"] == "commentary",
            "response.output_text.delta" if !calls && !aside => {
                let item = event["output_index"].as_u64();
                // As the items of the whole reply are put together.
                if last.is_some_and(|last| last != item) {
                    words(Some("\n\n"));
                }
                last = Some(item);
                words(event["delta"].as_str());
            }
            "response.output_item.done" => items.push(event["item"].take()),
            kind if ends.contains(&kind) => {
                let response = event["response"].take();
                if items.is_empty() {
                    items = response["output"].as_array().cloned().unwrap_or_default();
                }
                return End::Done(items, response);
            }
            "response.failed" => return End::Failed(event["response"].take()),
            "response.incomplete" => {
                let mut response = event["response"].take();
                // Also what broke off, which no event of its own has closed.
                if let Some(all) = response["output"].as_array().filter(|a| !a.is_empty()) {
                    items = all.clone();
                }
                response["status"] = "incomplete".into();
                return End::Done(items, response);
            }
            "error" => return End::Failed(event),
            _ => {}
        }
    }
}

/// The answer of ChatGPT, or of a program on this computer.
pub fn step(
    response: http::Response,
    tools: &[ToolSpec],
    words: Words,
    now: u64,
) -> Result<Step, Failure> {
    let (status, retry) = (response.status, response.retry_after);
    match answer(response, &["response.completed"], &|| {}, words) {
        End::Done(items, response) => whole(items, &response, tools),
        End::Refused(body) => Err(failure(Some(status), &body["error"], retry, now)),
        End::Failed(event) => {
            let error = if event["error"].is_object() {
                &event["error"]
            } else {
                &event
            };
            Err(failure(None, error, retry, now))
        }
        End::Lost(trouble) => Err(trouble.into()),
    }
}

/// The step of an answer that came to its end, whole or not. One that a content
/// filter cut off is a refusal.
pub fn whole(items: Vec<Value>, response: &Value, tools: &[ToolSpec]) -> Result<Step, Failure> {
    let cut = response["status"] == "incomplete";
    if cut && response["incomplete_details"]["reason"] == "content_filter" {
        return Err(Trouble::Blocked.into());
    }
    read(items, usage(response), cut, tools)
}

pub fn usage(response: &Value) -> Usage {
    Usage {
        input: response["usage"]["input_tokens"].as_u64().unwrap_or(0),
        output: response["usage"]["output_tokens"].as_u64().unwrap_or(0),
    }
}

/// The step that the items of an answer stand for. Of a `cut` one the words
/// count, and its calls only as far as they can be told apart: none runs. A
/// call with a small mistake is mended in the items too, so that the mended one
/// goes back.
fn read(
    mut items: Vec<Value>,
    used: Usage,
    mut cut: bool,
    tools: &[ToolSpec],
) -> Result<Step, Failure> {
    let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
    // Arguments that stop short mean that the reply did, whatever it says.
    cut |= items.iter().any(|item| {
        let text = item["arguments"].as_str().unwrap_or_default();
        item["type"] == "function_call" && mend::arguments(text).is_none() && mend::looks_cut(text)
    });
    let mut said = Vec::new();
    let mut calls = Vec::new();
    for item in &mut items {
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
                    if cut {
                        continue;
                    }
                    return Err(Trouble::Broken.into());
                };
                let (id, mut name) = (id.to_owned(), name.to_owned());
                if let Some(meant) = mend::name(&name, &names).filter(|meant| *meant != name) {
                    name = meant.to_owned();
                    item["name"] = meant.into();
                }
                let text = item["arguments"].as_str().unwrap_or_default();
                let arguments = match mend::arguments(text) {
                    Some(meant) => {
                        if serde_json::from_str::<Value>(text).ok().as_ref() != Some(&meant) {
                            item["arguments"] = meant.to_string().into();
                        }
                        meant
                    }
                    None => {
                        let unread = if cut { json!({}) } else { text.into() };
                        // What cannot be read is not sent back: it could be
                        // refused, and with it the whole talk.
                        item["arguments"] = "{}".into();
                        unread
                    }
                };
                calls.push(Call {
                    id,
                    tool: name,
                    arguments,
                });
            }
            _ => {}
        }
    }
    let say = said.join("\n\n");
    // With store:false the maker remembers nothing, so the reasoning that led to
    // a call has to go back with it, in the order it came.
    let keep = (!cut && !calls.is_empty()).then(|| Value::from(items).to_string());
    Ok(Step {
        say,
        calls,
        keep,
        used,
        cut,
    })
}
