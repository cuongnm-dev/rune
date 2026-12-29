//! A layered (Sugiyama) layout for flowcharts and state diagrams, top to bottom, with right-angled
//! edges: ranks nested by subgraph ([`super::rank`]) on a doubled scale (so edge labels get a rank
//! of their own), long edges split by dummy nodes, barycentre ordering sweeps that keep subgraphs
//! contiguous ([`super::order`]), places along the ranks by network simplex ([`super::along`]),
//! and a track for every sideways run between two ranks ([`super::channel`]). Other directions
//! transpose or mirror the result.

use super::along;
use super::channel::{Run, tracks};
use super::order::{hold_sides, order_layers, positions};
use super::rank::ranks;
use super::steady::{self, Memo};

/// The most ranks one edge asks to span (`minlen`); longer links draw this long.
pub const MAX_MINLEN: usize = 8;

/// The most points long edges may add before a graph is left unlaid (see [`layout`]).
const MAX_DUMMIES: usize = 3000;

/// Between two sideways runs, one above the other.
const TRACK: f32 = 10.0;
/// The least distance between two edges' ends on the same side of a node (an arrowhead's width
/// and a little air), and the distance they take where nothing pulls them further apart.
pub(super) const PORT_GAP: f32 = 14.0;
const PORTS: f32 = 18.0;
/// How far a port moves to meet its edge straight on.
const SLIP: f32 = 12.0;
/// Between an edge going up from a gap and one going down into it: room for a corner and a hop.
const PASS: f32 = 13.0;

/// What to lay out. Sizes are in the layout's own axes: `[along a layer, across layers]`.
pub struct Graph {
    pub sizes: Vec<[f32; 2]>,
    /// How far from its centre along its rank an edge may meet each node.
    pub reach: Vec<f32>,
    /// Room kept past each node's far side along its rank, for a loop there.
    pub aside: Vec<f32>,
    pub edges: Vec<GEdge>,
    /// Each node's innermost cluster.
    pub node_cluster: Vec<Option<usize>>,
    pub clusters: Vec<GCluster>,
    /// Each node's name, which a build of a diagram streaming in knows it by (empty: by index).
    pub ids: Vec<String>,
}

pub struct GEdge {
    pub from: usize,
    pub to: usize,
    /// The label's size (same axes as nodes).
    pub label: Option<[f32; 2]>,
    /// Ranks the edge spans at least (`-->` 1, `--->` 2, …).
    pub minlen: usize,
    /// `[from, to]`: the cluster on whose border that end stops, short of its node.
    pub stop: [Option<usize>; 2],
}

pub struct GCluster {
    pub parent: Option<usize>,
    /// Extra room at the cluster's leading edge along each axis (`[along, across]`), for its title.
    pub lead: [f32; 2],
    /// Minimum span along the horizontal screen axis (`[min_along, min_across]`) so titles fit.
    pub min_span: [f32; 2],
}

pub struct Spacing {
    pub node: f32,
    pub rank: f32,
    pub cluster: f32,
    /// Between a sideways run and the nodes or frames above and below it, where an edge still has
    /// its corner to turn and its head to draw.
    pub turn: f32,
}

/// Where everything went, in layout axes, with the origin at the top-left of the content.
pub struct Placed {
    pub centers: Vec<[f32; 2]>,
    /// Per edge: the corners of its way from its source's side to its target's (in edge
    /// direction), each stretch along one axis. A loop has only its node's centre.
    pub paths: Vec<Vec<[f32; 2]>>,
    pub labels: Vec<Option<[f32; 2]>>,
    /// Per cluster: `[x0, y0, x1, y1]`.
    pub clusters: Vec<[f32; 4]>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Real,
    /// A point on edge `e`; `true` for the one carrying its label.
    Dummy(usize, bool),
    /// Keeps a subgraph's place on a rank it holds nothing on.
    Filler,
}

pub(super) struct LNode {
    pub(super) kind: Kind,
    pub(super) rank: usize,
    pub(super) size: [f32; 2],
    pub(super) cluster: Option<usize>,
    pub(super) preds: Vec<usize>,
    pub(super) succs: Vec<usize>,
}

/// An edge between two ranks, lower one first: its nodes from end to end, and how far from the
/// centre of each end node it meets it.
pub(super) struct Chain {
    pub(super) edge: usize,
    pub(super) nodes: Vec<usize>,
    pub(super) port: [f32; 2],
    pub(super) stop: [Option<usize>; 2],
    /// Whether it was found to run straight into each end.
    pub(super) straight: [bool; 2],
    turned: bool,
}

/// `None` when long edges would need more than [`MAX_DUMMIES`] points: such a chart is too
/// tangled to read at markdown width, and every later step grows with that count.
pub fn layout(g: &Graph, sp: &Spacing) -> Option<Placed> {
    steady::layout(&g.ids, |held| place(g, sp, held))
}

/// [`layout`], holding to `held` while a diagram streams in (see [`steady`]).
fn place(g: &Graph, sp: &Spacing, held: Option<&Memo>) -> Option<(Placed, Memo)> {
    let n = g.sizes.len();
    let chains: Vec<Vec<usize>> = (0..g.clusters.len())
        .map(|c| {
            let mut v: Vec<usize> = std::iter::successors(Some(c), |&c| g.clusters[c].parent).take(g.clusters.len()).collect();
            v.reverse();
            v
        })
        .collect();
    let chain_of = |c: Option<usize>| c.map_or(&[][..], |c| chains[c].as_slice());

    // 1. Ranks, doubled: every edge spans at least two, so its label has a rank to itself.
    let span = |i: usize| 2 * g.edges[i].minlen.clamp(1, MAX_MINLEN);
    let mut rank = ranks(g, &chains, &span);
    let turned: Vec<bool> = g.edges.iter().map(|e| rank[e.from] > rank[e.to]).collect();
    if let Some(m) = held {
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&v| rank[v]);
        let mut into: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, e) in g.edges.iter().enumerate().filter(|(_, e)| e.from != e.to) {
            into[if turned[i] { e.from } else { e.to }].push(i);
        }
        for v in order {
            let floor = rank[v].max(m.rank.get(v).copied().unwrap_or(0));
            rank[v] = into[v].iter().map(|&i| rank[g.edges[i].from + g.edges[i].to - v] + span(i)).fold(floor, usize::max);
        }
    }
    let ranks = rank.iter().max().map_or(0, |r| r + 1);
    // The ranks each cluster spans, and the first node on each of the two.
    let mut spans: Vec<Option<[usize; 2]>> = vec![None; g.clusters.len()];
    for v in 0..n {
        for &c in chain_of(g.node_cluster[v]) {
            let [lo, hi] = *spans[c].get_or_insert([v, v]);
            spans[c] = Some([if rank[v] < rank[lo] { v } else { lo }, if rank[v] > rank[hi] { v } else { hi }]);
        }
    }
    let on = |c: usize, r: usize| spans[c].is_some_and(|[a, b]| (rank[a]..=rank[b]).contains(&r));

    // 2. The layered graph: real nodes, then one dummy per rank an edge crosses, and one where a
    // cluster has nothing on a rank it spans, so nothing else takes its place there.
    let mut nodes: Vec<LNode> = (0..n)
        .map(|v| LNode { kind: Kind::Real, rank: rank[v], size: g.sizes[v], cluster: g.node_cluster[v], preds: Vec::new(), succs: Vec::new() })
        .collect();
    let mut lines: Vec<Chain> = Vec::new();
    for (i, e) in g.edges.iter().enumerate().filter(|(_, e)| e.from != e.to) {
        let (mut ends, mut stop) = ([e.from, e.to], e.stop);
        if turned[i] {
            ends.reverse();
            stop.reverse();
        }
        // An end on a cluster's border counts as the member next to it.
        for k in 0..2 {
            if let Some(s) = stop[k].and_then(|c| spans[c]) {
                ends[k] = s[1 - k];
            } else {
                stop[k] = None;
            }
        }
        let [a, b] = ends;
        let (ca, cb) = (chain_of(g.node_cluster[a]), chain_of(g.node_cluster[b]));
        let common = ca.iter().zip(cb).take_while(|(x, y)| x == y).count();
        let mut line = vec![a];
        for r in rank[a] + 1..rank[b] {
            // It passes each end's own clusters inside them, to leave and enter by their ends.
            let deepest = |c: &[usize]| c.iter().skip(common).take_while(|&&c| on(c, r)).last().copied();
            let label = g.edges[i].label.filter(|_| r == rank[a].midpoint(rank[b]));
            line.push(nodes.len());
            nodes.push(LNode {
                kind: Kind::Dummy(i, label.is_some()),
                rank: r,
                size: label.unwrap_or_default(),
                cluster: deepest(ca).or(deepest(cb)).or(common.checked_sub(1).map(|k| ca[k])),
                preds: Vec::new(),
                succs: Vec::new(),
            });
        }
        line.push(b);
        for w in line.windows(2) {
            nodes[w[0]].succs.push(w[1]);
            nodes[w[1]].preds.push(w[0]);
        }
        lines.push(Chain { edge: i, nodes: line, port: [0.0; 2], stop, straight: [false; 2], turned: turned[i] });
        if nodes.len() > n + MAX_DUMMIES {
            return None;
        }
    }
    let mut filled = vec![false; ranks * g.clusters.len()];
    for v in &nodes {
        chain_of(v.cluster).iter().for_each(|c| filled[c * ranks + v.rank] = true);
    }
    for c in 0..g.clusters.len() {
        for r in (0..ranks).filter(|&r| on(c, r) && !filled[c * ranks + r]) {
            nodes.push(LNode { kind: Kind::Filler, rank: r, size: [0.0; 2], cluster: Some(c), preds: Vec::new(), succs: Vec::new() });
        }
    }

    // 3. Order within layers: DFS for a start, then barycentre sweeps; keep the fewest crossings.
    let node_chains: Vec<&[usize]> = nodes.iter().map(|v| chain_of(v.cluster)).collect();
    let parents: Vec<Option<usize>> = g.clusters.iter().map(|c| c.parent).collect();
    let mut layers = order_layers(&nodes, n, ranks, &node_chains, &parents, held);
    hold_sides(&mut layers, &nodes, &lines, &node_chains, &parents);

    // 4. Ports: edges on one side of a node meet it side by side, in the order they come from.
    let pos = positions(&layers, nodes.len());
    let mut sides: Vec<Vec<(usize, usize)>> = vec![Vec::new(); 2 * n];
    for (i, l) in lines.iter().enumerate() {
        for k in (0..2).filter(|&k| l.stop[k].is_none()) {
            sides[2 * l.end(k) + k].push((i, k));
        }
    }
    for (v, side) in sides.iter_mut().enumerate() {
        side.sort_by_key(|&(i, k)| pos[lines[i].beside(k)]);
        let gap = (2.0 * g.reach[v / 2] / side.len().saturating_sub(1).max(1) as f32).min(PORTS);
        for (at, &(i, k)) in side.iter().enumerate() {
            lines[i].port[k] = (at as f32 - (side.len() - 1) as f32 / 2.0) * gap;
        }
    }

    // 5. Places along the ranks, and each subgraph's sides.
    let (x, frames) = along::places(g, sp, &nodes, &layers, &mut lines, &sides, &chains, held);

    // A port close enough to its edge's line moves onto it: a short jog would look like a slip.
    for side in &sides {
        for (at, &(i, k)) in side.iter().enumerate() {
            let port = |j: usize| lines[side[j].0].port[side[j].1];
            let v = lines[i].end(k);
            let want = x[lines[i].beside(k)] - x[v];
            let clear = |j: usize| (want - port(j)).abs() >= PORT_GAP && (want - port(j)).signum() == (at as f32 - j as f32).signum();
            if (want - port(at)).abs() <= SLIP && want.abs() <= along::room(g.reach[v], side.len()) && (at == 0 || clear(at - 1)) && (at + 1 == side.len() || clear(at + 1)) {
                lines[i].port[k] = want;
            }
        }
    }

    // Where two edges cross between ranks, one's upper end passes the other's lower end. A port
    // that would leave those side by side moves off, far enough that one hops over the other.
    let mut steps: Vec<Vec<(usize, usize)>> = vec![Vec::new(); ranks];
    for (i, l) in lines.iter().enumerate() {
        (1..l.nodes.len()).for_each(|s| steps[rank[l.nodes[0]] + s].push((i, s - 1)));
    }
    let mut ways: Vec<Vec<f32>> = lines.iter().map(|l| l.along(&x, &frames)).collect();
    for side in &sides {
        for (at, &(i, k)) in side.iter().enumerate() {
            let v = lines[i].end(k);
            let step = k * (ways[i].len() - 2);
            let [near, far] = [ways[i][step + k], ways[i][step + 1 - k]];
            if (near - far).abs() <= 0.5 {
                continue;
            }
            // The far ends, past this gap, of the edges this one crosses there.
            let passed: Vec<f32> = steps[rank[v] + 1 - k]
                .iter()
                .filter(|&&(j, s)| j != i && (near - ways[j][s + k]) * (far - ways[j][s + 1 - k]) < 0.0)
                .map(|&(j, s)| ways[j][s + 1 - k])
                .collect();
            let clear = |p: f32| passed.iter().all(|q| (p - q).abs() >= PASS);
            let fits = |p: f32| {
                let port = |j: usize| lines[side[j].0].port[side[j].1] + x[v];
                (p - x[v]).abs() <= along::room(g.reach[v], side.len()) && (at == 0 || p - port(at - 1) >= PORT_GAP) && (at + 1 == side.len() || port(at + 1) - p >= PORT_GAP)
            };
            if clear(near) {
                continue;
            }
            let to = passed.iter().flat_map(|q| [q - PASS, q + PASS]).filter(|&p| clear(p) && fits(p)).min_by(|a, b| (a - near).abs().total_cmp(&(b - near).abs()));
            if let Some(to) = to {
                lines[i].port[k] = to - x[v];
                ways[i][step + k] = to;
            }
        }
    }

    // 6. The runs between each two ranks, and each one's track.
    let mut runs: Vec<Vec<(usize, usize, Run)>> = vec![Vec::new(); ranks];
    for (i, l) in lines.iter().enumerate() {
        let at = l.along(&x, &frames);
        for (k, w) in at.windows(2).enumerate().filter(|(_, w)| (w[0] - w[1]).abs() > 0.5) {
            runs[rank[l.nodes[0]] + k + 1].push((i, k, Run { top: w[0], bottom: w[1] }));
        }
    }
    let mut depth_of_runs = vec![0usize; ranks];
    let mut track: Vec<Vec<usize>> = Vec::with_capacity(ranks);
    for (r, runs) in runs.iter().enumerate() {
        let t = tracks(&runs.iter().map(|r| r.2).collect::<Vec<_>>());
        depth_of_runs[r] = t.iter().max().map_or(0, |t| t + 1);
        track.push(t);
    }

    // 7. Layer depths, with room at each cluster's top and bottom.
    let heights: Vec<f32> = layers.iter().map(|l| l.iter().map(|&v| nodes[v].size[1]).fold(0.0, f32::max)).collect();
    let mut inner_first: Vec<usize> = (0..g.clusters.len()).filter(|&c| spans[c].is_some()).collect();
    inner_first.sort_by_key(|&c| std::cmp::Reverse(chains[c].len()));
    let (mut open, mut close) = (vec![0.0f32; ranks], vec![0.0f32; ranks]);
    let mut pads = vec![[0.0f32; 2]; g.clusters.len()];
    for &c in &inner_first {
        let Some([lo, hi]) = spans[c].map(|s| s.map(|v| rank[v])) else { continue };
        pads[c][0] += sp.cluster + g.clusters[c].lead[1];
        pads[c][1] += sp.cluster;
        open[lo] = open[lo].max(pads[c][0]);
        close[hi] = close[hi].max(pads[c][1]);
        if let Some(p) = g.clusters[c].parent {
            for (k, r) in [lo, hi].into_iter().enumerate() {
                if spans[p].is_some_and(|s| rank[s[k]] == r) {
                    pads[p][k] = pads[p][k].max(pads[c][k]);
                }
            }
        }
    }
    let lay = |open: &[f32], close: &[f32]| {
        let (mut y, mut track_y) = (vec![0.0f32; ranks], vec![0.0f32; ranks]);
        let hollow = |r: usize| heights[r] == 0.0 && open[r] == 0.0 && close[r] == 0.0;
        let mut top = 0;
        if ranks > 0 {
            y[0] = open[0] + heights[0] / 2.0;
        }
        while top + 1 < ranks {
            // Down to the next rank with something on it; the runs of all the gaps passed share
            // the room between.
            let next = (top + 1..ranks).find(|&r| !hollow(r)).unwrap_or(ranks - 1);
            let count: usize = depth_of_runs[top + 1..=next].iter().sum();
            let stack = count.saturating_sub(1) as f32 * TRACK;
            let mut room = ((next - top) as f32 * sp.rank / 2.0).max(if count > 0 { 2.0 * sp.turn + stack } else { 0.0 });
            let from = y[top] + heights[top] / 2.0 + close[top];
            let on = open[next] + heights[next] / 2.0;
            // Streaming in, no gap between ranks narrows.
            if let Some((a, b)) = held.and_then(|m| Some((m.depth.get(top)?, m.depth.get(next)?))) {
                room = room.max(b - a - on - (from - y[top]));
            }
            let mut at = from + (room - stack) / 2.0;
            for r in top + 1..=next {
                y[r] = from + room * (r - top) as f32 / (next - top) as f32;
                track_y[r] = at;
                at += depth_of_runs[r] as f32 * TRACK;
            }
            y[next] = from + room + on;
            top = next;
        }
        (y, track_y)
    };
    let (mut y, mut track_y) = lay(&open, &close);

    // 8. Each cluster's frame round its members. One too short for its title gets the room.
    let mut boxes = vec![[f32::MAX, f32::MIN]; g.clusters.len()];
    let mut frame_ys = |y: &[f32]| {
        let mut short = Vec::new();
        boxes.fill([f32::MAX, f32::MIN]);
        for v in nodes.iter().filter(|v| v.kind != Kind::Filler) {
            if let Some(c) = v.cluster {
                boxes[c] = [boxes[c][0].min(y[v.rank] - v.size[1] / 2.0), boxes[c][1].max(y[v.rank] + v.size[1] / 2.0)];
            }
        }
        for &c in &inner_first {
            let mut b = [boxes[c][0] - sp.cluster - g.clusters[c].lead[1], boxes[c][1] + sp.cluster];
            let extra = (g.clusters[c].min_span[1] - (b[1] - b[0])) / 2.0;
            if extra > 0.0 {
                b = [b[0] - extra, b[1] + extra];
                short.push((c, extra));
            }
            boxes[c] = b;
            if let Some(p) = g.clusters[c].parent {
                boxes[p] = [boxes[p][0].min(b[0]), boxes[p][1].max(b[1])];
            }
        }
        short
    };
    let short = frame_ys(&y);
    if !short.is_empty() {
        for (c, extra) in short {
            if let Some([lo, hi]) = spans[c].map(|s| s.map(|v| rank[v])) {
                open[lo] = open[lo].max(pads[c][0] + extra);
                close[hi] = close[hi].max(pads[c][1] + extra);
            }
        }
        (y, track_y) = lay(&open, &close);
        frame_ys(&y);
    }

    // 9. Normalise to the origin.
    let mut lo = [f32::MAX, f32::MAX];
    for (v, node) in nodes.iter().enumerate() {
        lo = [lo[0].min(x[v] - node.size[0] / 2.0), lo[1].min(y[node.rank] - node.size[1] / 2.0)];
    }
    for &c in &inner_first {
        lo = [lo[0].min(frames[c][0]), lo[1].min(boxes[c][0])];
    }
    if lo[0] == f32::MAX || held.is_some() {
        // Streaming in, the last layout's axes stay put, and the drawing keeps its corner (see
        // [`steady::origin`]).
        lo = [0.0, 0.0];
    }
    let at = |v: usize| [x[v] - lo[0], y[nodes[v].rank] - lo[1]];
    let centers = (0..n).map(at).collect();
    let mut paths: Vec<Vec<[f32; 2]>> = g.edges.iter().map(|e| vec![at(e.from)]).collect();
    let mut labels = vec![None; g.edges.len()];
    let mut ty: Vec<Vec<f32>> = lines.iter().map(|l| vec![0.0; l.nodes.len()]).collect();
    for (r, runs) in runs.iter().enumerate() {
        for (&(i, k, _), t) in runs.iter().zip(&track[r]) {
            ty[i][k] = track_y[r] + *t as f32 * TRACK;
        }
    }
    for (l, ty) in lines.iter().zip(&ty) {
        let xs = l.along(&x, &frames);
        let end = |k: usize| match l.stop[k] {
            Some(c) => boxes[c][1 - k],
            None => {
                let v = l.end(k);
                y[nodes[v].rank] + nodes[v].size[1] * (0.5 - k as f32)
            }
        };
        let mut path = vec![[xs[0], end(0)]];
        for (w, &y) in xs.windows(2).zip(ty) {
            if (w[0] - w[1]).abs() > 0.5 {
                path.extend([[w[0], y], [w[1], y]]);
            }
        }
        path.push([xs[xs.len() - 1], end(1)]);
        path.iter_mut().for_each(|p| *p = [p[0] - lo[0], p[1] - lo[1]]);
        if l.turned {
            path.reverse();
        }
        paths[l.edge] = path;
        labels[l.edge] = l.nodes.iter().find(|&&v| matches!(nodes[v].kind, Kind::Dummy(_, true))).map(|&v| at(v));
    }
    let clusters = (0..g.clusters.len())
        .map(|c| if spans[c].is_some() { [frames[c][0] - lo[0], boxes[c][0] - lo[1], frames[c][1] - lo[0], boxes[c][1] - lo[1]] } else { [0.0; 4] })
        .collect();
    let memo = Memo { rank, along: (0..n).map(|v| Some(x[v] - lo[0])).collect(), depth: y.iter().map(|d| d - lo[1]).collect(), ..Memo::default() };
    Some((Placed { centers, paths, labels, clusters }, memo))
}

impl Chain {
    /// Its node at end `k` (0 the upper).
    pub(super) fn end(&self, k: usize) -> usize {
        self.nodes[k * (self.nodes.len() - 1)]
    }

    /// The node next to its end `k`.
    pub(super) fn beside(&self, k: usize) -> usize {
        self.nodes[if k == 0 { 1 } else { self.nodes.len() - 2 }]
    }

    /// Where it is along each rank from end to end. An end on a cluster's border goes straight
    /// on to it where the border is wide enough.
    fn along(&self, x: &[f32], frames: &[[f32; 2]]) -> Vec<f32> {
        let mut at: Vec<f32> = self.nodes.iter().map(|&v| x[v]).collect();
        let last = at.len() - 1;
        for (k, i) in [(0, 0), (1, last)] {
            at[i] = match self.stop[k] {
                Some(c) => x[self.beside(k)].max(frames[c][0] + PORT_GAP).min(frames[c][1] - PORT_GAP),
                None => at[i] + self.port[k],
            };
        }
        at
    }
}

#[cfg(test)]
#[path = "layered_tests.rs"]
mod tests;
