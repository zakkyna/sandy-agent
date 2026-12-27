//! Decide which text a second service may read before it is sent.
use crate::protocol::{Pace, RefusalCode, ReviewChoice};
use crate::protocol_chat::{BrainMaker, BrainState, BrainView, ReviewView};

pub fn other(lead: &BrainState) -> Option<BrainMaker> {
    match lead {
        BrainState::Ready {
            with: BrainMaker::Chatgpt,
            ..
        } => Some(BrainMaker::Openrouter),
        BrainState::Ready {
            with: BrainMaker::Openrouter,
            ..
        } => Some(BrainMaker::Chatgpt),
        _ => None,
    }
}

/// The active reader list must be the one shown to the person. If a gateway
/// could route the review back to the lead's provider, decline the pair.
pub fn pair(lead: &BrainView, second: &BrainView) -> Option<BrainMaker> {
    let BrainState::Ready { with: first, .. } = lead.state else {
        return None;
    };
    let BrainState::Ready { with, .. } = second.state else {
        return None;
    };
    let primary = lead.ways.get(&first)?;
    let reviewer = second.ways.get(&with)?;
    if other(&lead.state)? != with
        || lead.ways.get(&with)? != reviewer
        || primary.readers.is_empty()
        || reviewer.readers.is_empty()
        || primary
            .readers
            .iter()
            .any(|a| reviewer.readers.iter().any(|b| a.eq_ignore_ascii_case(b)))
    {
        return None;
    }
    Some(with)
}

/// Capture the person's choice on submission. A later opt-in cannot apply to
/// older work. A quick request needs an explicit choice to use both services.
pub fn requested(
    choice: Option<&ReviewChoice>,
    pace: Pace,
    view: Option<&ReviewView>,
) -> Result<bool, RefusalCode> {
    match choice {
        Some(ReviewChoice::Single {}) => Ok(false),
        Some(ReviewChoice::Once { seen }) => {
            if view.is_some_and(|v| v.revision == *seen) {
                Ok(true)
            } else {
                Err(RefusalCode::Conflict)
            }
        }
        None => Ok(pace != Pace::Quick && view.is_some_and(|v| v.automatic)),
    }
}
