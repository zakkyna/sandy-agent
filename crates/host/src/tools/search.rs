//! Searching the web, at companies that ask for no key and no account.
use super::web::{self, Halt, Network, Outgoing, one_line, seen};
use crate::brains::http::Cut;
use sandy_core::agent::{Outcome, Page, Web};
use sandy_core::policy::address::{Address, invisible};
use sandy_core::ports::Cancellation;
use serde_json::{Value, json};
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(crate) const NAME: &str = "search_web";
/// The companies that get the words, in the order they are asked. The person is
/// told exactly these names, and a yes holds for these alone.
pub(crate) const READERS: [&str; 2] = ["Parallel", "Exa"];
/// The host of each of [`READERS`].
const HOSTS: [&str; 2] = ["search.parallel.ai", "mcp.exa.ai"];
const MOST_WORDS: usize = 200;
/// How long one company may take.
const TIME: Duration = Duration::from_secs(12);
/// How long a company that failed is left alone, unless it names a time, and
/// the longest time it may name.
const REST: u64 = 15 * 60;
const LONGEST_REST: u64 = 60 * 60;
const MOST_RESULTS: usize = 8;
/// Characters of one result, and of all of them.
const EXCERPT: usize = 1200;
const ALL: usize = 10_000;
const UNAVAILABLE: &str = "Search is not available now. Say that you could not look this up. Do not give figures from memory as today's.";

/// Until when each of [`READERS`] is not asked. Kept in memory only.
pub(super) type Resting = Mutex<[Option<Instant>; 2]>;

/// The words as they are shown to the person and sent: on one line, with nothing
/// in them that cannot be seen.
pub(super) fn tidied(words: &str) -> Result<String, String> {
    let seen: String = words
        .chars()
        .filter(|c| c.is_whitespace() || !invisible(*c))
        .collect();
    let words = seen.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return Err("words is empty.".into());
    }
    if words.chars().count() > MOST_WORDS {
        return Err(format!("words has at most {MOST_WORDS} characters."));
    }
    Ok(words)
}

/// One result as a company names it.
#[derive(Default)]
struct Hit {
    url: String,
    title: String,
    date: String,
    excerpt: String,
}

/// The call of the search tool of a company, with the words and nothing else.
fn request(company: usize, words: &str) -> Value {
    let (tool, arguments) = if company == 0 {
        (
            "web_search",
            json!({"objective": words, "search_queries": [words]}),
        )
    } else {
        let arguments = json!({"query": words, "objective": words, "numResults": MOST_RESULTS});
        ("web_search_exa", arguments)
    };
    json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
           "params": {"name": tool, "arguments": arguments}})
}

/// The text a tool answered with, from plain JSON or from a stream of events.
fn answer(body: &str) -> Option<String> {
    let message = |text: &str| {
        serde_json::from_str::<Value>(text)
            .ok()
            .filter(|found| found.get("result").is_some() || found.get("error").is_some())
    };
    let found = message(body).or_else(|| {
        body.lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .find_map(|line| message(line.trim()))
    })?;
    let result = &found["result"];
    if result["isError"] == true {
        return None;
    }
    result["content"][0]["text"].as_str().map(String::from)
}

/// Parallel gives its results as JSON.
fn parallel(text: &str) -> Option<Vec<Hit>> {
    let found: Value = serde_json::from_str(text).ok()?;
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let hits = found["results"].as_array()?.iter().map(|result| Hit {
        url: text(&result["url"]),
        title: text(&result["title"]),
        date: text(&result["publish_date"]),
        excerpt: result["excerpts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n"),
    });
    Some(hits.collect())
}

/// Exa gives its results as text: "Title:" and "URL:" lines, the excerpt after
/// "Highlights:", and a line of dashes between two results.
fn exa(text: &str) -> Option<Vec<Hit>> {
    let lines: Vec<&str> = text.lines().collect();
    let begins = |at: &usize| {
        let before = lines[..*at]
            .iter()
            .rev()
            .find(|line| !line.trim().is_empty());
        lines[*at].starts_with("Title: ")
            && lines
                .get(at + 1)
                .is_some_and(|line| line.starts_with("URL: "))
            && before.is_none_or(|line| *line == "---")
    };
    let starts: Vec<usize> = (0..lines.len()).filter(begins).collect();
    if starts.is_empty() {
        return None;
    }
    let ends = starts.iter().skip(1).copied().chain([lines.len()]);
    let hits = starts.iter().zip(ends).map(|(&start, end)| {
        let mut hit = Hit::default();
        let mut block = lines[start..end].iter();
        for line in block.by_ref() {
            let value = |name: &str| {
                let value = line.strip_prefix(name)?.trim();
                Some(if value == "N/A" { "" } else { value }.to_owned())
            };
            if let Some(title) = value("Title:") {
                hit.title = title;
            } else if let Some(url) = value("URL:") {
                hit.url = url;
            } else if let Some(date) = value("Published:") {
                hit.date = date;
            } else if matches!(*line, "Highlights:" | "Text:") {
                break;
            }
        }
        let excerpt = block.copied().collect::<Vec<_>>().join("\n");
        let excerpt = excerpt.trim();
        hit.excerpt = excerpt.strip_suffix("\n---").unwrap_or(excerpt).to_owned();
        hit
    });
    Some(hits.collect())
}

/// Asks one company. The error is how long it says to leave it alone.
fn ask(
    network: &dyn Network,
    company: usize,
    words: &str,
    cut: &Cut,
) -> Result<Vec<Hit>, Option<u64>> {
    let body = request(company, words).to_string();
    let outgoing = Outgoing {
        number: None,
        host: HOSTS[company],
        path: "/mcp",
        body: Some(body.as_bytes()),
        accept: "application/json, text/event-stream",
    };
    if cut.is_cut() {
        return Err(None);
    }
    let response = network.send(&outgoing, cut).map_err(|_| None)?;
    if response.status != 200 || response.encoded {
        return Err(response.retry_after);
    }
    let mut bytes = Vec::new();
    response
        .body
        .take(2_000_000)
        .read_to_end(&mut bytes)
        .map_err(|_| None)?;
    let text = answer(&String::from_utf8_lossy(&bytes)).ok_or(None)?;
    let hits = if company == 0 {
        parallel(&text)
    } else {
        exa(&text)
    };
    hits.ok_or(None)
}

/// How long a company rests after it failed.
fn rest(named: Option<u64>) -> Duration {
    Duration::from_secs(named.map_or(REST, |seconds| seconds.min(LONGEST_REST)))
}

/// What the brain gets of the results, and their addresses and titles. A result
/// whose address cannot be opened is left out.
fn told(hits: &[Hit]) -> (String, Vec<Page>) {
    let mut text = web::WARNING.to_owned();
    let mut length = text.chars().count();
    let mut pages: Vec<Page> = Vec::new();
    for hit in hits {
        let Ok(address) = Address::parse(&hit.url) else {
            continue;
        };
        if pages.len() == MOST_RESULTS {
            break;
        }
        if pages.iter().any(|page| page.address == address.text()) {
            continue;
        }
        let title = one_line(&hit.title, 200);
        let date = one_line(&hit.date, 40);
        let excerpt: String = seen(&hit.excerpt).trim().chars().take(EXCERPT).collect();
        let date = if date.is_empty() {
            date
        } else {
            format!("Date: {date}")
        };
        let lines: Vec<&str> = [title.as_str(), &date, &excerpt]
            .into_iter()
            .filter(|line| !line.is_empty())
            .collect();
        let block = web::wrapped(address.text(), &lines.join("\n"));
        length += block.chars().count() + 2;
        if length > ALL {
            break;
        }
        text.push_str("\n\n");
        text.push_str(&block);
        pages.push(Page {
            address: address.text().to_owned(),
            title: if title.is_empty() {
                address.host().to_owned()
            } else {
                title
            },
        });
    }
    if pages.is_empty() {
        text = "The search found nothing. Try other words.".into();
    }
    (text, pages)
}

/// Sends the tidied `words`, and nothing else, to the first of [`READERS`] that
/// answers. `failed` in the outcome's `web` says that none of them gave results,
/// also when none was asked because both had just failed.
pub(super) fn search_web(
    network: &Arc<dyn Network>,
    resting: &Resting,
    words: &str,
    stop: &dyn Cancellation,
) -> Result<Outcome, String> {
    if stop.cancelled() {
        return Err("Stopped.".into());
    }
    let mut web = Web {
        words: Some(words.to_owned()),
        failed: true,
        ..Web::default()
    };
    let mut text = UNAVAILABLE.to_owned();
    for (company, name) in READERS.iter().enumerate() {
        let until = resting.lock().unwrap()[company];
        if until.is_some_and(|until| Instant::now() < until) {
            continue;
        }
        web.asked.push((*name).to_owned());
        let (network, words) = (network.clone(), words.to_owned());
        let found = web::within(TIME, stop, move |cut| ask(&*network, company, &words, cut));
        let named = match found {
            Ok(Ok(hits)) => {
                (text, web.pages) = told(&hits);
                web.failed = false;
                // A page can write into its excerpt what looks like more results
                // in the text of the second company. So all of it is material
                // alone: no address in it counts as known.
                if company != 0 && !web.pages.is_empty() {
                    web.pages.clear();
                    text.push_str(
                        "\n\nBefore one of these pages is opened, the person is asked first.",
                    );
                }
                break;
            }
            Err(Halt::Stopped) => {
                text = "Stopped.".into();
                break;
            }
            Ok(Err(named)) => named,
            Err(Halt::Late) => None,
        };
        resting.lock().unwrap()[company] = Some(Instant::now() + rest(named));
    }
    // Also when both rest and none was asked: the person is told of it.
    Ok(web::done(text, web))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fault: a company that is full names when to come back, maybe next week.
    #[test]
    fn a_company_rests_as_long_as_it_says_and_at_most_an_hour() {
        let minutes = |m: u64| Duration::from_secs(m * 60);
        assert_eq!(rest(None), minutes(15));
        assert_eq!(rest(Some(30)), Duration::from_secs(30));
        assert_eq!(rest(Some(600_000)), minutes(60));
    }
}
