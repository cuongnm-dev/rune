use super::*;

const MS: Duration = Duration::from_millis(1);

fn grid(start: Instant, hz: u32) -> Option<VSyncGrid> {
    Some(VSyncGrid { timebase: start, interval: Duration::from_nanos(1_000_000_000 / u64::from(hz)) })
}

fn cap(fps: u32) -> AmbientPace {
    AmbientPace::new(Some(Duration::from_nanos(1_000_000_000 / u64::from(fps))), None)
}

/// Asks for a frame at `at`, and draws it when it may.
fn draws(pace: &mut AmbientPace, at: Instant, grid: Option<VSyncGrid>) -> bool {
    let admitted = pace.admits(at, |_| grid);
    if admitted { pace.drawing(at); }
    admitted
}

/// Asks for a frame again as soon as each one draws, as an animating window does, and returns the
/// milliseconds between the frames over the first second.
fn run(pace: &mut AmbientPace, start: Instant, hz: u32) -> Vec<f64> {
    let (mut now, mut drew) = (start, Vec::new());
    while now < start + 1000 * MS {
        if pace.admits(now, |_| grid(start, hz)) {
            pace.drawing(now);
            drew.push(now);
            // The frame's own work, and what asks for the next one.
            now += 4 * MS;
        } else {
            // A wake runs a little late.
            now = pace.deadline().unwrap() + Duration::from_micros(200);
            assert!(pace.woke(now));
        }
    }
    drew.windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect()
}

#[test]
fn a_cap_takes_whole_refreshes_and_stays_even() {
    let start = crate::time::now();
    for (hz, fps, each) in [(100, 60, 20.0), (120, 60, 16.667), (144, 60, 20.833), (165, 60, 18.182), (240, 60, 16.667), (60, 30, 33.333), (75, 60, 13.333)] {
        let gaps = run(&mut cap(fps), start, hz);
        assert!(gaps.len() > 20, "{hz} Hz capped at {fps}: {} frames", gaps.len());
        // The first frame came when it was asked for; the ones after it are on the grid.
        for gap in &gaps[1..] { assert!((gap - each).abs() < 0.05, "{hz} Hz capped at {fps}: {gap} ms, not {each}"); }
    }
}

#[test]
fn a_cap_at_the_displays_own_rate_draws_each_refresh_once() {
    // As on a 60 Hz display beside a faster one, whose rate DWM presents at.
    let start = crate::time::now();
    for hz in [59, 60] {
        let gaps = run(&mut cap(60), start, hz);
        for gap in &gaps { assert!((gap - 1000.0 / f64::from(hz)).abs() < 0.25, "{hz} Hz: {gap} ms"); }
    }
}

#[test]
fn without_a_cap_nothing_is_read_or_held() {
    let start = crate::time::now();
    let mut pace = AmbientPace::new(None, None);
    for _ in 0..3 { assert!(pace.admits(start, |_| panic!("no display timing is read"))); }
    assert!(!pace.input(start));
    assert_eq!(pace.deadline(), None);
}

#[test]
fn a_frame_after_a_rest_draws_at_once() {
    let start = crate::time::now();
    let mut pace = cap(60);
    assert!(draws(&mut pace, start, grid(start, 100)));
    assert!(pace.admits(start + 40 * MS, |_| grid(start, 100)));
}

#[test]
fn input_lets_the_held_frame_go_and_lifts_the_cap() {
    let start = crate::time::now();
    let mut pace = cap(60);
    assert!(draws(&mut pace, start, grid(start, 100)));
    assert!(!pace.admits(start + 4 * MS, |_| grid(start, 100)));
    assert!(pace.input(start + 5 * MS), "the held frame draws now");
    assert_eq!(pace.deadline(), None);
    for i in 0..60 {
        let at = start + (5 + i * 10) * MS;
        assert!(draws(&mut pace, at, grid(start, 100)), "steered frame {i}");
    }
    // 600 ms after the input, with its run of frames broken, the cap is back.
    let later = start + 900 * MS;
    assert!(draws(&mut pace, later, grid(start, 100)));
    assert!(!pace.admits(later + 4 * MS, |_| grid(start, 100)));
}

#[test]
fn an_early_wake_waits_and_repeated_asks_keep_the_deadline() {
    let start = crate::time::now();
    let mut pace = cap(60);
    assert!(draws(&mut pace, start, grid(start, 100)));
    assert!(!pace.admits(start + 2 * MS, |_| grid(start, 100)));
    let due = pace.deadline();
    assert_eq!(due, Some(start + 20 * MS));
    assert!(!pace.woke(start + 12 * MS));
    assert!(!pace.admits(start + 12 * MS, |_| grid(start, 100)));
    assert_eq!(pace.deadline(), due);
}

#[test]
fn a_frame_let_through_that_never_drew_is_not_counted() {
    let start = crate::time::now();
    let mut pace = cap(60);
    assert!(draws(&mut pace, start, grid(start, 100)));
    assert!(!pace.admits(start + 2 * MS, |_| grid(start, 100)));
    // Due, but the swap chain is full: the loop has nothing left to wake for here, and the frame
    // draws as soon as there is room.
    assert!(pace.admits(start + 20 * MS, |_| grid(start, 100)));
    assert_eq!(pace.deadline(), None);
    assert!(draws(&mut pace, start + 23 * MS, grid(start, 100)));
}

#[test]
fn an_urgent_frame_goes_ahead_of_the_cap_once() {
    let start = crate::time::now();
    let mut pace = cap(60);
    assert!(draws(&mut pace, start, grid(start, 100)));
    pace.admit_once();
    assert!(draws(&mut pace, start + 2 * MS, grid(start, 100)));
    assert!(!pace.admits(start + 4 * MS, |_| grid(start, 100)));
}

#[test]
fn an_unfocused_window_takes_the_slower_cap_until_it_has_the_keyboard() {
    let start = crate::time::now();
    let mut pace = AmbientPace::new(Some(Duration::from_nanos(16_666_667)), Some(Duration::from_nanos(33_333_333)));
    assert!(!pace.input(start));
    pace.focus(false);
    let gaps = run(&mut pace, start, 120);
    assert!(gaps[1..].iter().all(|gap| (gap - 33.333).abs() < 0.05), "{gaps:?}");
    pace.focus(true);
    let gaps = run(&mut pace, start + 2000 * MS, 120);
    assert!(gaps[1..].iter().all(|gap| (gap - 16.667).abs() < 0.05), "{gaps:?}");
}

#[test]
fn a_display_that_wont_say_is_paced_by_the_period() {
    let start = crate::time::now();
    let mut pace = cap(50);
    assert!(draws(&mut pace, start, None));
    assert!(!pace.admits(start + MS, |_| panic!("read again within the second")));
    assert_eq!(pace.deadline(), Some(start + 20 * MS));
}
