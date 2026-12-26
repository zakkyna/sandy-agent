//! A pretend internet, which records what is looked up, dialled and sent.
use sandy_host::tools::{Cut, Network, Outgoing, Response};
use serde_json::{Value, json};
use std::io::{self, BufReader, Cursor, Read};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

pub const PUBLIC: &str = "93.184.216.34";
pub const PARALLEL: &str = "search.parallel.ai";
pub const EXA: &str = "mcp.exa.ai";

type Answer = dyn Fn(&str, &str) -> io::Result<Response> + Send + Sync;
type Names = dyn Fn(&str) -> Vec<IpAddr> + Send + Sync;

pub struct Net {
    names: Box<Names>,
    answer: Box<Answer>,
    /// "look host", "send number host path" and the bodies, in order.
    log: Mutex<Vec<String>>,
}

impl Net {
    pub fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

impl Network for Net {
    fn look_up(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        self.log.lock().unwrap().push(format!("look {host}"));
        Ok((self.names)(host))
    }

    fn send(&self, to: &Outgoing, _: &Cut) -> io::Result<Response> {
        let number = to.number.map_or("-".into(), |n| n.to_string());
        let body = String::from_utf8_lossy(to.body.unwrap_or_default());
        let line = format!("send {number} {} {} {body}", to.host, to.path);
        self.log.lock().unwrap().push(line.trim_end().to_owned());
        (self.answer)(to.host, to.path)
    }
}

pub fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

pub fn net(
    answer: impl Fn(&str, &str) -> io::Result<Response> + Send + Sync + 'static,
) -> Arc<Net> {
    named(|_| vec![ip(PUBLIC)], answer)
}

pub fn named(
    names: impl Fn(&str) -> Vec<IpAddr> + Send + Sync + 'static,
    answer: impl Fn(&str, &str) -> io::Result<Response> + Send + Sync + 'static,
) -> Arc<Net> {
    Arc::new(Net {
        names: Box::new(names),
        answer: Box::new(answer),
        log: Mutex::default(),
    })
}

pub fn streamed(status: u16, kind: &str, body: impl Read + Send + 'static) -> io::Result<Response> {
    Ok(Response {
        status,
        retry_after: None,
        reset: None,
        content_type: kind.into(),
        location: None,
        encoded: false,
        body: Box::new(BufReader::new(body)),
    })
}

pub fn reply(status: u16, kind: &str, body: impl Into<Vec<u8>>) -> io::Result<Response> {
    streamed(status, kind, Cursor::new(body.into()))
}

pub fn html(body: &str) -> io::Result<Response> {
    reply(200, "text/html; charset=utf-8", body)
}

/// Parallel's reply, cut down from one of 26 December 2026.
pub fn parallel(results: Value) -> io::Result<Response> {
    let found = json!({"search_id": "search_6a01", "results": results, "warnings": null});
    let envelope = json!({"jsonrpc": "2.0", "id": 1, "result": {
        "content": [{"type": "text", "text": serde_json::to_string_pretty(&found).unwrap()}],
        "isError": false,
    }});
    reply(200, "application/json", envelope.to_string())
}
