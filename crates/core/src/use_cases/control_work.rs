use crate::protocol_control::WorkControl;
use crate::work::state::WorkState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Unchanged,
    Paused,
    Resumed,
    Stopped,
}

pub fn control_work(state: WorkState, control: WorkControl) -> Outcome {
    use WorkControl::*;
    use WorkState::*;
    match (state, control) {
        (Pending | PendingInputs | Running | Waiting | Changed | Interrupted, Pause) => {
            Outcome::Paused
        }
        (Paused | NeedsReview, Resume) => Outcome::Resumed,
        (Finished | Stopped, Stop) => Outcome::Unchanged,
        (_, Stop) => Outcome::Stopped,
        _ => Outcome::Unchanged,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_move_only_the_states_they_should() {
        use Outcome::*;
        use WorkControl::*;
        let expected = [
            [Paused, Unchanged, Stopped],
            [Paused, Unchanged, Stopped],
            [Paused, Unchanged, Stopped],
            [Paused, Unchanged, Stopped],
            [Unchanged, Unchanged, Stopped],
            [Paused, Unchanged, Stopped],
            [Unchanged, Resumed, Stopped],
            [Paused, Unchanged, Stopped],
            [Unchanged, Resumed, Stopped],
            [Unchanged, Unchanged, Unchanged],
            [Unchanged, Unchanged, Unchanged],
        ];
        for (state, row) in WorkState::ALL.into_iter().zip(expected) {
            for (control, outcome) in [Pause, Resume, Stop].into_iter().zip(row) {
                assert_eq!(
                    control_work(state, control),
                    outcome,
                    "{state:?} {control:?}"
                );
            }
        }
    }
}
