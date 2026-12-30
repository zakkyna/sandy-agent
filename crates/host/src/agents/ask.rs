//! One question to an AI program on this computer, and its words back. The
//! program thinks and nothing more: every permission it asks for is refused, and
//! a fence of macOS keeps it out of the person's own files. One process a
//! question, ended with it.
use super::catalog::{Adapter, Speaks};
use super::{Installation, adapter, node_folders};
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use sandy_core::agent::{Trouble, Usage};
use sandy_core::protocol_chat::{AssistantCost, AssistantState};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// Who is asked, and what stays closed to it besides the person's folders.
pub struct Asked<'a> {
    pub installation: &'a Installation,
    pub home: &'a Path,
    /// Sandy's own folder.
    pub closed: &'a Path,
    pub limit: Duration,
}

#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub text: String,
    pub used: Usage,
}

/// Its words, whole. Whether they are a step is for the caller to read.
pub fn ask(asked: &Asked, prompt: &str, stopped: &dyn Fn() -> bool) -> Result<Answer, Trouble> {
    let adapter = adapter(asked.installation).ok_or(Trouble::Failed)?;
    let until = Instant::now() + asked.limit;
    match adapter.speaks {
        Speaks::Acp { args, env } => {
            let mut talk = Talk::start(asked, adapter, args, env, until, stopped)?;
            let session = talk.session()?;
            talk.prompt(&session, prompt)
        }
        Speaks::Claude => {
            let args = [
                "-p",
                "--model",
                "sonnet",
                "--output-format",
                "json",
                "--tools",
                "",
                "--setting-sources",
                "",
                "--strict-mcp-config",
                "--disable-slash-commands",
                "--no-session-persistence",
                "--system-prompt",
                "You decide the next step for Sandy, as the text you are given says.",
            ];
            let (_, lines) = whole(asked, adapter, &args, &[], Some(prompt), until, stopped)?;
            claude(&lines.join("\n"))
        }
        Speaks::Codex => {
            let args = [
                "exec",
                "--json",
                "--ephemeral",
                "--ignore-user-config",
                "--ignore-rules",
                "--skip-git-repo-check",
                "--sandbox",
                "read-only",
                "-",
            ];
            let (_, lines) = whole(asked, adapter, &args, &[], Some(prompt), until, stopped)?;
            codex(&lines)
        }
    }
}

/// The name of a program that has a research of its own.
pub fn researches(installation: &Installation) -> Option<&'static str> {
    match adapter(installation)?.speaks {
        Speaks::Claude => Some("Claude"),
        // Codex and the programs of the protocol have no command for one.
        Speaks::Codex | Speaks::Acp { .. } => None,
    }
}

/// Lets it do its own research on `question` and gives its report. It searches
/// and reads pages by itself, in the same fence and without any other tool.
/// <https://code.claude.com/docs/en/workflows>
pub fn research(
    asked: &Asked,
    question: &str,
    stopped: &dyn Fn() -> bool,
) -> Result<Answer, Trouble> {
    let adapter = adapter(asked.installation).ok_or(Trouble::Failed)?;
    if !matches!(adapter.speaks, Speaks::Claude) {
        return Err(Trouble::Failed);
    }
    let tools = "Workflow,WebSearch,WebFetch";
    let args = [
        "-p",
        "--model",
        "sonnet",
        // One line an event, as it works in the background and ends twice.
        "--output-format",
        "stream-json",
        "--verbose",
        "--tools",
        tools,
        "--allowedTools",
        tools,
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--no-session-persistence",
        "--append-system-prompt",
        "Your last message is the whole report, in the language of the question: every finding with the full address of its source, and what stays uncertain. Name no file.",
    ];
    // It ends background work after ten minutes unless told otherwise.
    let wait = asked.limit.as_millis().to_string();
    let env = [("CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS", wait.as_str())];
    let until = Instant::now() + asked.limit;
    let prompt = format!("/deep-research {question}");
    let (_, lines) = whole(asked, adapter, &args, &env, Some(&prompt), until, stopped)?;
    let end = lines
        .iter()
        .rev()
        .find(|line| line.contains(r#""type":"result""#))
        .ok_or(Trouble::Failed)?;
    claude(end)
}

/// Whether it can be used, asked without sending anything to an AI.
pub fn probe(asked: &Asked) -> (AssistantState, AssistantCost) {
    use {AssistantCost as Cost, AssistantState as State};
    let Some(adapter) = adapter(asked.installation) else {
        return (State::Unclear, Cost::Unstated);
    };
    let until = Instant::now() + asked.limit;
    let never = || false;
    let said = |args: &[&str]| whole(asked, adapter, args, &[], None, until, &never).ok();
    match adapter.speaks {
        Speaks::Claude => {
            let Some((_, lines)) = said(&["auth", "status", "--json"]) else {
                return (State::Unclear, Cost::Unstated);
            };
            let text = lines.join("\n");
            let object = text.find('{').zip(text.rfind('}'));
            let status: Value = object
                .and_then(|(from, to)| serde_json::from_str(text.get(from..=to)?).ok())
                .unwrap_or_default();
            match status["loggedIn"].as_bool() {
                Some(true) if status["subscriptionType"].is_string() => (State::Ready, Cost::Plan),
                Some(true) => (State::Ready, Cost::PerUse),
                Some(false) => (State::SignedOut, Cost::Unstated),
                None => (State::Unclear, Cost::Unstated),
            }
        }
        // It says by how it ends whether somebody is signed in, and how in words
        // that go with its errors.
        Speaks::Codex => match said(&["login", "status"]) {
            Some((true, lines)) => {
                let says = |words: &str| lines.iter().any(|line| line.contains(words));
                let cost = if says("ChatGPT") {
                    Cost::Plan
                } else if says("API key") {
                    Cost::PerUse
                } else {
                    Cost::Unstated
                };
                (State::Ready, cost)
            }
            Some((false, _)) => (State::SignedOut, Cost::Unstated),
            None => (State::Unclear, Cost::Unstated),
        },
        Speaks::Acp { args, env } => {
            let opened = Talk::start(asked, adapter, args, env, until, &never)
                .and_then(|mut talk| talk.session());
            let state = match opened {
                Ok(_) => State::Ready,
                Err(Trouble::SignedOut) => State::SignedOut,
                Err(_) => return (State::Unclear, Cost::Unstated),
            };
            // The protocol does not say how an account pays; some programs do.
            let by_key = adapter.name == "qwen"
                && said(&["auth", "status"])
                    .is_some_and(|(_, lines)| lines.iter().any(|line| line.contains("API key")));
            let cost = if by_key { Cost::PerUse } else { Cost::Unstated };
            (state, cost)
        }
    }
}

/// What Claude Code prints at its end.
fn claude(text: &str) -> Result<Answer, Trouble> {
    let end: Value = serde_json::from_str(text).map_err(|_| Trouble::Failed)?;
    let words = end["result"].as_str().unwrap_or_default();
    if end["is_error"] == true {
        return Err(match end["api_error_status"].as_u64() {
            Some(401 | 403) => Trouble::SignedOut,
            Some(429) => Trouble::Limit { until: None },
            _ => refused(words),
        });
    }
    Ok(Answer {
        text: words.to_owned(),
        used: used(&end["usage"], "input_tokens", "output_tokens"),
    })
}

/// What Codex prints, one event a line.
fn codex(lines: &[String]) -> Result<Answer, Trouble> {
    let mut answer = Answer::default();
    let mut ended = false;
    for line in lines {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        match event["type"].as_str() {
            Some("item.completed") if event["item"]["type"] == "agent_message" => {
                answer.text = event["item"]["text"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
            }
            Some("turn.completed") => {
                ended = true;
                answer.used = used(&event["usage"], "input_tokens", "output_tokens");
            }
            Some("turn.failed") => {
                return Err(refused(
                    event["error"]["message"].as_str().unwrap_or_default(),
                ));
            }
            _ => {}
        }
    }
    ended.then_some(answer).ok_or(Trouble::Failed)
}

fn used(usage: &Value, input: &str, output: &str) -> Usage {
    Usage {
        input: usage[input].as_u64().unwrap_or(0),
        output: usage[output].as_u64().unwrap_or(0),
    }
}

/// What the program's own words of a failure mean. They have no code for it.
fn refused(words: &str) -> Trouble {
    let words = words.to_lowercase();
    let says = |parts: &[&str]| parts.iter().any(|part| words.contains(part));
    if says(&["limit", "quota", "429", "too many requests"]) {
        Trouble::Limit { until: None }
    } else if says(&["credit", "balance", "billing", "402"]) {
        Trouble::NoCredit
    } else if says(&["authenticat", "log in", "login", "sign in", "401"]) {
        Trouble::SignedOut
    } else {
        Trouble::Failed
    }
}

/// Runs it to its end: whether it ended well, and the lines it printed.
fn whole(
    asked: &Asked,
    adapter: &Adapter,
    args: &[&str],
    env: &[(&str, &str)],
    input: Option<&str>,
    until: Instant,
    stopped: &dyn Fn() -> bool,
) -> Result<(bool, Vec<String>), Trouble> {
    if stopped() {
        return Err(Trouble::Broken);
    }
    let mut running =
        Running::start(asked, adapter, args, env, input.is_none()).map_err(|_| Trouble::Failed)?;
    if let Some(mut stdin) = running.stdin.take()
        && let Some(input) = input
    {
        // On its own thread: it may print before it has read everything.
        let input = input.to_owned();
        thread::spawn(move || stdin.write_all(input.as_bytes()));
    }
    let mut lines = Vec::new();
    while let Some(line) = running.line(until, stopped)? {
        lines.push(line);
    }
    let well = running.child.wait().is_ok_and(|status| status.success());
    Ok((well, lines))
}

/// A program under way. It ends when this is dropped, with all it started.
struct Running {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    _work: tempfile::TempDir,
}

impl Running {
    fn start(
        asked: &Asked,
        adapter: &Adapter,
        args: &[&str],
        env: &[(&str, &str)],
        errors: bool,
    ) -> io::Result<Self> {
        let folder = tempfile::Builder::new().prefix("sandy-ask-").tempdir()?;
        let work = folder.path().canonicalize()?;
        let place = |known: &str| match known.strip_prefix("~/") {
            Some(rest) => asked.home.join(rest),
            None => PathBuf::from(known),
        };
        let mut profile = String::from(FENCE);
        let mut command = Command::new("/usr/bin/sandbox-exec");
        let mut set = |name: &str, value: &Path| {
            let mut pair = OsString::from(format!("{name}="));
            pair.push(value);
            command.arg("-D").arg(pair);
        };
        set("HOME", asked.home);
        set("WORK", &work);
        set("CLOSED", asked.closed);
        for (at, own) in adapter.own.iter().enumerate() {
            set(&format!("OWN{at}"), &place(own));
            profile.push_str(&format!(
                "(allow file-write* (subpath (param \"OWN{at}\")))\n"
            ));
        }
        let mut child = command
            .arg("-p")
            .arg(profile)
            .arg(&asked.installation.path)
            .args(args)
            .current_dir(&work)
            // Nothing of Sandy's own surroundings, such as a key that is paid by
            // use, reaches it.
            .env_clear()
            .env("HOME", asked.home)
            .env("USER", whoami())
            .env("LOGNAME", whoami())
            .env("TMPDIR", &work)
            .env("LANG", "en_US.UTF-8")
            .env("PATH", search(asked))
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Only a question of its state is answered there as well.
            .stderr(if errors {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .process_group(0)
            .spawn()?;
        let (send, lines) = mpsc::channel();
        if let Some(errors) = child.stderr.take() {
            tell(errors, send.clone());
        }
        if let Some(output) = child.stdout.take() {
            tell(output, send);
        }
        Ok(Self {
            stdin: child.stdin.take(),
            child,
            lines,
            _work: folder,
        })
    }

    /// The next line, or None at the end of what it prints.
    fn line(&self, until: Instant, stopped: &dyn Fn() -> bool) -> Result<Option<String>, Trouble> {
        loop {
            // Also while it prints without a pause.
            if stopped() {
                return Err(Trouble::Broken);
            }
            match self.lines.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => return Ok(Some(line)),
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
                Err(RecvTimeoutError::Timeout) if Instant::now() >= until => {
                    return Err(Trouble::Failed);
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let group = Pid::from_raw(self.child.id() as i32);
        let _ = killpg(group, Signal::SIGTERM);
        let asked = Instant::now();
        while asked.elapsed() < Duration::from_secs(1) {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = killpg(group, Signal::SIGKILL);
        let _ = self.child.wait();
    }
}

/// Its lines, one by one, until it closes its end.
fn tell(from: impl Read + Send + 'static, send: mpsc::Sender<String>) {
    thread::spawn(move || {
        // One line may carry a whole answer, and no more than that.
        let mut from = BufReader::new(from);
        loop {
            let mut line = Vec::new();
            match (&mut from).take(16 << 20).read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            let line = String::from_utf8_lossy(&line).trim_end().to_owned();
            if send.send(line).is_err() {
                return;
            }
        }
    });
}

/// It may read what programs need, never the person's own folders or Sandy's,
/// and write only what it keeps for itself.
const FENCE: &str = r#"(version 1)
(allow default)
(deny file-read*
  (subpath (string-append (param "HOME") "/Desktop"))
  (subpath (string-append (param "HOME") "/Documents"))
  (subpath (string-append (param "HOME") "/Downloads"))
  (subpath (string-append (param "HOME") "/Movies"))
  (subpath (string-append (param "HOME") "/Music"))
  (subpath (string-append (param "HOME") "/Pictures"))
  (subpath (string-append (param "HOME") "/.ssh"))
  (subpath (string-append (param "HOME") "/Library/Mail"))
  (subpath (string-append (param "HOME") "/Library/Messages"))
  (subpath (string-append (param "HOME") "/Library/Mobile Documents"))
  (subpath (param "CLOSED")))
(deny file-write*
  (subpath (param "HOME"))
  (subpath (param "CLOSED"))
  (subpath "/Applications")
  (subpath "/opt")
  (subpath "/usr/local")
  (subpath "/Volumes"))
(allow file-write*
  (subpath (param "WORK"))
  (subpath (string-append (param "HOME") "/.cache"))
  (subpath (string-append (param "HOME") "/.local/state"))
  (subpath (string-append (param "HOME") "/Library/Caches"))
  (subpath (string-append (param "HOME") "/Library/Keychains"))
  (subpath (string-append (param "HOME") "/Library/Logs")))
"#;

fn whoami() -> String {
    nix::unistd::User::from_uid(nix::unistd::geteuid())
        .ok()
        .flatten()
        .map(|user| user.name)
        .unwrap_or_default()
}

/// Where a program that is a script finds its interpreter. An app started from
/// the Dock is told of none of these.
fn search(asked: &Asked) -> OsString {
    let mut folders: Vec<PathBuf> = asked
        .installation
        .place
        .parent()
        .map(Path::to_path_buf)
        .into_iter()
        .collect();
    folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    folders.extend(node_folders(asked.home, Path::new("/")));
    folders.extend([".volta/bin", ".bun/bin"].map(|own| asked.home.join(own)));
    folders.extend(["/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(PathBuf::from));
    std::env::join_paths(folders).unwrap_or_else(|_| "/usr/bin:/bin".into())
}

/// The Agent Client Protocol: one JSON object a line, both ways.
struct Talk<'a> {
    running: Running,
    until: Instant,
    stopped: &'a dyn Fn() -> bool,
    last: u64,
    /// How it signs in by itself with what it already has.
    signs_in: Option<String>,
    said: String,
}

impl<'a> Talk<'a> {
    fn start(
        asked: &Asked,
        adapter: &Adapter,
        args: &[&str],
        env: &[(&str, &str)],
        until: Instant,
        stopped: &'a dyn Fn() -> bool,
    ) -> Result<Self, Trouble> {
        let running =
            Running::start(asked, adapter, args, env, false).map_err(|_| Trouble::Failed)?;
        let mut talk = Self {
            running,
            until,
            stopped,
            last: 0,
            signs_in: None,
            said: String::new(),
        };
        // It is offered no files and no terminal of ours.
        let about = talk.call(
            "initialize",
            json!({"protocolVersion":1,
                "clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false},
                "clientInfo":{"name":"sandy","version":env!("CARGO_PKG_VERSION")}}),
        )?;
        talk.signs_in = about["_meta"]["defaultAuthMethodId"]
            .as_str()
            .map(str::to_owned);
        Ok(talk)
    }

    /// A new conversation in an empty folder.
    fn session(&mut self) -> Result<String, Trouble> {
        let folder = self.running._work.path().canonicalize();
        let folder = folder.map_err(|_| Trouble::Failed)?;
        let new = json!({"cwd":folder,"mcpServers":[]});
        let session = match self.call("session/new", new.clone()) {
            Err(Trouble::SignedOut) if self.signs_in.is_some() => {
                let way = self.signs_in.take();
                self.call("authenticate", json!({"methodId":way}))?;
                self.call("session/new", new)?
            }
            other => other?,
        };
        session["sessionId"]
            .as_str()
            .map(str::to_owned)
            .ok_or(Trouble::Failed)
    }

    fn prompt(&mut self, session: &str, prompt: &str) -> Result<Answer, Trouble> {
        self.said.clear();
        let end = self.call(
            "session/prompt",
            json!({"sessionId":session,"prompt":[{"type":"text","text":prompt}]}),
        )?;
        match end["stopReason"].as_str() {
            Some("refusal") => return Err(Trouble::Blocked),
            Some("cancelled") => return Err(Trouble::Failed),
            _ => {}
        }
        Ok(Answer {
            text: std::mem::take(&mut self.said),
            used: used(&end["usage"], "inputTokens", "outputTokens"),
        })
    }

    fn send(&mut self, mut message: Value) -> Result<(), Trouble> {
        message["jsonrpc"] = "2.0".into();
        let stdin = self.running.stdin.as_mut().ok_or(Trouble::Failed)?;
        writeln!(stdin, "{message}")
            .and_then(|()| stdin.flush())
            .map_err(|_| Trouble::Failed)
    }

    /// Asks and waits for the answer, refusing whatever is asked meanwhile.
    fn call(&mut self, method: &str, params: Value) -> Result<Value, Trouble> {
        if (self.stopped)() {
            return Err(Trouble::Broken);
        }
        self.last += 1;
        let id = self.last;
        self.send(json!({"id":id,"method":method,"params":params}))?;
        while let Some(line) = self.running.line(self.until, self.stopped)? {
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let theirs = message["method"].as_str();
            match theirs {
                Some("session/update") => {
                    let update = &message["params"]["update"];
                    if update["sessionUpdate"] == "agent_message_chunk" {
                        self.said
                            .push_str(update["content"]["text"].as_str().unwrap_or_default());
                    }
                }
                Some(asks) if !message["id"].is_null() => {
                    let reply = refusal(asks, &message["params"]);
                    let mut reply = reply;
                    reply["id"] = message["id"].clone();
                    self.send(reply)?;
                }
                Some(_) => {}
                None if message["id"] == id => {
                    let error = &message["error"];
                    if error.is_null() {
                        return Ok(message["result"].clone());
                    }
                    if error["code"] == -32000 {
                        return Err(Trouble::SignedOut);
                    }
                    return Err(refused(&format!("{} {}", error["message"], error["data"])));
                }
                None => {}
            }
        }
        Err(Trouble::Failed)
    }
}

/// No to everything it asks for: Sandy's own tools do the work, under the
/// permissions the person gave Sandy.
fn refusal(method: &str, params: &Value) -> Value {
    if method != "session/request_permission" {
        return json!({"error":{"code":-32601,"message":"Not offered"}});
    }
    let no = params["options"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|option| {
            option["kind"]
                .as_str()
                .is_some_and(|kind| kind.starts_with("reject"))
        });
    let outcome = match no {
        Some(option) => json!({"outcome":"selected","optionId":option["optionId"]}),
        None => json!({"outcome":"cancelled"}),
    };
    json!({"result":{"outcome":outcome}})
}

#[cfg(test)]
mod tests {
    use super::*;

    // Misuse: a program asks for a permission of its own, such as reading a file.
    #[test]
    fn every_permission_is_refused() {
        let options = json!({"options":[
            {"optionId":"yes","kind":"allow_once"},{"optionId":"no","kind":"reject_once"}]});
        assert_eq!(
            refusal("session/request_permission", &options),
            json!({"result":{"outcome":{"outcome":"selected","optionId":"no"}}})
        );
        let only_yes = json!({"options":[{"optionId":"yes","kind":"allow_always"}]});
        assert_eq!(
            refusal("session/request_permission", &only_yes),
            json!({"result":{"outcome":{"outcome":"cancelled"}}})
        );
        assert!(refusal("fs/read_text_file", &json!({}))["error"].is_object());
    }

    // Fault: the allowance of an account is used up, seen on 28 December 2026.
    #[test]
    fn a_used_up_allowance_is_a_limit() {
        let words = "Free usage limit reached. Connect a provider to keep going.";
        assert_eq!(refused(words), Trouble::Limit { until: None });
        assert_eq!(refused("Authentication required"), Trouble::SignedOut);
        assert_eq!(
            codex(&[json!({"type":"turn.failed","error":{"message":words}}).to_string()]),
            Err(Trouble::Limit { until: None })
        );
    }
}
