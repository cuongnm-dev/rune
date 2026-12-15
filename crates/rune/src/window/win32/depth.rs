//! How many frames a window's swap chain may hold that the compositor hasn't shown. One, so a
//! frame shows at the first composition after it's done; and a second only while a scroll is
//! falling behind. At one, a frame that ends just past a composition is late itself and starts
//! the next one late too, for the swap chain has no room until the composition after. The second
//! frame breaks that chain: the next one starts at once.
//!
//! The rule is GNOME Mutter's dynamic triple buffering (mutter!1441): go deeper when a frame ran
//! late, rather than always, which would hold every frame a refresh longer. Only a scroll goes
//! deeper, and it comes back when the scroll ends: coming back leaves one composition without a
//! new frame, which nothing that scrolls is there to show.
//!
//! The swap chain is made for two (`FRAME_LATENCY`), so going deeper costs no `ResizeBuffers`:
//! [`super::slot::Slot`] holds the second frame's room back, and gives it out while this says so.

use std::time::Duration;

use crate::time::Instant;

/// A gap between two presents longer than this many refreshes missed one.
const LATE: f64 = 1.5;

/// A gap longer than this many refreshes is a pause in the scroll, not a late frame.
const PAUSE: f64 = 12.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Depth {
    /// Nothing scrolls: one frame.
    #[default]
    One,
    /// A scroll runs at one frame, last presented at `last` on a display of this `period`.
    Watching { last: Instant, period: Duration },
    /// The scroll fell behind: two frames, until it ends.
    Two,
    /// It ended: the second frame's room is taken back before the next frame draws.
    Settling,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum DepthEvent {
    /// A frame was presented with nothing scrolling.
    Still,
    /// The first frame of a scroll was presented, on a display of this `period`.
    Started { now: Instant, period: Duration },
    /// Another was.
    Scrolled { now: Instant },
    /// The slot took the second frame's room back.
    Withheld,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DepthEffect {
    None,
    /// The room held back is the next frame's.
    Release,
}

impl Depth {
    pub(crate) fn step(self, event: DepthEvent) -> (Self, DepthEffect) {
        match (self, event) {
            (Self::Two | Self::Settling, DepthEvent::Still) => (Self::Settling, DepthEffect::None),
            (Self::One | Self::Watching { .. }, DepthEvent::Still) => (Self::One, DepthEffect::None),
            (Self::One, DepthEvent::Started { now, period }) => (Self::Watching { last: now, period }, DepthEffect::None),
            (Self::Watching { last, period }, DepthEvent::Scrolled { now }) => {
                let refreshes = now.saturating_duration_since(last).as_secs_f64() / period.as_secs_f64();
                if refreshes > LATE && refreshes < PAUSE {
                    (Self::Two, DepthEffect::Release)
                } else {
                    (Self::Watching { last: now, period }, DepthEffect::None)
                }
            }
            // The room wasn't taken back yet: it stays out.
            (Self::Two | Self::Settling, DepthEvent::Scrolled { .. }) => (Self::Two, DepthEffect::None),
            (Self::Settling, DepthEvent::Withheld) => (Self::One, DepthEffect::None),
            (other, DepthEvent::Started { .. } | DepthEvent::Scrolled { .. } | DepthEvent::Withheld) => (other, DepthEffect::None),
        }
    }
}

#[cfg(test)]
#[path = "depth_tests.rs"]
mod tests;
