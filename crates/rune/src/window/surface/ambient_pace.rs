//! Windows: holds motion no recent input is steering to `App::ambient_fps`, as the display link's
//! core does on macOS (`platform::display_link_machine`), by the same [`Steering`] rule. A window
//! here draws its next frame as soon as the last one presents, so an unsteered animation, timer or
//! app wake otherwise costs a frame at every refresh of a 100 Hz or 144 Hz display.
//!
//! The frame's gate asks ([`AmbientPace::admits`]), which covers every reason a frame has at once.
//! A frame that comes too soon is held until a whole number of refreshes after the last one, on
//! the display's own grid, so the capped motion stays even: 60 fps on a 100 Hz display draws every
//! second refresh (50 fps) rather than alternating one and two. Whole-refresh swap intervals are
//! how Android's Frame Pacing library and `CADisplayLink` cap a rate; a plain timer at 16.7 ms
//! would judder against the refresh. Live input lets the held frame go at once.

use std::time::Duration;

use super::poll_pace::{JUDDER_GUARD, REFRESH_TTL, VSyncGrid, next_tick};
use crate::machine::Effects;
use crate::platform::steering::{Steering, SteeringEvent, step_steering};
use crate::time::Instant;

/// The frame the window may draw next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum NextFrame {
    /// The window hasn't drawn a frame under a cap yet: the next one draws whenever it comes.
    #[default]
    Free,
    /// The last frame drew at `last`, and nothing has asked for one too soon after it.
    Drew { last: Instant },
    /// A frame was asked for too soon after the one drawn at `last`: the window draws it at `due`.
    Held { last: Instant, due: Instant },
}

/// What happens to the window's frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AmbientEvent {
    /// A frame wants to draw at `now`, on a display refreshing on `grid` when it is known.
    Asked { now: Instant, grid: Option<VSyncGrid> },
    /// A frame draws at `now`. One that was let through may still not: the swap chain can be full.
    Drawing { now: Instant },
    /// `Tx::request_urgent_frame`: the next frame draws whenever it comes.
    Urgent,
    /// Live input reached the window at `at`.
    Input { at: Instant },
    /// The window gained or lost the keyboard.
    Focused(bool),
    /// A frame presented at `at`.
    Presented { at: Instant },
    /// The loop woke at `now`.
    Woke { now: Instant },
}

/// What a step asks of the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AmbientEffect {
    /// Don't draw the frame that asked: it comes at [`AmbientPace::deadline`].
    Hold,
    /// The frame held back may draw now.
    Redraw,
}

#[derive(Debug)]
pub(in crate::window) struct AmbientPace {
    ambient: Option<Duration>,
    unfocused: Option<Duration>,
    focused: bool,
    steering: Steering,
    next: NextFrame,
    /// The display's refresh grid and when it was read, kept for `REFRESH_TTL`.
    grid: Option<(Option<VSyncGrid>, Instant)>,
}

impl AmbientPace {
    pub(in crate::window) fn new(ambient: Option<Duration>, unfocused: Option<Duration>) -> Self {
        Self { ambient, unfocused, focused: true, steering: Steering::Ambient, next: NextFrame::Free, grid: None }
    }

    /// Whether any cap was asked for: without one no frame, input or wake costs anything here.
    pub(in crate::window) fn on(&self) -> bool { self.ambient.is_some() || self.unfocused.is_some() }

    /// The longest frame period that applies at `now`, or `None` while input steers the window.
    fn period(&self, now: Instant) -> Option<Duration> {
        if self.steering.is_steered(now) { return None; }
        self.ambient.max(self.unfocused.filter(|_| !self.focused))
    }

    fn step(&mut self, event: AmbientEvent) -> Effects<AmbientEffect> {
        match event {
            AmbientEvent::Asked { now, grid } => {
                let (NextFrame::Drew { last } | NextFrame::Held { last, .. }) = self.next else { return Effects::none() };
                match self.period(now).map(|period| due(last, period, grid)) {
                    Some(due) if now + JUDDER_GUARD < due => {
                        self.next = NextFrame::Held { last, due };
                        Effects::one(AmbientEffect::Hold)
                    }
                    _ => {
                        self.next = NextFrame::Drew { last };
                        Effects::none()
                    }
                }
            }
            AmbientEvent::Drawing { now } => {
                self.next = NextFrame::Drew { last: now };
                Effects::none()
            }
            AmbientEvent::Urgent => {
                self.next = NextFrame::Free;
                Effects::none()
            }
            AmbientEvent::Input { at } => {
                let _ = step_steering(&mut self.steering, SteeringEvent::Input { at });
                self.let_go()
            }
            AmbientEvent::Focused(focused) => {
                self.focused = focused;
                if !focused { let _ = step_steering(&mut self.steering, SteeringEvent::FocusLost); }
                Effects::none()
            }
            AmbientEvent::Presented { at } => {
                let _ = step_steering(&mut self.steering, SteeringEvent::Presented { at });
                Effects::none()
            }
            AmbientEvent::Woke { now } => {
                if self.deadline().is_some_and(|due| due <= now) { self.let_go() } else { Effects::none() }
            }
        }
    }

    /// Lets a held frame go, keeping when the last one drew.
    fn let_go(&mut self) -> Effects<AmbientEffect> {
        let NextFrame::Held { last, .. } = self.next else { return Effects::none() };
        self.next = NextFrame::Drew { last };
        Effects::one(AmbientEffect::Redraw)
    }

    /// Whether the frame that wants to draw at `now` may; one that may not comes at
    /// [`Self::deadline`]. `sample` reads the display's refresh grid, given the last one read.
    pub(in crate::window) fn admits(&mut self, now: Instant, sample: impl FnOnce(Option<VSyncGrid>) -> Option<VSyncGrid>) -> bool {
        if !self.on() { return true; }
        // Steered frames read no display timing: nothing holds them.
        if self.period(now).is_none() { return self.step(AmbientEvent::Asked { now, grid: None }).is_empty(); }
        let grid = match self.grid {
            Some((grid, read)) if now < read + REFRESH_TTL => grid,
            stale => {
                let grid = sample(stale.and_then(|(grid, _)| grid));
                self.grid = Some((grid, now));
                grid
            }
        };
        self.step(AmbientEvent::Asked { now, grid }).is_empty()
    }

    /// `Tx::request_urgent_frame`: the next frame draws whenever it comes.
    pub(in crate::window) fn admit_once(&mut self) { let _ = self.step(AmbientEvent::Urgent); }

    /// A frame draws at `now`: the next one keeps its distance from it.
    pub(in crate::window) fn drawing(&mut self, now: Instant) {
        if self.on() { let _ = self.step(AmbientEvent::Drawing { now }); }
    }

    /// Live input reached the window: whether the frame held back should draw now.
    pub(in crate::window) fn input(&mut self, at: Instant) -> bool {
        self.on() && !self.step(AmbientEvent::Input { at }).is_empty()
    }

    pub(in crate::window) fn focus(&mut self, focused: bool) { let _ = self.step(AmbientEvent::Focused(focused)); }

    pub(in crate::window) fn presented(&mut self, at: Instant) {
        if self.on() { let _ = self.step(AmbientEvent::Presented { at }); }
    }

    /// The loop woke: whether the frame held back is due.
    pub(in crate::window) fn woke(&mut self, now: Instant) -> bool { !self.step(AmbientEvent::Woke { now }).is_empty() }

    /// The window moved to another display, or its display changed.
    pub(in crate::window) fn display_changed(&mut self) { self.grid = None; }

    /// When the frame held back draws; `None` while none is.
    pub(in crate::window) fn deadline(&self) -> Option<Instant> {
        match self.next {
            NextFrame::Held { due, .. } => Some(due),
            NextFrame::Free | NextFrame::Drew { .. } => None,
        }
    }
}

/// When the frame after one drawn at `last` may draw under a cap of one every `period`: as many
/// whole refreshes later as the cap asks, less the quarter refresh macOS's gate allows
/// (`permits_paced`), so a cap at or just under the display's own rate draws every refresh. That
/// one refresh is held to as well: DWM presents at the rate of the fastest display, so a window
/// on a 60 Hz display beside a 100 Hz one would draw 100 frames a second and show 60.
fn due(last: Instant, period: Duration, grid: Option<VSyncGrid>) -> Instant {
    let Some(grid) = grid else { return last + period };
    let refreshes = period.saturating_sub(grid.interval / 4).as_nanos().div_ceil(grid.interval.as_nanos().max(1));
    next_tick(last, grid) + grid.interval * u32::try_from(refreshes.max(1) - 1).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[path = "ambient_pace_tests.rs"]
mod tests;
