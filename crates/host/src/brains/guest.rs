// Guest send: a zero-cost, text-only message through Kilo Gateway, without an account.
use super::http::{self, Cut, Request, Url};
use crate::agent::{WAIT, WAIT_MEANS, side_by_side, wait_takes};
use crate::store::guest::{Said, Talk};
use sandy_core::agent::Trouble;
use sandy_core::ports::Cancellation;
use serde_json::{Value, json};
use std::io::{self, Read};
use std::time::{Duration, Instant};

/// Names who may get the text: Kilo and the companies in [`ROUTES`]. Another
/// company needs another name, so that the person is asked again.
pub(crate) const OFFER: &str = "kilo-free-text-v1";
const HOST: &str = "ai-gateway.kilo.ai";

struct Route {
    model: &'static str,
    /// As the catalog and the request name the company, and as the answer does.
    provider: &'static str,
    company: &'static str,
}

/// Asked in this order. A free model is often full or out of its shared limit
/// for hours, so the next one is asked when one gives no answer.
const ROUTES: [Route; 4] = [
    Route {
        model: "upstage/solar-mini-4-5-free",
        provider: "upstage",
        company: "Upstage",
    },
    Route {
        model: "prime-intellect/intellect-4:free",
        provider: "primeintellect",
        company: "PrimeIntellect",
    },
    Route {
        model: "nvidia/nemotron-3.5-super-vl:free",
        provider: "nvidia",
        company: "Nvidia",
    },
    Route {
        model: "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free",
        provider: "nvidia",
        company: "Nvidia",
    },
];
const MAX_TEXT: usize = 12_000;
const MAX_REPLY: usize = 65_536;
const CATALOG_LIMIT: u64 = 8 << 20;
const ANSWER_LIMIT: u64 = 1 << 20;
/// The answer comes in one piece. The gateway itself hangs up after a minute of silence.
const PATIENCE: Duration = Duration::from_secs(60);
/// For all of them together.
const TOTAL: Duration = Duration::from_secs(150);

struct Reply {
    status: u16,
    plain_json: bool,
    body: Vec<u8>,
}

/// Sends the message to one free model after the other until one answers, to
/// each at most once and only while the catalog still shows it as free.
pub(crate) fn answer(talk: &Talk, stop: &dyn Cancellation) -> Result<Said, Trouble> {
    let text = &talk.text;
    if text.trim().is_empty() {
        return Err(Trouble::Failed);
    }
    if text.len() > MAX_TEXT {
        return Err(Trouble::TooLong);
    }
    if stop.cancelled() {
        return Err(Trouble::Broken);
    }
    let until = Instant::now() + TOTAL;
    let url = Url::of(HOST, "/api/v1/models");
    let request = Request {
        url: &url,
        body: None,
        bearer: None,
        patience: PATIENCE,
    };
    let catalog = fetch(request, CATALOG_LIMIT, until, stop)?;
    if catalog.status != 200 || !catalog.plain_json {
        return Err(Trouble::BillingUnknown);
    }
    first_answer(&parse(&catalog.body), until, stop, |route| {
        let url = Url::of(HOST, "/api/v1/chat/completions");
        let body = serde_json::to_vec(&request_body(route, talk)).map_err(|_| Trouble::Failed)?;
        let request = Request {
            url: &url,
            body: Some(("application/json", &body)),
            bearer: None,
            patience: PATIENCE,
        };
        let reply = fetch(request, ANSWER_LIMIT, until, stop)?;
        if reply.status == 200 && !reply.plain_json {
            return Err(Trouble::Failed);
        }
        check_answer(route, talk, reply.status, &parse(&reply.body))
    })
}

fn first_answer<T>(
    catalog: &Value,
    until: Instant,
    stop: &dyn Cancellation,
    mut ask: impl FnMut(&Route) -> Result<T, Trouble>,
) -> Result<T, Trouble> {
    let mut last = Trouble::BillingUnknown;
    for route in ROUTES.iter().filter(|route| still_free(catalog, route)) {
        // Last look before the text leaves.
        if stop.cancelled() {
            return Err(Trouble::Broken);
        }
        if Instant::now() >= until {
            break;
        }
        match ask(route) {
            Ok(answer) => return Ok(answer),
            // Something is wrong with "free", so nobody else is asked.
            Err(Trouble::Charged) => return Err(Trouble::Charged),
            Err(trouble) => last = trouble,
        }
    }
    if stop.cancelled() {
        return Err(Trouble::Broken);
    }
    Err(last)
}

fn parse(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap_or_default()
}

fn request_body(route: &Route, talk: &Talk) -> Value {
    let mut messages = Vec::new();
    // First, where every model takes a word that is not the person's.
    if !talk.going.is_empty() {
        let going = talk.going.iter().map(|(seq, words)| {
            let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("{seq}: {words}")
        });
        let note = side_by_side(&going.collect::<Vec<_>>());
        messages.push(json!({"role": "system", "content": note}));
    }
    for (asked, answered) in &talk.earlier {
        messages.push(json!({"role": "user", "content": asked}));
        messages.push(json!({"role": "assistant", "content": answered}));
    }
    messages.push(json!({"role": "user", "content": talk.text}));
    let mut body = json!({
        "model": route.model,
        "stream": false,
        "max_tokens": 4096,
        "provider": {"only": [route.provider], "allow_fallbacks": false,
                     "max_price": {"prompt": 0, "completion": 0}},
        "messages": messages
    });
    if !talk.going.is_empty() {
        body["tools"] = json!([{"type": "function", "function": {
            "name": WAIT, "description": WAIT_MEANS, "parameters": wait_takes()}}]);
    }
    body
}

/// The earlier message the model wants to wait for, when that is all it asks.
fn waits(talk: &Talk, message: &Value) -> Option<i64> {
    let [call] = &message["tool_calls"].as_array()?[..] else {
        return None;
    };
    let function = &call["function"];
    let arguments: Value = serde_json::from_str(function["arguments"].as_str()?).ok()?;
    let task = arguments["task"].as_i64()?;
    (function["name"] == WAIT && talk.going.iter().any(|(seq, _)| *seq == task)).then_some(task)
}

fn still_free(catalog: &Value, route: &Route) -> bool {
    let Some(list) = catalog["data"].as_array() else {
        return false;
    };
    let mut found = list.iter().filter(|model| model["id"] == route.model);
    let (Some(model), None) = (found.next(), found.next()) else {
        return false;
    };
    let Some(prices) = model["pricing"].as_object() else {
        return false;
    };
    // A price per request, picture or search counts as well.
    model["isFree"] == true
        && model["inference_provider_ids"] == json!([route.provider])
        && ["prompt", "completion"]
            .iter()
            .all(|kind| prices.contains_key(*kind))
        && prices.values().all(|price| price == "0")
}

fn charged(value: &Value) -> bool {
    value["usage"]["cost"]
        .as_f64()
        .is_some_and(|cost| cost != 0.0)
}

fn check_answer(route: &Route, talk: &Talk, status: u16, value: &Value) -> Result<Said, Trouble> {
    if status == 429 {
        return Err(Trouble::Crowded { until: None });
    }
    if charged(value) {
        return Err(Trouble::Charged);
    }
    match status {
        200 => {}
        402 => return Err(Trouble::NoCredit),
        500..=599 => return Err(Trouble::Busy { until: None }),
        _ => return Err(Trouble::Failed),
    }
    let free = value["usage"]["cost"].as_f64() == Some(0.0);
    let choices = value["choices"].as_array().filter(|list| list.len() == 1);
    let (true, Some(choices)) = (free, choices) else {
        return Err(Trouble::Failed);
    };
    let (choice, message) = (&choices[0], &choices[0]["message"]);
    let clean = |field: &str| message.get(field).is_none_or(Value::is_null);
    let content = message["content"].as_str().unwrap_or_default();
    let known = value["model"] == route.model
        && value["provider"] == route.company
        && clean("refusal")
        && clean("function_call");
    if !known {
        return Err(Trouble::Failed);
    }
    if let Some(task) = waits(talk, message) {
        return Ok(Said::Wait(task));
    }
    let fine = choice["finish_reason"] == "stop"
        && clean("tool_calls")
        && !content.trim().is_empty()
        && content.len() <= MAX_REPLY;
    if fine {
        Ok(Said::Answer(content.to_owned()))
    } else {
        Err(Trouble::Failed)
    }
}

/// Runs one exchange, cutting it when stopped or when the total wait is over.
fn fetch(
    request: Request,
    limit: u64,
    until: Instant,
    stop: &dyn Cancellation,
) -> Result<Reply, Trouble> {
    let cut = Cut::default();
    std::thread::scope(|scope| {
        let cut = &cut;
        let job = scope.spawn(move || -> io::Result<Reply> {
            let response = http::send(request, cut)?;
            let status = response.status;
            let plain_json = !response.encoded
                && response.location.is_none()
                && response.content_type.to_ascii_lowercase().contains("json");
            let mut body = Vec::new();
            response.body.take(limit + 1).read_to_end(&mut body)?;
            if body.len() as u64 > limit {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(Reply {
                status,
                plain_json,
                body,
            })
        });
        let (mut stopped, mut late) = (false, false);
        while !job.is_finished() {
            if !stopped && !late {
                stopped = stop.cancelled();
                late = Instant::now() > until;
                if stopped || late {
                    cut.cut();
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let done = job.join().map_err(|_| Trouble::Broken)?;
        if stopped {
            return Err(Trouble::Broken);
        }
        done.map_err(|_| Trouble::Offline)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: &Route = &ROUTES[0];

    fn catalog_ok(catalog: &Value) -> bool {
        still_free(catalog, FIRST)
    }

    fn model() -> Value {
        json!({"id": FIRST.model, "isFree": true, "inference_provider_ids": ["upstage"],
               "pricing": {"prompt": "0", "completion": "0"}})
    }

    fn good() -> Value {
        json!({"model": FIRST.model, "provider": "Upstage", "usage": {"cost": 0},
               "choices": [{"finish_reason": "stop",
                            "message": {"role": "assistant", "content": "Hello there"}}]})
    }

    fn talk(going: &[(i64, &str)]) -> Talk {
        Talk {
            earlier: vec![("one".into(), "two".into())],
            going: going.iter().map(|(seq, w)| (*seq, w.to_string())).collect(),
            text: "hi".into(),
        }
    }

    #[test]
    // Owner. Several tasks from one chat: the free AI is told which have no answer yet.
    fn a_request_names_the_tasks_without_an_answer() {
        let body = request_body(FIRST, &talk(&[(4, "Plan three\ndays"), (6, "A letter")]));
        let note = body["messages"][0]["content"].as_str().unwrap();
        assert!(
            note.contains("\n4: Plan three days\n6: A letter\n"),
            "{note}"
        );
        assert_eq!(body["messages"].as_array().unwrap().len(), 4);
        assert_eq!(body["tools"][0]["function"]["name"], WAIT);
    }

    #[test]
    // Misuse. A model can wait only for a task it was told of, and do nothing else.
    fn a_model_waits_only_for_a_task_it_was_told_of() {
        let told = talk(&[(4, "Plan three days")]);
        let ask = |talk: &Talk, name: &str, arguments: &str, times: usize| {
            let call = json!({"id": "a", "type": "function",
                              "function": {"name": name, "arguments": arguments}});
            let mut v = good();
            v["choices"][0]["finish_reason"] = json!("tool_calls");
            v["choices"][0]["message"] =
                json!({"role": "assistant", "content": null, "tool_calls": vec![call; times]});
            check_answer(FIRST, talk, 200, &v)
        };
        assert_eq!(ask(&told, WAIT, r#"{"task":4}"#, 1), Ok(Said::Wait(4)));
        for (talk, name, arguments, times) in [
            (&told, WAIT, r#"{"task":5}"#, 1),
            (&told, WAIT, "4", 1),
            (&told, WAIT, r#"{"task":4}"#, 2),
            (&told, "run_command", r#"{"task":4}"#, 1),
            (&talk(&[]), WAIT, r#"{"task":4}"#, 1),
        ] {
            assert_eq!(ask(talk, name, arguments, times), Err(Trouble::Failed));
        }
    }

    #[test]
    // Owner. Only the talk with the free AI leaves, on a pinned free route.
    fn request_pins_route_and_text() {
        let talk = talk(&[]);
        let body = request_body(FIRST, &talk);
        assert_eq!(
            body["messages"],
            json!([{"role": "user", "content": "one"},
                   {"role": "assistant", "content": "two"},
                   {"role": "user", "content": "hi"}])
        );
        assert_eq!(body["provider"]["only"], json!(["upstage"]));
        assert_eq!(body["provider"]["allow_fallbacks"], false);
        assert_eq!(
            body["provider"]["max_price"],
            json!({"prompt": 0, "completion": 0})
        );
        assert_eq!(body.as_object().unwrap().len(), 4 + 1);
    }

    #[test]
    // Fault. A catalog that drifted, doubled or lost the model sends nothing.
    fn catalog_drift_fails_closed() {
        assert!(catalog_ok(&json!({"data": [model()]})));
        assert!(!catalog_ok(&json!({"data": [model(), model()]})));
        assert!(!catalog_ok(&json!({"data": []})));
        let mut paid = model();
        paid["pricing"]["completion"] = json!("0.000001");
        assert!(!catalog_ok(&json!({"data": [paid]})));
        let mut by_request = model();
        by_request["pricing"]["request"] = json!("0.04");
        assert!(!catalog_ok(&json!({"data": [by_request]})));
        let mut unpriced = model();
        unpriced["pricing"] = json!({"prompt": "0"});
        assert!(!catalog_ok(&json!({"data": [unpriced]})));
        let mut moved = model();
        moved["inference_provider_ids"] = json!(["upstage", "other"]);
        assert!(!catalog_ok(&json!({"data": [moved]})));
        let mut not_free = model();
        not_free["isFree"] = json!(false);
        assert!(!catalog_ok(&json!({"data": [not_free]})));
    }

    struct Pressed(std::cell::Cell<bool>);
    impl Cancellation for Pressed {
        fn cancelled(&self) -> bool {
            self.0.get()
        }
    }

    /// Who was asked, and what came of it.
    fn ask_all(
        left_out: usize,
        press_after: usize,
        replies: &[Result<&str, Trouble>],
    ) -> (Vec<&'static str>, Result<String, Trouble>) {
        let list: Vec<Value> = ROUTES
            .iter()
            .enumerate()
            .filter(|(at, _)| *at != left_out)
            .map(|(_, route)| {
                json!({"id": route.model, "isFree": true,
                       "inference_provider_ids": [route.provider],
                       "pricing": {"prompt": "0", "completion": "0"}})
            })
            .collect();
        let (stop, mut asked) = (Pressed(false.into()), Vec::new());
        let until = Instant::now() + TOTAL;
        let done = first_answer(&json!({"data": list}), until, &stop, |route| {
            asked.push(route.model);
            stop.0.set(asked.len() == press_after);
            replies[asked.len() - 1].map(String::from)
        });
        (asked, done)
    }

    #[test]
    // Fault. The shared limit of one free model was used up for the day, 28 December 2026.
    fn the_next_free_model_answers_when_one_does_not() {
        let models = ROUTES.map(|route| route.model);
        let busy = || Err(Trouble::Busy { until: None });
        let (asked, done) = ask_all(9, 9, &[busy(), Ok("Hello")]);
        assert_eq!(
            (&asked[..], done.unwrap().as_str()),
            (&models[..2], "Hello")
        );
        // One that is no longer free is passed over.
        let (asked, _) = ask_all(0, 9, &[Ok("Hello")]);
        assert_eq!(asked, models[1..2]);
        // Each is asked once, and then the person is told.
        let (asked, done) = ask_all(9, 9, &[busy(), busy(), busy(), busy()]);
        assert_eq!(asked, models);
        assert!(matches!(done, Err(Trouble::Busy { .. })));
        // Nobody else gets the text after a cost or a press of Stop.
        let (asked, done) = ask_all(9, 9, &[Err(Trouble::Charged)]);
        assert_eq!(asked.len(), 1);
        assert!(matches!(done, Err(Trouble::Charged)));
        let (asked, done) = ask_all(9, 1, &[busy()]);
        assert_eq!(asked.len(), 1);
        assert!(matches!(done, Err(Trouble::Broken)));
    }

    #[test]
    // Misuse. Anything but a plain, free, finished answer is refused.
    fn answer_validation() {
        assert_eq!(
            check_answer(FIRST, &talk(&[]), 200, &good()),
            Ok(Said::Answer("Hello there".into()))
        );
        let edit = |path: &str, value: Value| {
            let mut v = good();
            match path {
                "cost" => v["usage"]["cost"] = value,
                "provider" => v["provider"] = value,
                "finish" => v["choices"][0]["finish_reason"] = value,
                "tools" => v["choices"][0]["message"]["tool_calls"] = value,
                _ => v["choices"][0]["message"]["content"] = value,
            }
            check_answer(FIRST, &talk(&[]), 200, &v)
        };
        assert!(matches!(edit("cost", json!(0.01)), Err(Trouble::Charged)));
        assert!(matches!(edit("cost", json!("0")), Err(Trouble::Failed)));
        assert!(matches!(
            edit("provider", json!("Other")),
            Err(Trouble::Failed)
        ));
        assert!(matches!(
            edit("finish", json!("length")),
            Err(Trouble::Failed)
        ));
        assert!(matches!(edit("tools", json!([])), Err(Trouble::Failed)));
        assert!(matches!(
            edit("content", json!("  \n")),
            Err(Trouble::Failed)
        ));
        assert!(matches!(
            edit("content", json!("x".repeat(MAX_REPLY + 1))),
            Err(Trouble::Failed)
        ));
        assert!(matches!(
            check_answer(FIRST, &talk(&[]), 429, &json!({})),
            Err(Trouble::Crowded { until: None })
        ));
        assert!(matches!(
            check_answer(FIRST, &talk(&[]), 500, &json!({"usage": {"cost": 1}})),
            Err(Trouble::Charged)
        ));
    }
}
