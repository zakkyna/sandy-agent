use sandy_core::agent::{Brain, Call, Entry, Step, ToolSpec, Trouble};
use sandy_core::ports::Cancellation;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::Mutex;

/// A brain that plays prepared steps, one for each time it is asked.
pub struct Prepared {
    steps: Mutex<VecDeque<Result<Step, Trouble>>>,
    /// What it was shown each time.
    pub shown: Mutex<Vec<Vec<Entry>>>,
}
impl Prepared {
    pub fn new(steps: impl IntoIterator<Item = Result<Step, Trouble>>) -> Self {
        Self {
            steps: Mutex::new(steps.into_iter().collect()),
            shown: Mutex::default(),
        }
    }
}
impl Brain for Prepared {
    fn next(
        &self,
        _rules: &str,
        talk: &[Entry],
        _tools: &[ToolSpec],
        _stop: &dyn Cancellation,
    ) -> Result<Step, Trouble> {
        self.shown.lock().unwrap().push(talk.to_vec());
        let next = self.steps.lock().unwrap().pop_front();
        next.expect("asked more often than steps were prepared")
    }
    fn ready(&self) -> bool {
        true
    }
}
/// The answer.
pub fn say(text: &str) -> Result<Step, Trouble> {
    Ok(Step {
        say: text.into(),
        ..Step::default()
    })
}
/// A step that asks for one tool.
pub fn call(id: &str, tool: &str, arguments: Value) -> Result<Step, Trouble> {
    Ok(Step {
        calls: vec![Call {
            id: id.into(),
            tool: tool.into(),
            arguments,
        }],
        ..Step::default()
    })
}
