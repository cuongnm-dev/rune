//! Whether recent live input is steering a window's motion. While it is, frames come at the
//! display's full rate; motion nothing steers takes an opt-in `App::ambient_fps` cap. Shared by the
//! macOS display link (`display_link_machine`) and the Windows frame gate
//! (`window::surface::ambient_pace`), so one rule decides on both.

use std::time::Duration;

use crate::machine::Effects;
use crate::time::Instant;

/// How long after the last live user input motion stays at full display rate even if no
/// unbroken run of presents started immediately after that input.
pub(crate) const STEERED_IDLE: Duration = Duration::from_millis(600);
/// Maximum gap between the last input and the first present of a steered run, and between
/// consecutive presents in that run.
pub(crate) const STEERED_RUN_GAP: Duration = Duration::from_millis(100);
/// Maximum total duration after the last input that an unbroken run of presents keeps full
/// display rate before an opt-in ambient cap applies.
pub(crate) const STEERED_RUN_MAX: Duration = Duration::from_secs(2);

/// Whether an unbroken run of presented frames followed the last live input closely enough to
/// stay at full display rate past [`STEERED_IDLE`] (up to [`STEERED_RUN_MAX`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SteeredRun {
    /// No unbroken run started within [`STEERED_RUN_GAP`] of `last_input`, or the run paused.
    None,
    /// An unbroken run of presents started within [`STEERED_RUN_GAP`] of `last_input` and last
    /// presented at `last_present`.
    Active { last_present: Instant },
}

/// Whether recent user input is steering this window's motion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Steering {
    /// No recent user input is steering motion; an opt-in ambient frame-rate cap applies.
    #[default]
    Ambient,
    /// Live user input arrived at `last_input`, optionally followed by an unbroken run of
    /// presents.
    Steered { last_input: Instant, run: SteeredRun },
}

impl Steering {
    /// Whether motion at `now` is steered by recent user input: true within [`STEERED_IDLE`]
    /// (600 ms) of `last_input`, or within [`STEERED_RUN_MAX`] (2 s) while an unbroken run of
    /// presents started within [`STEERED_RUN_GAP`] (100 ms) of `last_input` and has not paused
    /// for more than [`STEERED_RUN_GAP`].
    pub(crate) fn is_steered(&self, now: Instant) -> bool {
        match *self {
            Self::Ambient => false,
            Self::Steered { last_input, run } => {
                let since_input = now.saturating_duration_since(last_input);
                if since_input <= STEERED_IDLE {
                    return true;
                }
                since_input <= STEERED_RUN_MAX
                    && matches!(
                        run,
                        SteeredRun::Active { last_present }
                            if now.saturating_duration_since(last_present) <= STEERED_RUN_GAP
                    )
            }
        }
    }
}

/// What happens to [`Steering`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SteeringEvent {
    /// Live user input (key, pointer, wheel, touch, gesture, or file drag/drop) reached the
    /// window at `at`.
    Input { at: Instant },
    /// A frame finished submitting/presenting at `at`.
    Presented { at: Instant },
    /// The window lost keyboard/active focus; drop any prior steered window immediately so
    /// ambient, unfocused, and thermal caps engage without waiting out the idle tail.
    FocusLost,
}

/// Effects emitted by [`step_steering`] (none today; kept uniform with `rune::machine`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SteeringEffect {}

/// Pure transition for [`Steering`].
pub(crate) fn step_steering(
    state: &mut Steering,
    event: SteeringEvent,
) -> Effects<SteeringEffect> {
    match (*state, event) {
        (Steering::Steered { run: SteeredRun::Active { last_present }, .. }, SteeringEvent::Input { at }) => {
            let run = if at.saturating_duration_since(last_present) <= STEERED_RUN_GAP {
                SteeredRun::Active { last_present }
            } else {
                SteeredRun::None
            };
            *state = Steering::Steered { last_input: at, run };
        }
        (_, SteeringEvent::Input { at }) => {
            *state = Steering::Steered { last_input: at, run: SteeredRun::None };
        }
        (_, SteeringEvent::FocusLost) => {
            *state = Steering::Ambient;
        }
        (Steering::Ambient, SteeringEvent::Presented { .. }) => {}
        (Steering::Steered { last_input, run }, SteeringEvent::Presented { at }) => {
            let next_run = match run {
                SteeredRun::None => {
                    if at.saturating_duration_since(last_input) <= STEERED_RUN_GAP {
                        SteeredRun::Active { last_present: at }
                    } else {
                        SteeredRun::None
                    }
                }
                SteeredRun::Active { last_present } => {
                    if at.saturating_duration_since(last_present) <= STEERED_RUN_GAP {
                        SteeredRun::Active { last_present: at }
                    } else {
                        SteeredRun::None
                    }
                }
            };
            let candidate = Steering::Steered { last_input, run: next_run };
            *state = if candidate.is_steered(at) { candidate } else { Steering::Ambient };
        }
    }
    Effects::none()
}
