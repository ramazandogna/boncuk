//! The one state machine. The panel, the bead and the shortcuts all read it.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Screen,
    Voice,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "name", content = "kind")]
pub enum Phase {
    #[default]
    Idle,
    Confirming(Kind),
    /// Confirmed, but the start sound or the window picker has not finished.
    Starting(Kind),
    Recording(Kind),
    Paused(Kind),
    Finishing(Kind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Ask(Kind),
    Confirm,
    /// Backs out before recording, including when starting fails.
    Cancel,
    Started,
    Pause,
    Resume,
    Stop,
    Finished,
}

impl Phase {
    /// The next phase, or `None` when the action makes no sense now.
    pub fn next(self, action: Action) -> Option<Phase> {
        use Phase::*;
        Some(match (self, action) {
            (Idle, Action::Ask(kind)) => Confirming(kind),
            (Confirming(kind), Action::Confirm) => Starting(kind),
            (Confirming(_) | Starting(_), Action::Cancel) => Idle,
            (Starting(kind), Action::Started) => Recording(kind),
            // A voice take is paused by stopping: the next recording continues it.
            (Recording(Kind::Screen), Action::Pause) => Paused(Kind::Screen),
            (Paused(kind), Action::Resume) => Recording(kind),
            (Recording(kind) | Paused(kind), Action::Stop) => Finishing(kind),
            (Finishing(_), Action::Finished) => Idle,
            _ => return None,
        })
    }

    /// True while anything reaches the disk. Interface sounds and updates wait.
    pub fn is_busy(self) -> bool {
        matches!(self, Phase::Starting(_) | Phase::Recording(_) | Phase::Paused(_) | Phase::Finishing(_))
    }

    /// True while the pupil is red.
    pub fn is_live(self) -> bool {
        matches!(self, Phase::Recording(_) | Phase::Paused(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(actions: &[Action]) -> Option<Phase> {
        actions.iter().try_fold(Phase::Idle, |phase, action| phase.next(*action))
    }

    #[test]
    fn a_screen_recording_from_start_to_end() {
        use Action::*;
        let to_pause = [Ask(Kind::Screen), Confirm, Started, Pause];
        assert_eq!(run(&to_pause), Some(Phase::Paused(Kind::Screen)));
        assert_eq!(run(&[&to_pause[..], &[Resume, Stop, Finished]].concat()), Some(Phase::Idle));
        assert_eq!(run(&[&to_pause[..], &[Stop]].concat()), Some(Phase::Finishing(Kind::Screen)));
    }

    #[test]
    fn starting_always_asks_and_a_recording_cannot_be_cancelled() {
        use Action::*;
        assert_eq!(run(&[Confirm]), None);
        assert_eq!(run(&[Started]), None);
        assert_eq!(run(&[Ask(Kind::Voice), Cancel]), Some(Phase::Idle));
        assert_eq!(run(&[Ask(Kind::Screen), Confirm, Started, Cancel]), None);
        assert_eq!(run(&[Ask(Kind::Screen), Confirm, Started, Ask(Kind::Voice)]), None);
    }
}
