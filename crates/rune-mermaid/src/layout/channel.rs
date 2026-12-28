//! The room between two ranks, where edges turn: each sideways run gets a track, so that no two
//! lie on one another, stacked in the order that crosses least (channel routing, as Sander's and
//! ELK's orthogonal routers do it).

/// The least room between two runs side by side on one track.
const APART: f32 = 10.0;

/// A sideways run: an edge comes down at `top` and goes on down at `bottom`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Run {
    pub top: f32,
    pub bottom: f32,
}

impl Run {
    fn span(self) -> (f32, f32) {
        (self.top.min(self.bottom), self.top.max(self.bottom))
    }

    fn holds(self, x: f32) -> bool {
        let (lo, hi) = self.span();
        lo < x && x < hi
    }
}

/// What it costs to put `a` above `b`: each crossing, and far more where one's way down would lie
/// on the other's.
fn cost(a: Run, b: Run) -> i32 {
    i32::from(b.holds(a.bottom)) + i32::from(a.holds(b.top)) + if (a.bottom - b.top).abs() < 4.0 { 50 } else { 0 }
}

/// The track of each run, from 0 at the top.
pub(super) fn tracks(runs: &[Run]) -> Vec<usize> {
    let mut order: Vec<usize> = Vec::with_capacity(runs.len());
    for i in 0..runs.len() {
        // Each run goes in where it costs least among those before it.
        let mut at: i32 = order.iter().map(|&j| cost(runs[i], runs[j])).sum();
        let mut best = (at, 0);
        for (k, &j) in order.iter().enumerate() {
            at += cost(runs[j], runs[i]) - cost(runs[i], runs[j]);
            if at < best.0 {
                best = (at, k + 1);
            }
        }
        order.insert(best.1, i);
    }
    let mut track = vec![0usize; runs.len()];
    for (k, &i) in order.iter().enumerate() {
        let (lo, hi) = runs[i].span();
        let below = order[..k].iter().filter(|&&j| {
            let (l, h) = runs[j].span();
            (l < hi + APART && lo < h + APART) || cost(runs[j], runs[i]) != cost(runs[i], runs[j])
        });
        track[i] = below.map(|&j| track[j] + 1).max().unwrap_or(0);
    }
    track
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_that_would_cross_or_lie_on_one_another_take_tracks_in_order() {
        let run = |top, bottom| Run { top, bottom };
        // Two going right, the further one first: the inner one turns lower or they cross.
        assert_eq!(tracks(&[run(0.0, 50.0), run(20.0, 90.0)]), vec![1, 0]);
        // One comes down where the other goes on down: it turns first.
        assert_eq!(tracks(&[run(60.0, 10.0), run(100.0, 60.0)]), vec![0, 1]);
        assert_eq!(tracks(&[run(0.0, 30.0), run(60.0, 90.0)]), vec![0, 0], "apart, they share one");
    }
}
