//! A pretend maker of a brain on 127.0.0.1. It speaks the Responses format and,
//! like llama-server, sees only tools that are sent one by one.
#![allow(dead_code)]
use sandy_core::agent::{Step, Trouble};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

/// One request as it arrived.
#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub bearer: Option<String>,
    pub body: String,
}

impl Seen {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).expect("a JSON body")
    }
}

pub enum Reply {
    Json(u16, Value),
    /// A refusal that says when to come back.
    Later(u64, Value),
    /// The events of a stream, then the end.
    Events(Vec<Value>),
    /// The events, then silence until the other side leaves. `left` is told.
    Hold(Vec<Value>, std::sync::mpsc::Sender<()>),
    Raw(String),
    /// The events one by one, this long apart. A null is a sign of life, a line
    /// with no event in it. Ends early when the other side leaves.
    Paced(Vec<Value>, std::time::Duration),
    /// Not even the head of an answer, until the other side leaves.
    Mute,
}

pub struct Maker {
    pub url: String,
    pub seen: Arc<Mutex<Vec<Seen>>>,
}

impl Maker {
    pub fn serve(handler: impl Fn(&Seen) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (log, handler) = (seen.clone(), Arc::new(handler));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (log, handler) = (log.clone(), handler.clone());
                std::thread::spawn(move || {
                    if let Some((request, stream)) = read(stream) {
                        log.lock().unwrap().push(request.clone());
                        write(stream, handler(&request));
                    }
                });
            }
        });
        Self { url, seen }
    }

    /// Plays one step, or one refusal, for each request.
    pub fn start(steps: impl IntoIterator<Item = Result<Step, Trouble>>) -> Self {
        let steps = Mutex::new(steps.into_iter().collect::<std::collections::VecDeque<_>>());
        Self::serve(move |seen| {
            let next = steps.lock().unwrap().pop_front();
            play(
                seen,
                next.expect("asked more often than steps were prepared"),
            )
        })
    }

    pub fn requests(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

/// The names of the tools a server without groups can see.
pub fn flat_tools(body: &Value) -> Vec<String> {
    body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["type"] == "function")
        .filter_map(|t| t["name"].as_str().map(str::to_owned))
        .collect()
}

fn play(seen: &Seen, step: Result<Step, Trouble>) -> Reply {
    let refuse = |status, code| Reply::Json(status, json!({"error":{"code":code}}));
    match step {
        Ok(step) => {
            let tools = flat_tools(&seen.json());
            if step.calls.iter().any(|call| !tools.contains(&call.tool)) {
                return refuse(400, "tool_not_seen");
            }
            Reply::Events(events(&items(&step), step.used.input, step.used.output))
        }
        Err(Trouble::SignedOut) => refuse(401, "invalid_token"),
        Err(Trouble::NeedsBrain) => refuse(403, "subscription_sharing_user_not_eligible"),
        Err(Trouble::Limit { .. }) => {
            Reply::Later(60, json!({"error":{"code":"rate_limit_exceeded"}}))
        }
        Err(Trouble::Offline | Trouble::Failed) => refuse(503, "unavailable"),
        Err(Trouble::TooLong) => refuse(400, "context_length_exceeded"),
        Err(Trouble::Broken) => refuse(400, "invalid_request"),
        // What only the free models answer with; their tests play it themselves.
        Err(
            Trouble::MinuteLimit { .. }
            | Trouble::Busy { .. }
            | Trouble::NoModel { .. }
            | Trouble::Crowded { .. }
            | Trouble::NoCredit
            | Trouble::BillingUnknown
            | Trouble::Blocked
            | Trouble::Charged,
        ) => unimplemented!("a trouble of the free models"),
    }
}

pub fn items(step: &Step) -> Vec<Value> {
    let mut items = Vec::new();
    if !step.say.is_empty() {
        items.push(json!({"type":"message","role":"assistant",
            "content":[{"type":"output_text","text":step.say}]}));
    }
    for call in &step.calls {
        items.push(
            json!({"type":"function_call","call_id":call.id,"name":call.tool,
            "arguments":call.arguments.to_string()}),
        );
    }
    items
}

pub fn events(items: &[Value], input: u64, output: u64) -> Vec<Value> {
    let mut events: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(at, item)| json!({"type":"response.output_item.done","output_index":at,"item":item}))
        .collect();
    events.push(
        json!({"type":"response.completed","response":{"status":"completed",
        "output":items,"usage":{"input_tokens":input,"output_tokens":output}}}),
    );
    events
}

fn read(stream: TcpStream) -> Option<(Seen, TcpStream)> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split(' ');
    let (method, path) = (parts.next()?.to_owned(), parts.next()?.to_owned());
    let (mut length, mut bearer) = (0, None);
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(": ")?;
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().ok()?;
        } else if name.eq_ignore_ascii_case("authorization") {
            bearer = value.strip_prefix("Bearer ").map(str::to_owned);
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let seen = Seen {
        method,
        path,
        bearer,
        body: String::from_utf8(body).ok()?,
    };
    Some((seen, stream))
}

fn write(mut stream: TcpStream, reply: Reply) {
    let data =
        |events: &[Value]| -> String { events.iter().map(|e| format!("data: {e}\n\n")).collect() };
    let whole = |status: u16, headers: &str, body: &str| {
        format!(
            "HTTP/1.1 {status} X\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
    };
    // Streams are chunked, as the real ones are.
    let chunked = |text: &str| {
        let mut out = String::from(
            "HTTP/1.1 200 OK\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n",
        );
        for part in text.as_bytes().chunks(17) {
            let part = String::from_utf8_lossy(part);
            out.push_str(&format!("{:x}\r\n{part}\r\n", part.len()));
        }
        out
    };
    let _ = match reply {
        Reply::Json(status, body) => {
            stream.write_all(whole(status, "", &body.to_string()).as_bytes())
        }
        Reply::Later(seconds, body) => stream.write_all(
            whole(
                429,
                &format!("Retry-After: {seconds}\r\n"),
                &body.to_string(),
            )
            .as_bytes(),
        ),
        Reply::Events(events) => {
            stream.write_all(format!("{}0\r\n\r\n", chunked(&data(&events))).as_bytes())
        }
        Reply::Hold(events, left) => {
            let _ = stream.write_all(chunked(&data(&events)).as_bytes());
            let _ = stream.read(&mut [0; 1]);
            let _ = left.send(());
            Ok(())
        }
        Reply::Raw(text) => stream.write_all(text.as_bytes()),
        Reply::Paced(events, gap) => (|| {
            stream.write_all(chunked("").as_bytes())?;
            for event in events {
                std::thread::sleep(gap);
                let line = match event {
                    Value::Null => ": OPENROUTER PROCESSING\n\n".to_owned(),
                    event => data(&[event]),
                };
                write!(stream, "{:x}\r\n{line}\r\n", line.len())?;
            }
            stream.write_all(b"0\r\n\r\n")
        })(),
        Reply::Mute => {
            // Not for ever, so that a test that fails ends.
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(20)));
            let _ = stream.read(&mut [0; 1]);
            Ok(())
        }
    };
}
