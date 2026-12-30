//! What Sandy says to a service: the Model Context Protocol over HTTP. The AI
//! names a tool and its arguments, and Sandy sends them.
use super::door::go;
use crate::brains::http::{self, Cut, Response};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read};
use std::time::Duration;

const VERSION: &str = "2025-06-18";
pub(super) const KINDS: &str = "application/json, text/event-stream";
/// The longest silence of a service. Some make a picture meanwhile.
const PATIENCE: Duration = Duration::from_secs(150);
const MOST_BYTES: u64 = 8 << 20;
const MOST_PAGES: usize = 20;

#[derive(Clone, Debug)]
pub struct Tool {
    pub name: String,
    pub title: String,
    pub about: String,
    pub takes: Value,
    /// The service says that it changes nothing.
    pub reads: bool,
}

/// What a service knows a talk by.
#[derive(Clone, Default)]
pub struct Session {
    id: Option<String>,
    version: String,
}

#[derive(Debug)]
pub enum Failed {
    /// The key is no longer taken.
    SignedOut,
    /// It has forgotten the session. Nothing was done.
    Forgotten,
    /// It was not reached, so nothing was done.
    Offline,
    /// It was reached, and no answer came.
    Unanswered,
    /// In the words of the service.
    Said(String),
}

pub(super) fn hello() -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": VERSION,
        "capabilities": {},
        "clientInfo": {"name": "Sandy", "version": env!("CARGO_PKG_VERSION")},
    }})
}

/// Who is spoken to, and how.
pub(super) struct Line<'a> {
    pub address: &'a str,
    pub here: bool,
    pub key: Option<&'a str>,
    pub cut: &'a Cut,
    /// The person has not let go of the service since this began.
    pub held: &'a dyn Fn() -> bool,
}

impl Line<'_> {
    fn send(&self, session: Option<&Session>, body: &Value) -> Result<Response, Failed> {
        if !(self.held)() {
            return Err(Failed::SignedOut);
        }
        let mut headers = vec![("Accept", KINDS)];
        if let Some(session) = session {
            headers.push(("MCP-Protocol-Version", &session.version));
            if let Some(id) = &session.id {
                headers.push(("Mcp-Session-Id", id));
            }
        }
        let body = body.to_string();
        let body = Some(("application/json", body.as_bytes()));
        let went = go(
            self.address,
            self.here,
            body,
            self.key,
            &headers,
            PATIENCE,
            self.cut,
        );
        let response = went.map_err(|error| {
            if http::reached(&error) {
                Failed::Unanswered
            } else {
                Failed::Offline
            }
        })?;
        match response.status {
            200..=299 => Ok(response),
            401 => Err(Failed::SignedOut),
            // It may have done it before it failed.
            500..=599 => Err(Failed::Unanswered),
            404 if session.is_some_and(|session| session.id.is_some()) => Err(Failed::Forgotten),
            status => {
                let mut text = String::new();
                let _ = response.body.take(2_000).read_to_string(&mut text);
                let mut said = format!("status {status}: {text}").into();
                hide(&mut said, self.key);
                Err(Failed::Said(said.as_str().unwrap_or_default().into()))
            }
        }
    }

    fn ask(&self, session: Option<&Session>, body: &Value) -> Result<(Value, Response), Failed> {
        let mut response = self.send(session, body)?;
        let mut answer = answer(&mut response, &body["id"]).map_err(|_| Failed::Unanswered)?;
        hide(&mut answer, self.key);
        if let Some(error) = answer.get("error") {
            let words = error["message"].as_str().unwrap_or("no reason given");
            return Err(Failed::Said(words.into()));
        }
        Ok((answer["result"].clone(), response))
    }

    pub fn begin(&self) -> Result<Session, Failed> {
        // Nothing is done yet, whatever becomes of this.
        let early = |failed| match failed {
            Failed::Unanswered => Failed::Offline,
            failed => failed,
        };
        let (says, response) = self.ask(None, &hello()).map_err(early)?;
        let session = Session {
            id: response.header("mcp-session-id").map(str::to_owned),
            version: says["protocolVersion"].as_str().unwrap_or(VERSION).into(),
        };
        let ready = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        self.send(Some(&session), &ready).map_err(early)?;
        Ok(session)
    }

    pub fn tools(&self, session: &Session) -> Result<Vec<Tool>, Failed> {
        let mut all = Vec::new();
        let mut next = json!({});
        for page in 0..MOST_PAGES {
            let body =
                json!({"jsonrpc": "2.0", "id": page + 2, "method": "tools/list", "params": next});
            let (says, _) = self.ask(Some(session), &body)?;
            all.extend(
                says["tools"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(tool),
            );
            match says["nextCursor"].as_str() {
                Some(cursor) if !cursor.is_empty() => next = json!({"cursor": cursor}),
                _ => break,
            }
        }
        Ok(all)
    }

    /// The words that came of a call, and whether it went well.
    pub fn call(
        &self,
        session: &Session,
        tool: &str,
        arguments: &Value,
    ) -> Result<(String, bool), Failed> {
        let body = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                          "params": {"name": tool, "arguments": arguments}});
        let (says, _) = self.ask(Some(session), &body)?;
        Ok((words(&says), says["isError"] != true))
    }
}

/// Takes the key out of what a service says, should it repeat what it was sent.
fn hide(says: &mut Value, key: Option<&str>) {
    let Some(key) = key else { return };
    match says {
        Value::String(text) if text.contains(key) => *text = text.replace(key, "(key)"),
        Value::Array(all) => all.iter_mut().for_each(|one| hide(one, Some(key))),
        Value::Object(all) => all.values_mut().for_each(|one| hide(one, Some(key))),
        _ => {}
    }
}

fn tool(says: &Value) -> Option<Tool> {
    let name = says["name"].as_str().filter(|name| !name.is_empty())?;
    let marks = &says["annotations"];
    let title = [&says["title"], &marks["title"]].into_iter();
    let title = title.filter_map(Value::as_str).find(|t| !t.is_empty());
    let mut takes = says["inputSchema"].clone();
    if let Some(takes) = takes.as_object_mut() {
        takes.remove("$schema");
    }
    Some(Tool {
        name: name.into(),
        title: title.unwrap_or(name).into(),
        about: says["description"].as_str().unwrap_or_default().into(),
        takes,
        // What is not said to be harmless is asked about first.
        reads: marks["readOnlyHint"] == true && marks["destructiveHint"] != true,
    })
}

/// The answer to `id`, from plain JSON or out of a stream of events.
fn answer(response: &mut Response, id: &Value) -> io::Result<Value> {
    let ours = |value: &Value| {
        value["id"] == *id && (value.get("result").is_some() || value.get("error").is_some())
    };
    let mut body = (&mut response.body).take(MOST_BYTES);
    if !response.content_type.starts_with("text/event-stream") {
        let mut bytes = Vec::new();
        body.read_to_end(&mut bytes)?;
        let value: Value = serde_json::from_slice(&bytes)?;
        return Some(value)
            .filter(ours)
            .ok_or_else(|| io::ErrorKind::InvalidData.into());
    }
    let (mut line, mut data) = (Vec::new(), String::new());
    loop {
        line.clear();
        let ended = body.read_until(b'\n', &mut line)? == 0;
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end_matches(['\r', '\n']);
        if let Some(more) = text.strip_prefix("data:") {
            data.push_str(more.strip_prefix(' ').unwrap_or(more));
            data.push('\n');
        } else if text.is_empty() {
            // Before the answer it may say how far it is.
            match serde_json::from_str(&data) {
                Ok(value) if ours(&value) => return Ok(value),
                _ => data.clear(),
            }
        }
        if ended {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
}

fn words(says: &Value) -> String {
    let mut all = Vec::new();
    for part in says["content"].as_array().into_iter().flatten() {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        all.push(match part["type"].as_str() {
            Some("text") => text(&part["text"]),
            Some("resource") if part["resource"]["text"].is_string() => {
                text(&part["resource"]["text"])
            }
            Some("resource_link") => format!("{} {}", text(&part["name"]), text(&part["uri"])),
            Some(kind) => format!("({kind}, not shown)"),
            None => continue,
        });
    }
    if all.is_empty() && !says["structuredContent"].is_null() {
        all.push(says["structuredContent"].to_string());
    }
    all.join("\n\n")
}
