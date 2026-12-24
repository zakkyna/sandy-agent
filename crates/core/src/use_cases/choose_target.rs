//! Which list a sentence is about. Core decides this, never the interpreter.
use crate::work::menu::folded;

/// A list of the message's channel.
pub struct Listed {
    pub work: String,
    /// The message that asked for the list and those that corrected it.
    pub messages: Vec<String>,
    pub result: Option<String>,
    pub asking: bool,
    pub stopped: bool,
    pub items: Vec<String>,
}

/// What a message points at.
#[derive(Clone, Copy, Default)]
pub struct Pointers<'a> {
    /// The work a follow-up was queued for.
    pub follows: Option<&'a str>,
    pub reply_to: Option<&'a str>,
    pub result: Option<&'a str>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Target<'a> {
    List(&'a str),
    Stopped,
    Unclear,
    NoList,
}

pub fn choose_target<'a>(text: &str, pointers: Pointers<'_>, lists: &'a [Listed]) -> Target<'a> {
    let pointed = lists
        .iter()
        .find(|list| pointers.follows == Some(list.work.as_str()))
        .or_else(|| {
            let message = pointers.reply_to?;
            lists
                .iter()
                .find(|list| list.messages.iter().any(|own| own == message))
        })
        .or_else(|| {
            let result = pointers.result?;
            lists
                .iter()
                .find(|list| list.result.as_deref() == Some(result))
        });
    if let Some(list) = pointed {
        return if list.stopped {
            Target::Stopped
        } else {
            Target::List(&list.work)
        };
    }
    let text = folded(text);
    let open: Vec<&Listed> = lists.iter().filter(|list| !list.stopped).collect();
    let only = |matches: &dyn Fn(&Listed) -> bool| {
        let mut found = open.iter().filter(|list| matches(list));
        match (found.next(), found.next()) {
            (Some(list), None) => Some(Target::List(&list.work)),
            _ => None,
        }
    };
    only(&|list| list.asking)
        .or_else(|| only(&|_| true))
        .or_else(|| only(&|list| list.items.iter().any(|item| text.contains(&folded(item)))))
        .unwrap_or(if open.is_empty() {
            Target::NoList
        } else {
            Target::Unclear
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(work: &str, items: &[&str]) -> Listed {
        Listed {
            work: work.into(),
            messages: vec![format!("made-{work}")],
            result: Some(format!("result-{work}")),
            asking: false,
            stopped: false,
            items: items.iter().map(|item| item.to_string()).collect(),
        }
    }

    #[test]
    fn the_first_matching_rule_chooses_the_list() {
        let mut lists = vec![
            list("bread", &["Banana Bread", "brownies"]),
            list("bills", &["water", "brownies"]),
            list("old", &["rent"]),
        ];
        lists[2].stopped = true;
        let all = Pointers {
            follows: Some("bills"),
            reply_to: Some("made-bread"),
            result: Some("result-bread"),
        };
        let none = Pointers::default();
        let replied = Pointers {
            follows: None,
            ..all
        };
        let referred = Pointers {
            result: Some("result-bills"),
            ..none
        };
        let lost = Pointers {
            follows: Some("gone"),
            reply_to: Some("gone"),
            result: Some("gone"),
        };
        assert_eq!(choose_target("x", all, &lists), Target::List("bills"));
        assert_eq!(choose_target("x", replied, &lists), Target::List("bread"));
        assert_eq!(choose_target("x", referred, &lists), Target::List("bills"));
        assert_eq!(
            choose_target("change banana   bread", lost, &lists),
            Target::List("bread")
        );
        assert_eq!(
            choose_target("Change brownies", none, &lists),
            Target::Unclear
        );
        assert_eq!(choose_target("Change rent", none, &lists), Target::Unclear);
        for pointers in [
            Pointers {
                follows: Some("old"),
                ..none
            },
            Pointers {
                reply_to: Some("made-old"),
                ..none
            },
            Pointers {
                result: Some("result-old"),
                ..none
            },
        ] {
            assert_eq!(choose_target("x", pointers, &lists), Target::Stopped);
        }
        lists[0].asking = true;
        assert_eq!(choose_target("water", none, &lists), Target::List("bread"));
        assert_eq!(choose_target("x", none, &lists[1..]), Target::List("bills"));
        assert_eq!(choose_target("x", none, &lists[2..]), Target::NoList);
        assert_eq!(choose_target("x", none, &[]), Target::NoList);
    }
}
