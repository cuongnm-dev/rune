//! Places along the ranks: edges as straight and as short as the order lets them be, with every
//! node, long edge and subgraph frame a variable of one linear program ([`super::simplex`]), the
//! way Graphviz's `dot` places its nodes and clusters.

use super::layered::{Chain, Graph, Kind, LNode, PORT_GAP, Spacing};
use super::simplex::{Arc, solve};
use super::steady::Memo;

/// What a point of bend costs: a long edge's middle must run straight, its ends bend, and where
/// that is a draw it bends beside the end that shares its node with more edges.
const MIDDLE: i32 = 640;
const END: i32 = 160;
const DRAW: i32 = 10;
/// What a point off the middle of its node's side costs an edge that is alone at both ends: more
/// than evening out the edges beside other nodes, so a chain stands on one line, and less than any
/// bend.
const LONE: i32 = 4;
/// What a node's own width costs to stretch: more than any pull on it.
const STIFF: i32 = 10_000;
/// How hard a node streaming in holds its place along its rank against all that pulls on it.
const HOLD: i32 = 100_000;
/// The reach of a side too short for a lone edge to meet off its middle.
const SHORT: f32 = 16.0;
/// The widest title a frame grows for so that an edge coming in beside it doesn't run through it.
const CLEAR_TITLE: f32 = 260.0;

/// The most points a diagram may have for its ports to move as well, which takes two goes more.
const SLIDE_MOST: usize = 800;

/// The centre of each of `nodes` and the sides of each cluster, along the ranks. `lines` come with
/// their ports set close together, `sides` lists those (`(line, end)`) on each node's upper and
/// lower side in order; an edge that can run straight between two nodes moves its ports for it.
#[allow(clippy::too_many_arguments, reason = "the layered graph's parts")]
pub(super) fn places(g: &Graph, sp: &Spacing, nodes: &[LNode], layers: &[Vec<usize>], lines: &mut [Chain], sides: &[Vec<(usize, usize)>], chains: &[Vec<usize>], held: Option<&Memo>) -> (Vec<f32>, Vec<[f32; 2]>) {
    let chain_of = |v: usize| nodes[v].cluster.map_or(&[][..], |c| chains[c].as_slice());
    let (left, right) = (|c: usize| 1 + nodes.len() + 2 * c, |c: usize| 2 + nodes.len() + 2 * c);
    let half = |v: usize| nodes[v].size[0] / 2.0;
    let far = |v: usize| half(v) + g.aside.get(v).copied().unwrap_or(0.0);
    let mut arcs: Vec<Arc> = Vec::new();
    let mut apart = |from: usize, to: usize, len: f32, weight: i32| arcs.push(Arc { from, to, len: len.ceil() as i32, weight });

    // Neighbours on a rank keep apart, by their frames where they are in different ones.
    for layer in layers {
        for w in layer.windows(2) {
            let (a, b) = (chain_of(w[0]), chain_of(w[1]));
            let common = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            let (from, before) = a.get(common).map_or((1 + w[0], far(w[0])), |&c| (right(c), 0.0));
            let (to, after) = b.get(common).map_or((1 + w[1], half(w[1])), |&c| (left(c), 0.0));
            let solid = |v: usize, chain: &[usize]| chain.len() == common && matches!(nodes[v].kind, Kind::Real | Kind::Dummy(_, true));
            let gap = if solid(w[0], a) && solid(w[1], b) { sp.node } else { sp.node / 2.0 };
            apart(from, to, before + gap + after, 0);
        }
    }
    // Frames hold their members, and are no wider than they must be.
    let mut used = vec![false; g.clusters.len()];
    for (v, node) in nodes.iter().enumerate() {
        let Some(c) = node.cluster else { continue };
        chains[c].iter().for_each(|&c| used[c] = true);
        apart(left(c), 1 + v, sp.cluster + g.clusters[c].lead[0] + half(v), 0);
        apart(1 + v, right(c), far(v) + sp.cluster, 0);
    }
    for (c, k) in g.clusters.iter().enumerate().filter(|(c, _)| used[*c]) {
        apart(left(c), right(c), k.min_span[0], 2);
        if let Some(p) = k.parent {
            apart(left(p), left(c), sp.cluster + g.clusters[p].lead[0], 0);
            apart(right(c), right(p), sp.cluster, 0);
        }
    }
    // Streaming in, a node laid out last time stays there unless new ones need the room, and then
    // only moves on (see [`super::steady`]).
    for (v, at) in held.iter().flat_map(|m| m.along.iter().enumerate()).take(g.sizes.len()) {
        if let Some(at) = at {
            apart(0, 1 + v, *at, HOLD);
        }
    }

    // Where an edge comes in at the top of a frame with a title: the frame, the edge and its step.
    let mut entries: Vec<(usize, usize, usize)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        for (k, w) in l.nodes.windows(2).enumerate() {
            let titled = |c: usize| g.clusters[c].lead[1] > 0.0 && g.clusters[c].min_span[0] <= CLEAR_TITLE && l.stop[1] != Some(c);
            entries.extend(chain_of(w[1]).iter().filter(|c| !chain_of(w[0]).contains(c) && titled(**c)).map(|&c| (c, i, k)));
        }
    }

    let program = Program { g, nodes, sides, entries, bounds: arcs, free: 1 + nodes.len() + 2 * g.clusters.len() };
    // Where two pulls on a side are just as strong any place between them costs the same, and the
    // middle looks best, so each go after the first adds a slight pull there from what it found.
    let new = |v: usize| held.is_none_or(|m| m.along.get(v).copied().flatten().is_none());
    let middles = |lines: &[Chain], x: &[i32]| -> Vec<Pull> {
        let even = sides.iter().enumerate().filter(|(v, s)| !s.is_empty() && s.len().is_multiple_of(2) && new(v / 2));
        even.flat_map(|(v, side)| {
            let pair = [side.len() / 2 - 1, side.len() / 2].map(|at| {
                let (i, k) = side[at];
                (1 + lines[i].beside(k), lines[i].port[k])
            });
            let at = pair.map(|(u, port)| x[u] as f32 - port);
            pair.map(|(u, port)| Pull { from: 1 + v / 2, to: u, ahead: port + (at[0] - at[1]) / 2.0 * if u == pair[0].0 { 1.0 } else { -1.0 }, weight: 1 })
        })
        .collect()
    };
    let mut pulls = Vec::new();
    if nodes.len() <= SLIDE_MOST {
        let (x, _) = program.solve(lines, true, &[]);
        let (x, ports) = program.solve(lines, true, &middles(lines, &x));
        // An edge found to run straight keeps its ports there, and so does the end of a long one
        // that its middle runs straight into; the others' stay close together, in order beside them.
        for (l, ends) in lines.iter_mut().zip(ports) {
            if l.nodes[1..l.nodes.len() - 1].iter().all(|&v| x[1 + v] == x[ends[0]]) && x[ends[0]] == x[ends[1]] {
                l.straight = [true; 2];
            } else if l.nodes.len() > 3 {
                l.straight = [0, 1].map(|k| x[ends[k]] == x[1 + l.beside(k)]);
            }
            for k in (0..2).filter(|&k| l.straight[k]) {
                l.port[k] = (x[ends[k]] - x[1 + l.end(k)]) as f32;
            }
        }
        for (v, side) in sides.iter().enumerate() {
            let gap = port_gap(g.reach[v / 2], side.len());
            for w in side.windows(2) {
                let least = lines[w[0].0].port[w[0].1] + gap;
                let line = &mut lines[w[1].0];
                line.port[w[1].1] = if line.straight[w[1].1] { line.port[w[1].1] } else { line.port[w[1].1].max(least) };
            }
            for w in side.windows(2).rev() {
                let most = lines[w[1].0].port[w[1].1] - gap;
                let line = &mut lines[w[0].0];
                line.port[w[0].1] = if line.straight[w[0].1] { line.port[w[0].1] } else { line.port[w[0].1].min(most) };
            }
        }
        pulls = middles(lines, &x);
    }
    let (x, _) = program.solve(lines, false, &pulls);
    let of = |v: usize| x[v] as f32;
    ((0..nodes.len()).map(|v| of(1 + v)).collect(), (0..g.clusters.len()).map(|c| [of(left(c)), of(right(c))]).collect())
}

/// How far from the middle of a side with `count` ports one may move. A lone edge meets a side
/// this short in its middle: off it, the arrow would look like a slip.
pub(super) fn room(reach: f32, count: usize) -> f32 {
    if count == 1 && reach < SHORT { 0.0 } else { reach }
}

/// The least distance between ports on a side with `count` of them.
fn port_gap(reach: f32, count: usize) -> f32 {
    PORT_GAP.min(2.0 * reach / count.saturating_sub(1).max(1) as f32).floor()
}

/// `to` wants to be `ahead` past `from`.
struct Pull {
    from: usize,
    to: usize,
    ahead: f32,
    weight: i32,
}

struct Program<'a> {
    g: &'a Graph,
    nodes: &'a [LNode],
    sides: &'a [Vec<(usize, usize)>],
    entries: Vec<(usize, usize, usize)>,
    /// What must hold, and the first variable past those it speaks of.
    bounds: Vec<Arc>,
    free: usize,
}

impl Program<'_> {
    /// The cheapest places with every step of `lines` pulling its two points in line, and the
    /// variables their ends are at. With `slide` the ports move too, as far as their node's side
    /// goes, with a slight pull back to where they were.
    fn solve(&self, lines: &[Chain], slide: bool, extra: &[Pull]) -> (Vec<i32>, Vec<[usize; 2]>) {
        let (mut arcs, mut free) = (self.bounds.clone(), self.free);
        let mut ends: Vec<[usize; 2]> = lines.iter().map(|l| [1 + l.end(0), 1 + l.end(1)]).collect();
        let mut pulls: Vec<Pull> = Vec::new();
        let alone = |i: usize| (0..2).all(|k| self.sides[2 * lines[i].end(k) + k].len() == 1);
        if slide {
            for (v, side) in self.sides.iter().enumerate().filter(|(_, s)| !s.is_empty()) {
                let (node, reach) = (1 + v / 2, room(self.g.reach[v / 2], side.len()) as i32);
                // The side's two ends, stiffly held to the node: bounds both ways would be a ring.
                let ends_of_side = [free, free + 1];
                arcs.push(Arc { from: free, to: node, len: reach, weight: STIFF });
                arcs.push(Arc { from: node, to: free + 1, len: reach, weight: STIFF });
                free += 2;
                for (at, &(i, k)) in side.iter().enumerate() {
                    arcs.push(Arc { from: ends_of_side[0], to: free, len: 0, weight: 0 });
                    arcs.push(Arc { from: free, to: ends_of_side[1], len: 0, weight: 0 });
                    if at > 0 {
                        arcs.push(Arc { from: free - 1, to: free, len: port_gap(self.g.reach[v / 2], side.len()) as i32, weight: 0 });
                    }
                    pulls.push(Pull { from: node, to: free, ahead: lines[i].port[k], weight: if alone(i) { LONE } else { 1 } });
                    ends[i][k] = free;
                    free += 1;
                }
            }
        }
        for (l, ends) in lines.iter().zip(&ends) {
            let last = l.nodes.len() - 2;
            let busier = self.nodes[l.end(0)].succs.len() > self.nodes[l.end(1)].preds.len();
            let port = if slide { [0.0; 2] } else { l.port };
            for (k, w) in l.nodes.windows(2).enumerate() {
                let (from, out) = if k == 0 { (ends[0], port[0]) } else { (1 + w[0], 0.0) };
                let (to, into) = if k == last { (ends[1], port[1]) } else { (1 + w[1], 0.0) };
                let weight = match (k == 0, k == last) {
                    _ if l.straight == [true; 2] && !slide => MIDDLE,
                    (true, false) => END - DRAW * i32::from(busier),
                    (false, true) => END - DRAW * i32::from(!busier),
                    _ => MIDDLE,
                };
                pulls.push(Pull { from, to, ahead: out - into, weight });
            }
        }
        // An edge that comes in at the top passes to the right of the title.
        for &(c, i, k) in &self.entries {
            let l = &lines[i];
            let (to, port) = if k + 2 == l.nodes.len() { (ends[i][1], if slide { 0.0 } else { l.port[1] }) } else { (1 + l.nodes[k + 1], 0.0) };
            arcs.push(Arc { from: 1 + self.nodes.len() + 2 * c, to, len: (self.g.clusters[c].min_span[0] - port).ceil() as i32, weight: 0 });
        }
        for p in pulls.iter().chain(extra) {
            // A third point past both is as far from them as they are from where they should be.
            arcs.push(Arc { from: p.from, to: free, len: p.ahead.round() as i32, weight: p.weight });
            arcs.push(Arc { from: p.to, to: free, len: 0, weight: p.weight });
            free += 1;
        }
        (solve(free, arcs), ends)
    }
}
