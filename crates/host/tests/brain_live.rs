//! A try against a real server, run by hand:
//! SANDY_BRAIN_URL=http://127.0.0.1:PORT cargo test -p sandy-host --test brain_live -- --ignored --nocapture
use sandy_core::agent::{Brain, Entry, Outcome, ToolSpec};
use sandy_core::policy::gate::Kind;
use sandy_core::ports::Cancellation;
use sandy_host::brains::{Connection, Simulation};
use serde_json::json;

struct Never;
impl Cancellation for Never {
    fn cancelled(&self) -> bool {
        false
    }
}

// Use: a person asks about a file, the model reads it and answers from it.
#[test]
#[ignore = "needs a model server on this computer"]
fn a_real_model_calls_a_tool_and_reads_what_came_of_it() {
    let url = std::env::var("SANDY_BRAIN_URL").expect("SANDY_BRAIN_URL");
    let folder = tempfile::tempdir().unwrap();
    let brain =
        Connection::simulated(folder.path(), Simulation::Local, &url, Box::new(|| {})).unwrap();
    let tools = [ToolSpec {
        name: "read_file".into(),
        description: "Returns the text of files the person attached.".into(),
        parameters: json!({"type":"object","properties":{"paths":{"type":"array",
            "items":{"type":"string"}}},"required":["paths"]}),
        kind: Kind::Read,
    }];
    let rules = "You are Sandy. Use the tools to read files before answering. Answer briefly.";
    let mut talk = vec![Entry::Person {
        text: "How much is the bill? Read the file first.".into(),
        files: vec!["attached/bill.txt".into()],
    }];
    let first = brain
        .next(rules, &talk, &tools, &Never)
        .expect("first step");
    println!(
        "first step: say {:?}, calls {:?}, used {:?}",
        first.say, first.calls, first.used
    );
    println!("kept: {:?}", first.keep);
    assert_eq!(
        first.calls.first().map(|c| c.tool.as_str()),
        Some("read_file")
    );

    talk.push(Entry::Said {
        text: first.say,
        files: vec![],
        keep: first.keep,
    });
    for call in &first.calls {
        talk.push(Entry::Call(call.clone()));
        talk.push(Entry::Outcome {
            call: call.id.clone(),
            outcome: Outcome::Done {
                text: "Invoice 7. Total to pay: 4815 euro.".into(),
                pictures: vec![],
                unread: vec![],
                web: None,
                made: vec![],
            },
        });
    }
    let second = brain
        .next(rules, &talk, &tools, &Never)
        .expect("second step");
    println!(
        "second step: say {:?}, calls {:?}, used {:?}",
        second.say, second.calls, second.used
    );
    assert!(
        second.say.replace(['.', ','], "").contains("4815"),
        "{}",
        second.say
    );

    // The next message: the earlier answer, a word from Sandy and a new question.
    talk.push(Entry::Said {
        text: second.say,
        files: vec![],
        keep: None,
    });
    talk.push(Entry::Sandy("This was stopped.".into()));
    talk.push(Entry::Person {
        text: "Say the amount again, digits only.".into(),
        files: vec![],
    });
    let third = brain
        .next(rules, &talk, &tools, &Never)
        .expect("third step");
    println!("third step: say {:?}, calls {:?}", third.say, third.calls);
}
