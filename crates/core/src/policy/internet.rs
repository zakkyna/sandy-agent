//! What may go out to the internet, and what the person is asked first.
use crate::policy::address::Address;
use serde::{Deserialize, Serialize};

/// What a call wants from the internet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Exactly these words go to a search company.
    Search {
        words: String,
    },
    Open(Address),
}

/// What the gate says to a [`Reach`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Run,
    Ask(Question),
    /// In words for the brain.
    Refuse(String),
}

/// What the person is asked, as they are shown it. The app writes the sentence.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Question {
    Search {
        why: Why,
        words: String,
        /// The companies that would get the words, in the order they are asked.
        readers: Vec<String>,
    },
    Address {
        why: Why,
        /// [`Address::host`].
        site: String,
        /// [`Address::text`].
        address: String,
        /// [`Address::carries`].
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        carries: Vec<String>,
        /// [`Address::unreadable`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        unreadable: bool,
        /// The file the address stands in, with [`Why::File`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The first search of the workspace.
    First,
    /// The words hold a number or an e-mail address that the person did not
    /// write.
    Private,
    /// Sandy put the address together itself.
    Composed,
    /// The address stands in a file of the chat.
    File,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Yes,
    No,
}

/// What the person said of searching, for all chats.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SearchState {
    /// Nothing yet, or something about other companies.
    #[default]
    Ask,
    On,
    Off,
}

/// What the journal knows that a decision rests on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    pub search: SearchState,
    /// The companies that would get the words of a search.
    pub readers: Vec<String>,
    /// The words of every message the person typed in this chat.
    pub typed: Vec<String>,
    /// The addresses of the search results of this chat.
    pub found: Vec<Address>,
    /// The files that were read in this chat, by the name the person knows, with
    /// what was read.
    pub read: Vec<(String, String)>,
    /// Every question of this chat, the oldest first.
    pub asked: Vec<Asked>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub question: Question,
    /// None while it waits.
    pub answer: Option<Answer>,
    /// It was asked for the request at work now, which a no holds for.
    pub now: bool,
}

/// Whether a call may go out. It decides from what it is given alone and looks
/// nothing up. There is no way to ask yet, so nothing goes out.
pub fn decide(_reach: &Reach, _known: &Known) -> Verdict {
    Verdict::Refuse(
        "Not allowed: this needs a yes of the person, and there is no way to ask yet.".into(),
    )
}
