use std::time::Duration;

use super::{Depth, DepthEffect, DepthEvent};
use crate::time::Instant;

const PERIOD: Duration = Duration::from_millis(10);

/// A scroll's presents, each this many ms after the last.
fn scroll(gaps: &[u64]) -> (Depth, Vec<DepthEffect>) {
    let mut now = Instant::now();
    let (mut depth, _) = Depth::One.step(DepthEvent::Started { now, period: PERIOD });
    let mut effects = Vec::new();
    for gap in gaps {
        now += Duration::from_millis(*gap);
        let (next, effect) = depth.step(DepthEvent::Scrolled { now });
        depth = next;
        effects.push(effect);
    }
    (depth, effects)
}

#[test]
fn a_scroll_that_keeps_up_stays_at_one_frame() {
    let (depth, effects) = scroll(&[10, 13, 7, 10, 14]);
    assert!(matches!(depth, Depth::Watching { .. }));
    assert!(effects.iter().all(|e| *e == DepthEffect::None));
    assert_eq!(depth.step(DepthEvent::Still), (Depth::One, DepthEffect::None));
}

#[test]
fn a_missed_refresh_releases_the_second_frame_once() {
    let (depth, effects) = scroll(&[10, 20, 20, 10]);
    assert_eq!(depth, Depth::Two);
    assert_eq!(effects, [DepthEffect::None, DepthEffect::Release, DepthEffect::None, DepthEffect::None]);
}

#[test]
fn a_pause_in_a_scroll_is_not_a_late_frame() {
    let (depth, _) = scroll(&[10, 400, 10]);
    assert!(matches!(depth, Depth::Watching { .. }));
}

#[test]
fn the_second_frame_is_taken_back_when_the_scroll_ends() {
    let (depth, _) = Depth::Two.step(DepthEvent::Still);
    assert_eq!(depth, Depth::Settling);
    assert_eq!(depth.step(DepthEvent::Withheld), (Depth::One, DepthEffect::None));
    // Scrolling on before that keeps it, and releases nothing twice.
    assert_eq!(depth.step(DepthEvent::Scrolled { now: Instant::now() }), (Depth::Two, DepthEffect::None));
}
