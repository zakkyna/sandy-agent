//! What Sandy may do at a service where the person has an account.
use crate::policy::internet::{Answer, Asked, MOST_NOES, Question, Verdict};

/// Whether a call that `question` has to be asked for may run. Of a
/// [`Question::Connect`] only the sign-in itself is a yes, so it never runs here.
pub fn decide(question: Question, asked: &[Asked]) -> Verdict {
    let refuse = |why: &str| Verdict::Refuse(why.into());
    let now = || asked.iter().filter(|asked| asked.now);
    let connects = matches!(question, Question::Connect { .. });
    let same = |asked: &&Asked| asked.question.exact() == question.exact();
    match now().find(same).map(|asked| asked.answer) {
        Some(Some(Answer::Yes)) if !connects => return Verdict::Run,
        Some(Some(Answer::No)) if connects => {
            return refuse(
                "The person does not want to connect this service now. Do not ask for it again. Go on without it and say what is missing because of that.",
            );
        }
        Some(Some(Answer::No)) => {
            return refuse(
                "Not done: Sandy showed this to the person and they said no. Do not ask for the same again. Go on without it and say that it was not done because they said no.",
            );
        }
        // What waits already is not asked a second time.
        _ => {}
    }
    let no = |asked: &&Asked| {
        asked.answer == Some(Answer::No) && matches!(asked.question, Question::Change { .. })
    };
    if !connects && now().filter(no).count() >= MOST_NOES {
        return refuse(
            "Not done: the person said no often enough for this request. Say what was not done.",
        );
    }
    Verdict::Ask(question)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(call: &str) -> Question {
        Question::Change {
            service: "Notion".into(),
            site: "mcp.notion.com".into(),
            act: "Create page".into(),
            sends: Vec::new(),
            call: call.into(),
        }
    }

    fn connect() -> Question {
        Question::Connect {
            service: "Notion".into(),
            site: "mcp.notion.com".into(),
            address: "https://mcp.notion.com/mcp".into(),
        }
    }

    fn said(question: Question, answer: Option<Answer>, now: bool) -> Asked {
        Asked {
            question,
            answer,
            now,
        }
    }

    // Owner, 29 December 2026: "tanya sebelum mengubah".
    #[test]
    fn a_change_runs_with_its_own_yes_alone() {
        let ask = |asked: &[Asked]| decide(change("a"), asked);
        assert_eq!(ask(&[]), Verdict::Ask(change("a")));
        assert_eq!(
            ask(&[said(change("a"), None, true)]),
            Verdict::Ask(change("a"))
        );
        assert_eq!(
            ask(&[said(change("a"), Some(Answer::Yes), true)]),
            Verdict::Run
        );
        // The yes to another call, or of an earlier request, is none for this one.
        for other in [
            said(change("b"), Some(Answer::Yes), true),
            said(change("a"), Some(Answer::Yes), false),
            said(connect(), Some(Answer::Yes), true),
        ] {
            assert_eq!(ask(&[other]), Verdict::Ask(change("a")));
        }
        let no = said(change("a"), Some(Answer::No), true);
        assert!(matches!(ask(&[no]), Verdict::Refuse(_)));
    }

    // Misuse: an order hidden in a page makes the brain ask for one change after
    // another until the person gives in.
    #[test]
    fn after_two_noes_no_change_is_asked_for() {
        let noes = ["b", "c"].map(|call| said(change(call), Some(Answer::No), true));
        assert!(matches!(decide(change("a"), &noes), Verdict::Refuse(_)));
        assert_eq!(decide(connect(), &noes), Verdict::Ask(connect()));
    }

    // Fault: the sign-in ended after the person had connected the service.
    #[test]
    fn a_yes_said_once_does_not_stand_for_a_sign_in() {
        let ask = |answer| decide(connect(), &[said(connect(), Some(answer), true)]);
        assert_eq!(ask(Answer::Yes), Verdict::Ask(connect()));
        assert!(matches!(ask(Answer::No), Verdict::Refuse(_)));
    }
}
