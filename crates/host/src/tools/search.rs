//! Searching the web.
use sandy_core::agent::Outcome;
use sandy_core::policy::address::invisible;
use sandy_core::ports::Cancellation;

pub(super) const NAME: &str = "search_web";
/// The companies that get the words, in the order they are asked. The person is
/// told exactly these names, and a yes holds for these alone.
#[expect(dead_code, reason = "the first question and the menu will name them")]
pub(crate) const READERS: [&str; 2] = ["Parallel", "Exa"];
const MOST_WORDS: usize = 200;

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

/// Sends the tidied `words`, and nothing else, to the first of [`READERS`] that
/// answers. An error means that nothing was sent. After that it is
/// `Outcome::Done`, with `failed` in its `web` when none of them gave results.
pub(super) fn search_web(_words: &str, _stop: &dyn Cancellation) -> Result<Outcome, String> {
    Err("Searching the web is not available yet.".into())
}
