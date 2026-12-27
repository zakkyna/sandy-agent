//! The adapter against a pretend maker on this computer.
#[path = "common/maker.rs"]
mod maker;

use maker::{Maker, Reply, events};
use sandy_core::agent::{Brain, Call, Entry, Outcome, Picture, Step, ToolSpec, Trouble};
use sandy_core::policy::gate::Kind;
use sandy_core::ports::Cancellation;
use sandy_core::protocol::Pace;
use sandy_core::protocol_chat::{BrainMaker, BrainState};
use sandy_host::brains::{Connection, Simulation};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

struct Stop(AtomicBool);
impl Cancellation for Stop {
    fn cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

fn open(url: &str) -> (tempfile::TempDir, Connection) {
    let folder = tempfile::tempdir().unwrap();
    let brain =
        Connection::simulated(folder.path(), Simulation::Local, url, Box::new(|| {})).unwrap();
    (folder, brain)
}

fn tool() -> ToolSpec {
    ToolSpec {
        name: "read_file".into(),
        description: "Reads files.".into(),
        parameters: json!({"type":"object","properties":{"paths":{"type":"array","items":{"type":"string"}}}}),
        kind: Kind::Read,
    }
}

fn person(text: &str) -> Entry {
    Entry::Person {
        text: text.into(),
        files: vec!["attached/bill.pdf".into()],
    }
}

fn ask(brain: &Connection, talk: &[Entry]) -> Result<Step, Trouble> {
    brain.next("Be Sandy.", talk, &[tool()], &Stop(AtomicBool::new(false)))
}

fn answer(text: &str) -> Value {
    json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]})
}

// Use: a person asks about an attached file and gets words back.
#[test]
fn a_request_goes_out_whole_and_an_answer_comes_back() {
    let maker = Maker::serve(|_| Reply::Events(events(&[answer("Due Friday.")], 9, 3)));
    let (_folder, brain) = open(&maker.url);
    assert_eq!(
        brain.state(),
        BrainState::Ready {
            with: BrainMaker::Test,
            free: None
        }
    );
    let talk = [
        person("When is it due?"),
        Entry::Said {
            text: "Here.".into(),
            files: vec!["results/a.pdf".into()],
            keep: None,
        },
        Entry::Sandy("This was stopped.".into()),
    ];
    let step = ask(&brain, &talk).unwrap();
    assert_eq!((step.say.as_str(), step.calls.len()), ("Due Friday.", 0));
    assert_eq!((step.used.input, step.used.output, step.keep), (9, 3, None));

    let sent = maker.requests().remove(0);
    assert_eq!(
        (sent.path.as_str(), sent.bearer.clone()),
        ("/v1/responses", None)
    );
    let body = sent.json();
    assert_eq!(body["instructions"], "Be Sandy.");
    assert_eq!(
        (&body["store"], &body["stream"]),
        (&json!(false), &json!(true))
    );
    // The preview refuses these fields.
    for field in [
        "max_output_tokens",
        "temperature",
        "previous_response_id",
        "metadata",
    ] {
        assert!(body.get(field).is_none(), "{field}");
    }
    assert_eq!(maker::flat_tools(&body), ["read_file"]);
    let input = body["input"].as_array().unwrap();
    assert_eq!(input[0]["role"], "user");
    assert_eq!(
        input[0]["content"][0]["text"],
        "When is it due?\n\nAttached files: attached/bill.pdf"
    );
    // The files are Sandy's note, not words of the assistant's: it would copy
    // them into its answers.
    assert_eq!(input[1]["role"], "assistant");
    assert_eq!(input[1]["content"][0]["text"], "Here.");
    assert_eq!(input[2]["role"], "user");
    let note = input[2]["content"][0]["text"].as_str().unwrap();
    assert!(note.contains("results/a.pdf"), "{note}");
    // The templates of local models take a system message only at the start,
    // so a program on this computer hears Sandy as a user.
    assert_eq!(input[3]["role"], "user");
}

// Fault: a free model ends its answers with the line of files the program had
// put under its earlier ones. Nothing but the answer is the assistant's, also
// when it is sent back as its maker kept it, and when it said nothing.
#[test]
fn a_list_of_files_is_never_in_the_assistants_words() {
    let maker = Maker::serve(|_| Reply::Events(events(&[answer("ok")], 1, 1)));
    let (_folder, brain) = open(&maker.url);
    let said = |text: &str, keep: Option<String>| Entry::Said {
        text: text.into(),
        files: vec!["results/b.csv".into()],
        keep,
    };
    for entry in [
        said("", None),
        said("Done.", Some(json!([answer("Done.")]).to_string())),
    ] {
        ask(&brain, &[person("Make it"), entry, person("Again")]).unwrap();
        let input = maker.requests().pop().unwrap().json()["input"].clone();
        let (note, own): (Vec<_>, Vec<_>) = input
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item.to_string().contains("results/b.csv"))
            .partition(|item| item["role"] == "user");
        assert_eq!((note.len(), own.len()), (1, 0), "{input}");
    }
}

// Use: Sandy reads a picture for the person. What the model thought and asked
// goes back unchanged, once, with the outcome after it.
#[test]
fn a_call_goes_back_with_its_reasoning_and_its_picture() {
    let reasoning =
        json!({"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"sealed"});
    let call = json!({"type":"function_call","id":"fc_1","call_id":"c1","name":"read_file",
        "arguments":"{\"paths\":[\"attached/bill.pdf\"]}"});
    let first = [reasoning.clone(), call.clone()];
    let turn = std::sync::atomic::AtomicUsize::new(0);
    let maker = Maker::serve(move |_| match turn.fetch_add(1, Ordering::SeqCst) {
        0 => Reply::Events(events(&first, 1, 1)),
        _ => Reply::Events(events(&[answer("42")], 1, 1)),
    });
    let (_folder, brain) = open(&maker.url);
    let step = ask(&brain, &[person("Read it")]).unwrap();
    assert_eq!(
        step.calls,
        [Call {
            id: "c1".into(),
            tool: "read_file".into(),
            arguments: json!({"paths":["attached/bill.pdf"]}),
        }]
    );
    let talk = [
        person("Read it"),
        Entry::Said {
            text: step.say,
            files: vec![],
            keep: step.keep,
        },
        Entry::Call(step.calls[0].clone()),
        Entry::Outcome {
            call: "c1".into(),
            outcome: Outcome::Done {
                text: "page 1".into(),
                pictures: vec![Picture {
                    name: "attached/bill.pdf, page 1".into(),
                    media_type: "image/png".into(),
                    bytes: b"abc".to_vec(),
                }],
                unread: vec![],
                web: None,
                made: vec![],
            },
        },
    ];
    assert_eq!(ask(&brain, &talk).unwrap().say, "42");
    let input = maker.requests()[1].json()["input"].clone();
    assert_eq!(input[1], reasoning);
    assert_eq!(input[2], call);
    assert_eq!(input[3]["type"], "function_call_output");
    assert_eq!(input[3]["call_id"], "c1");
    assert_eq!(
        input[3]["output"],
        json!([{"type":"input_text","text":"page 1"},
               {"type":"input_text","text":"Picture: attached/bill.pdf, page 1"},
               {"type":"input_image","image_url":"data:image/png;base64,YWJj"}])
    );
    assert_eq!(input.as_array().unwrap().len(), 4);
}

// Fault: the program was updated or the step was stored without what the maker
// kept. The call is written anew. Arguments that could not be read are not sent
// back: a server that reads them would refuse the whole talk.
#[test]
fn a_call_without_kept_items_is_written_from_the_journal() {
    let maker = Maker::serve(|_| Reply::Events(events(&[answer("ok")], 1, 1)));
    let (_folder, brain) = open(&maker.url);
    let talk = [
        person("Read it"),
        Entry::Call(Call {
            id: "c1".into(),
            tool: "read_file".into(),
            arguments: Value::String("{broken".into()),
        }),
        Entry::Outcome {
            call: "c1".into(),
            outcome: Outcome::Refused("Not done.".into()),
        },
    ];
    ask(&brain, &talk).unwrap();
    let input = maker.requests()[0].json()["input"].clone();
    assert_eq!(
        input[1],
        json!({"type":"function_call","call_id":"c1","name":"read_file","arguments":"{}"})
    );
    assert_eq!(input[2]["output"], "Not done.");
}

// Fault: the network drops, a limit is reached, the server is down, the chat is
// too long, or the answer is cut before it is complete.
#[test]
fn every_failure_is_one_trouble() {
    let error = |code: &str| json!({"error":{"code":code}});
    let half = vec![json!({"type":"response.output_item.done","item":answer("half")})];
    let cases: Vec<(Box<dyn Fn() -> Reply + Send + Sync>, Trouble)> = vec![
        (
            Box::new(move || Reply::Json(401, error("x"))),
            Trouble::SignedOut,
        ),
        (
            Box::new(move || Reply::Json(503, json!({"detail":"later"}))),
            Trouble::Failed,
        ),
        (
            Box::new(move || Reply::Json(429, error("x"))),
            Trouble::Limit { until: None },
        ),
        (
            Box::new(move || Reply::Json(400, error("context_length_exceeded"))),
            Trouble::TooLong,
        ),
        (
            Box::new(move || {
                Reply::Json(
                    400,
                    json!({"error":{"type":"exceed_context_size_error","code":400}}),
                )
            }),
            Trouble::TooLong,
        ),
        (
            Box::new(move || Reply::Json(400, error("nonsense"))),
            Trouble::Broken,
        ),
        (
            Box::new(move || Reply::Events(half.clone())),
            Trouble::Failed,
        ),
        (
            Box::new(|| Reply::Raw("HTTP/1.1 200 OK\r\nContent-Length: 999\r\n\r\ndata: {".into())),
            Trouble::Failed,
        ),
        (
            Box::new(|| {
                Reply::Events(vec![
                    json!({"type":"response.failed","response":{"error":{"code":"subscription_sharing_usage_limit_exceeded"}}}),
                ])
            }),
            Trouble::Limit { until: None },
        ),
        (
            Box::new(|| Reply::Events(vec![json!({"type":"error","code":"server_error"})])),
            Trouble::Failed,
        ),
        // The request went out, and the connection ended without an answer.
        (Box::new(|| Reply::Raw(String::new())), Trouble::Failed),
    ];
    for (at, (reply, expected)) in cases.into_iter().enumerate() {
        let maker = Maker::serve(move |_| reply());
        let (_folder, brain) = open(&maker.url);
        assert_eq!(ask(&brain, &[person("Hi")]), Err(expected), "case {at}");
    }
    let maker = Maker::start([Err(Trouble::Limit { until: None })]);
    let (_folder, brain) = open(&maker.url);
    let Err(Trouble::Limit { until: Some(until) }) = ask(&brain, &[person("Hi")]) else {
        panic!("a limit with its time");
    };
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    assert!(until.0 > now + 50_000 && until.0 <= now + 60_000);
    let (_folder, brain) = open("http://127.0.0.1:1");
    assert_eq!(ask(&brain, &[person("Hi")]), Err(Trouble::Offline));
}

// Fault: the reply stops before its end, or says nothing. What arrived is kept
// and marked, so that no call of it runs. One cut off by a content filter is a
// refusal.
#[test]
fn a_cut_off_or_empty_reply_is_a_step() {
    let call = json!({"type":"function_call","call_id":"c1","name":"read_file",
        "status":"incomplete","arguments":"{\"paths\":[\"att"});
    let ended = |reason: &str| {
        json!({"type":"response.incomplete","response":{"status":"incomplete",
            "incomplete_details":{"reason":reason},"output":[answer("I will"), call]}})
    };
    let event = ended("max_output_tokens");
    let maker = Maker::serve(move |_| Reply::Events(vec![event.clone()]));
    let (_folder, brain) = open(&maker.url);
    let step = ask(&brain, &[person("Hi")]).unwrap();
    assert_eq!(
        (step.cut, step.say.as_str(), step.keep),
        (true, "I will", None)
    );
    assert_eq!(step.calls[0].arguments, json!({}));

    let event = ended("content_filter");
    let maker = Maker::serve(move |_| Reply::Events(vec![event.clone()]));
    let (_folder, brain) = open(&maker.url);
    assert_eq!(ask(&brain, &[person("Hi")]), Err(Trouble::Blocked));

    let maker = Maker::serve(|_| Reply::Events(events(&[], 1, 0)));
    let (_folder, brain) = open(&maker.url);
    let step = ask(&brain, &[person("Hi")]).unwrap();
    assert!(step.say.is_empty() && step.calls.is_empty());
}

// Use: the person presses Stop while the model is still writing.
#[test]
fn stop_cuts_the_connection_at_once() {
    let (left, gone) = std::sync::mpsc::channel();
    let maker =
        Maker::serve(move |_| Reply::Hold(vec![json!({"type":"response.created"})], left.clone()));
    let (_folder, brain) = open(&maker.url);
    let stop = std::sync::Arc::new(Stop(AtomicBool::new(false)));
    let press = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        press.0.store(true, Ordering::SeqCst);
    });
    let started = Instant::now();
    assert!(brain.next("", &[person("Hi")], &[], stop.as_ref()).is_err());
    assert!(started.elapsed() < Duration::from_millis(1300));
    gone.recv_timeout(Duration::from_secs(1))
        .expect("the server sees the connection end");
}

// Misuse: the test harness is pointed at a remote service.
#[test]
fn a_brain_address_off_this_computer_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    for url in [
        "http://example.com:8080",
        "https://127.0.0.1:8080",
        "http://localhost:8080",
        "http://127.0.0.2:8080",
        "http://127.0.0.1.example.com",
        "http://127.0.0.1@example.com",
        "http://127.0.0.1:8080@example.com",
        "http://[::2]:8080",
        "http://127.0.0.1:8080/elsewhere",
        "",
    ] {
        assert!(
            Connection::simulated(folder.path(), Simulation::Local, url, Box::new(|| {})).is_err(),
            "{url}"
        );
    }
    for url in ["http://127.0.0.1:8080", "http://[::1]:8080/"] {
        assert!(
            Connection::simulated(folder.path(), Simulation::Local, url, Box::new(|| {})).is_ok(),
            "{url}"
        );
    }
}

// Use: a person asks for a long table, which arrives as one long line.
#[test]
fn a_long_file_in_one_call_arrives() {
    let long = "a long row,123\n".repeat(14_000);
    let step = Step {
        calls: vec![Call {
            id: "c1".into(),
            tool: "read_file".into(),
            arguments: json!({"text":long}),
        }],
        ..Step::default()
    };
    let maker = Maker::start([Ok(step)]);
    let (_folder, brain) = open(&maker.url);
    let step = ask(&brain, &[person("A long table")]).unwrap();
    assert_eq!(step.calls[0].arguments["text"], long);
}

/// The step of a model that asks for `name` with these arguments as they came.
fn asked(name: &str, arguments: &str) -> (tempfile::TempDir, Connection, Maker, Step) {
    let call = json!({"type":"function_call","call_id":"c1","name":name,"arguments":arguments});
    let maker = Maker::serve(move |_| Reply::Events(events(std::slice::from_ref(&call), 1, 1)));
    let (folder, brain) = open(&maker.url);
    let step = ask(&brain, &[person("Do it")]).unwrap();
    (folder, brain, maker, step)
}

// Fault: a weak model breaks the text of a program or a file: raw line breaks
// and tabs, a backslash too few, or the arguments packed twice. Where only one
// meaning is possible it is mended, and the mended call is what goes back.
#[test]
fn a_call_with_one_possible_meaning_is_mended() {
    let cases = [
        ("{\"paths\":[\"a\nb\tc\"]}", json!({"paths":["a\nb\tc"]})),
        (
            r#"{"paths":["C:\Users\x"]}"#,
            json!({"paths":["C:\\Users\\x"]}),
        ),
        (r#"{"paths":["\u00e9 \uZZ"]}"#, json!({"paths":["é \\uZZ"]})),
        (r#""{\"paths\":[\"a\"]}""#, json!({"paths":["a"]})),
        ("", json!({})),
    ];
    for (sent, meant) in cases {
        let (_folder, brain, maker, step) = asked("read_file", sent);
        assert_eq!(step.calls[0].arguments, meant, "{sent}");
        assert!(!step.cut, "{sent}");
        let talk = [
            person("Do it"),
            Entry::Said {
                text: step.say,
                files: vec![],
                keep: step.keep,
            },
            Entry::Call(step.calls[0].clone()),
            Entry::Outcome {
                call: "c1".into(),
                outcome: Outcome::Refused("No.".into()),
            },
        ];
        ask(&brain, &talk).unwrap();
        let back = maker.requests()[1].json()["input"][1]["arguments"].clone();
        let back: Value = serde_json::from_str(back.as_str().unwrap()).unwrap();
        assert_eq!(back, meant, "{sent}");
    }
}

// Fault: the arguments stop before their end, in an answer that says it is
// whole. Nothing of them is guessed.
#[test]
fn arguments_that_stop_short_make_a_cut_off_reply() {
    for sent in [r#"{"paths":["att"#, r#"{"paths":["a"]"#, "{\"text\":\"a\nb"] {
        let (_folder, _brain, _maker, step) = asked("read_file", sent);
        assert!(step.cut, "{sent}");
        assert_eq!(step.calls[0].arguments, json!({}), "{sent}");
    }
    let (_folder, _brain, _maker, step) = asked("read_file", "{paths: a}");
    assert!(!step.cut);
    assert_eq!(step.calls[0].arguments, Value::String("{paths: a}".into()));
}

// Fault: a model spells the name of a tool in another way. A name that is only
// like one is left as it is: it may mean another tool.
#[test]
fn another_spelling_of_a_tool_is_that_tool() {
    for name in ["functions.read_file", "ReadFile", "read-file", "Read File"] {
        let (_folder, _brain, _maker, step) = asked(name, "{}");
        assert_eq!(step.calls[0].tool, "read_file", "{name}");
    }
    for name in ["read_files", "read", "file_read", "functions.write_file"] {
        let (_folder, _brain, _maker, step) = asked(name, "{}");
        assert_eq!(step.calls[0].tool, name);
    }
}

/// The replies of a recorded exchange with OpenRouter, as they arrived.
fn recorded(exchange: &str) -> Vec<String> {
    let exchange: Value = serde_json::from_str(exchange).unwrap();
    exchange["interactions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            let body = one["response"]["body"].as_str().unwrap();
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
        })
        .collect()
}

// Use: what OpenRouter really sends on the route the free models are asked on:
// a call that arrives in pieces, then words after its outcome.
#[test]
fn recorded_replies_of_openrouter_are_read() {
    let mut replies = recorded(include_str!(
        "fixtures/openrouter-responses/continues-a-tool-call.json"
    ));
    replies.extend(recorded(include_str!(
        "fixtures/openrouter-responses/streams-text.json"
    )));
    let turn = std::sync::atomic::AtomicUsize::new(0);
    let maker =
        Maker::serve(move |_| Reply::Raw(replies[turn.fetch_add(1, Ordering::SeqCst)].clone()));
    let (_folder, brain) = open(&maker.url);
    let first = ask(&brain, &[person("What is the weather in Paris?")]).unwrap();
    assert_eq!(first.calls[0].tool, "get_weather");
    assert_eq!(first.calls[0].arguments, json!({"city":"Paris"}));
    assert!(!first.cut && first.used.input > 0);
    let talk = [
        person("What is the weather in Paris?"),
        Entry::Said {
            text: first.say,
            files: vec![],
            keep: first.keep,
        },
        Entry::Call(first.calls[0].clone()),
        Entry::Outcome {
            call: first.calls[0].id.clone(),
            outcome: Outcome::Refused("Sunny.".into()),
        },
    ];
    let second = ask(&brain, &talk).unwrap();
    assert!(
        second.say.starts_with("Paris is currently sunny"),
        "{}",
        second.say
    );
    assert_eq!(ask(&brain, &talk).unwrap().say, "OK");
}

// Use: the same recorded replies. The words given while they come are the words
// of the step, and a call has none.
#[test]
fn the_words_of_recorded_replies_are_those_of_their_steps() {
    let mut replies = recorded(include_str!(
        "fixtures/openrouter-responses/continues-a-tool-call.json"
    ));
    replies.extend(recorded(include_str!(
        "fixtures/openrouter-responses/streams-text.json"
    )));
    let turn = std::sync::atomic::AtomicUsize::new(0);
    let maker =
        Maker::serve(move |_| Reply::Raw(replies[turn.fetch_add(1, Ordering::SeqCst)].clone()));
    let (_folder, brain) = open(&maker.url);
    let stop = Stop(AtomicBool::new(false));
    let mut told = Vec::new();
    for _ in 0..3 {
        let given = std::sync::Mutex::new(String::new());
        let note = |words: Option<&str>| given.lock().unwrap().push_str(words.unwrap_or_default());
        let talk = [person("What is the weather in Paris?")];
        let step = brain
            .next_at(Pace::Quick, "Be Sandy.", &talk, &[], &stop, &note)
            .unwrap();
        let given = given.into_inner().unwrap();
        assert_eq!(given, step.say);
        told.push(given);
    }
    assert_eq!(told, ["", "Paris is currently sunny and 22°C.", "OK"]);
}
