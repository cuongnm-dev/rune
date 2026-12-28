//! Edges of a layered diagram as they are drawn: the layout's corners ([`super::layered`]) with
//! their ends on the nodes' outlines, rounded, and hopping over the edges they cross, as circuit
//! diagrams and Mermaid 12's `lineHops` do, so two crossing edges never read as joined.

use super::draw::{NodeShape, boundary, outline};
use super::layered::Placed;
use crate::canvas::{arc, dist, lerp, unit};

/// How round an edge's corners are, where it has the room.
const CORNER: f32 = 8.0;
/// Half the width of the hop over an edge it crosses.
const HOP: f32 = 4.5;

/// The drawing an edge routes through.
pub(crate) struct Ctx<'a> {
    pub placed: &'a Placed,
    /// Screen sizes and shapes per node.
    pub sizes: Vec<[f32; 2]>,
    pub shapes: Vec<NodeShape>,
    /// The layout's `x` is the screen's `y`.
    pub across: bool,
}

/// An edge's way: its corners and the tips and directions of its heads, in screen points.
pub(crate) struct Route {
    /// From where its line starts, clear of the head there, to where it ends.
    pub corners: Vec<[f32; 2]>,
    pub tips: [[f32; 2]; 2],
    /// Unit directions the heads point, out of the line.
    pub dirs: [[f32; 2]; 2],
    pub label: Option<[f32; 2]>,
}

impl Ctx<'_> {
    /// A layout point on the screen (and back: the map is its own inverse).
    pub(crate) fn screen(&self, p: [f32; 2]) -> [f32; 2] {
        if self.across { [p[1], p[0]] } else { p }
    }

    /// Edge `i`'s way between `ends` (`None` where it stops on a subgraph's border), its line
    /// `insets` short of them. `flip` when it was laid out from its target to its source.
    pub(crate) fn route(&self, i: usize, ends: [Option<usize>; 2], flip: bool, insets: [f32; 2]) -> Route {
        let mut corners: Vec<[f32; 2]> = self.placed.paths[i].iter().map(|&p| self.screen(p)).collect();
        if flip {
            corners.reverse();
        }
        let last = corners.len() - 1;
        let (mut tips, mut dirs) = ([[0.0; 2]; 2], [[0.0; 2]; 2]);
        for (k, at, next) in [(0, 0, 1), (1, last, last - 1)] {
            dirs[k] = unit(corners[next], corners[at]);
            tips[k] = ends[k].map_or(corners[at], |v| self.meet(v, corners[at], dirs[k]));
            let line = dist(tips[k], corners[next]);
            corners[at] = lerp(tips[k], corners[next], (insets[k] / line.max(1e-3)).min(0.9));
        }
        Route { corners, tips, dirs, label: self.placed.labels[i].map(|p| self.screen(p)) }
    }

    /// Where a line through `p` on the box of node `v`, going along `dir` into it, meets its outline.
    fn meet(&self, v: usize, p: [f32; 2], dir: [f32; 2]) -> [f32; 2] {
        let center = self.screen(self.placed.centers[v]);
        // Along the line, and across it.
        let (along, side) = if dir[0].abs() > dir[1].abs() { (0, 1) } else { (1, 0) };
        let poly = outline(self.shapes[v], center, self.sizes[v]);
        let hit = (0..poly.len())
            .filter_map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                let crosses = (a[side] - p[side]) * (b[side] - p[side]) <= 0.0 && (a[side] - b[side]).abs() > 1e-4;
                crosses.then(|| lerp(a, b, (p[side] - a[side]) / (b[side] - a[side])))
            })
            .min_by(|a, b| (a[along] * dir[along]).total_cmp(&(b[along] * dir[along])));
        hit.unwrap_or_else(|| boundary(self.shapes[v], center, self.sizes[v], p))
    }
}

/// How far along `a`→`b` the lines of `others` cross it, in order.
pub(crate) fn crossed<'a>(a: [f32; 2], b: [f32; 2], others: impl Iterator<Item = &'a [[f32; 2]]>) -> Vec<f32> {
    let (along, side) = if (a[0] - b[0]).abs() > (a[1] - b[1]).abs() { (0, 1) } else { (1, 0) };
    let within = |v: f32, a: f32, b: f32| v > a.min(b) + 1.0 && v < a.max(b) - 1.0;
    let mut at: Vec<f32> = others
        .flat_map(|o| o.windows(2))
        .filter(|w| (w[0][along] - w[1][along]).abs() < 0.1 && within(a[side], w[0][side], w[1][side]) && within(w[0][along], a[along], b[along]))
        .map(|w| (w[0][along] - a[along]).abs())
        .collect();
    at.sort_by(f32::total_cmp);
    at
}

/// `corners` as a line to draw, each one rounded. `hops` gives how far along each stretch it
/// crosses another edge, over which it hops where the stretch is long enough.
pub(crate) fn rounded(corners: &[[f32; 2]], hops: impl Fn([f32; 2], [f32; 2]) -> Vec<f32>) -> Vec<[f32; 2]> {
    let last = corners.len() - 1;
    // A stretch between two corners is shared by them; one at an end is all its corner's.
    let room = |i: usize| dist(corners[i], corners[i + 1]) * if i == 0 || i + 1 == last { 0.9 } else { 0.5 };
    let radius = |i: usize| if i == 0 || i == last { 0.0 } else { CORNER.min(room(i - 1)).min(room(i)) };
    let mut out = vec![corners[0]];
    for (i, w) in corners.windows(2).enumerate() {
        let (a, b, d) = (w[0], w[1], unit(w[0], w[1]));
        let (from, to) = (radius(i) + HOP, dist(a, b) - radius(i + 1) - HOP);
        let at = |s: f32, up: f32| {
            // Over a line across it upward, over one down it to the right.
            let n = if d[0].abs() > d[1].abs() { [0.0, -1.0] } else { [1.0, 0.0] };
            [a[0] + d[0] * s + n[0] * up, a[1] + d[1] * s + n[1] * up]
        };
        let hops: Vec<f32> = hops(a, b).into_iter().filter(|s| (from..=to).contains(s)).collect();
        // Edges side by side are crossed in one hop.
        for group in hops.chunk_by(|a, b| b - a < 2.0 * HOP + 3.0) {
            let (first, end) = (group[0], group[group.len() - 1]);
            out.extend(arc([0.0; 2], HOP, HOP, 180.0, 90.0, 6).iter().map(|p| at(first + p[0], p[1])));
            out.extend(arc([0.0; 2], HOP, HOP, 90.0, 0.0, 6).iter().map(|p| at(end + p[0], p[1])));
        }
        let r = radius(i + 1);
        if r > 0.0 {
            let (p, q) = (at(dist(a, b) - r, 0.0), lerp(b, corners[i + 2], r / dist(b, corners[i + 2])));
            // A quarter circle from `p` to `q`, both `r` from the corner `b`.
            let c = [p[0] + q[0] - b[0], p[1] + q[1] - b[1]];
            out.extend((0..=8).map(|k| {
                let (s, t) = (k as f32 / 8.0 * std::f32::consts::FRAC_PI_2).sin_cos();
                [c[0] + (p[0] - c[0]) * t + (q[0] - c[0]) * s, c[1] + (p[1] - c[1]) * t + (q[1] - c[1]) * s]
            }));
        } else {
            out.push(b);
        }
    }
    out.dedup_by(|a, b| dist(*a, *b) < 1e-3);
    out
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
