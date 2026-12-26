//! The answer while it is written. It is held in memory alone and no log ever
//! has it. Only when the person presses Stop are the words shown so far stored,
//! with the stopped job, and the AI is never given them.
use crate::agent::{INNER, alone, as_seen, inner_but, is_path};
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Default)]
pub(crate) struct Writing(Mutex<Option<Words>>);

struct Words {
    work: String,
    /// The pieces of the answer from replies that broke off.
    before: Vec<String>,
    now: String,
    /// Every path of a file of the job, with the name the person sees.
    seen: Vec<(String, String)>,
}

impl Writing {
    fn lock(&self) -> MutexGuard<'_, Option<Words>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A reply is awaited. What an earlier one said is gone, but for the pieces
    /// `before`.
    pub fn begin(&self, work: &str, before: Vec<String>, seen: Vec<(String, String)>) {
        *self.lock() = Some(Words {
            work: work.into(),
            before,
            now: String::new(),
            seen,
        });
    }

    /// More words, or None when those of this reply do not count after all.
    pub fn add(&self, words: Option<&str>) {
        if let Some(writing) = self.lock().as_mut() {
            match words {
                Some(words) => writing.now.push_str(words),
                None => writing.now.clear(),
            }
        }
    }

    pub fn end(&self) {
        *self.lock() = None;
    }

    /// The job and its words as the person is to read them.
    pub fn shown(&self) -> Option<(String, String)> {
        let writing = self.lock();
        let words = writing.as_ref()?;
        let mut pieces: Vec<&str> = words.before.iter().map(String::as_str).collect();
        pieces.push(&words.now);
        pieces.retain(|piece| !piece.is_empty());
        let mut said = as_seen(&pieces.join("\n\n"), words.seen.clone());
        if let Some(at) = inner_name(&said, &words.seen) {
            said.truncate(at);
        }
        let said = said.trim_end();
        (!said.is_empty()).then(|| (words.work.clone(), said.into()))
    }
}

/// Where a path begins that the person must not see: that of no file they know,
/// for which the answer is sent back, or one that has not wholly arrived.
fn inner_name(said: &str, seen: &[(String, String)]) -> Option<usize> {
    let folders = seen.iter().filter_map(|(_, name)| name.rsplit_once('/'));
    let inner = inner_but(folders.map(|(folder, _)| folder));
    INNER
        .iter()
        .flat_map(|folder| said.match_indices(folder))
        .filter(|(at, folder)| {
            let after = &said[at + folder.len()..];
            let is_path = is_path(after) || !after.contains(char::is_whitespace);
            alone(&said[..*at], "")
                && ((is_path && inner.contains(folder))
                    || seen.iter().any(|(path, _)| path.starts_with(&said[*at..])))
        })
        .map(|(at, _)| at)
        .min()
}
