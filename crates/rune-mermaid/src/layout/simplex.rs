//! Coordinates that make a weighted sum of distances least, by network simplex (Gansner, Koutsofios,
//! North and Vo, "A technique for drawing directed graphs", 1993, as Graphviz places its nodes).
//! Unlike averaging each node with its neighbours, it leaves most of them exactly in line, which
//! right-angled edges need: every near miss would show as a small jog.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// `to` sits at least `len` past `from`, at a cost of `weight` for each point further.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arc {
    pub from: usize,
    pub to: usize,
    pub len: i32,
    pub weight: i32,
}

/// The most arcs and variables looked at before the best answer so far is taken.
const WORK: usize = 40_000_000;

/// The cheapest places for `n` variables. Variable 0 is the origin: it stays at 0, and anything
/// nothing else bounds sits at or past it. Arcs that close a ring can't all hold, so those met
/// last are dropped.
pub(super) fn solve(n: usize, mut arcs: Vec<Arc>) -> Vec<i32> {
    let mut entered = vec![false; n];
    arcs.iter().for_each(|a| entered[a.to] = true);
    arcs.extend((1..n).filter(|&v| !entered[v]).map(|to| Arc { from: 0, to, len: 0, weight: 0 }));
    let mut x = feasible(n, &mut arcs);
    let mut ends: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut excess = vec![0i64; n];
    for (i, a) in arcs.iter().enumerate() {
        ends[a.from].push(i);
        ends[a.to].push(i);
        excess[a.from] += i64::from(a.weight);
        excess[a.to] -= i64::from(a.weight);
    }
    let mut tree = tight_tree(&arcs, &ends, &mut x);
    let slack = |x: &[i32], a: &Arc| x[a.to] - x[a.from] - a.len;
    let (mut up, mut enter, mut leave) = (vec![usize::MAX; n], vec![0usize; n], vec![0usize; n]);
    for _ in 0..WORK / (n + arcs.len()).max(1) {
        // The tree hung from the origin, each node's span in walking order, and what flows
        // through the arc above it: the cost of its whole branch moving a point.
        let mut order = Vec::with_capacity(n);
        let mut stack = vec![0usize];
        up[0] = usize::MAX;
        while let Some(v) = stack.pop() {
            enter[v] = order.len();
            order.push(v);
            for &i in &tree[v] {
                if i != up[v] {
                    let w = arcs[i].from + arcs[i].to - v;
                    up[w] = i;
                    stack.push(w);
                }
            }
        }
        let mut flow = excess.clone();
        let mut size = vec![1usize; n];
        for &v in order.iter().skip(1).rev() {
            let parent = arcs[up[v]].from + arcs[up[v]].to - v;
            flow[parent] += flow[v];
            size[parent] += size[v];
        }
        order.iter().for_each(|&v| leave[v] = enter[v] + size[v]);
        let cut = |v: usize| if arcs[up[v]].from == v { flow[v] } else { -flow[v] };
        let Some(v) = order.iter().skip(1).copied().min_by_key(|&v| cut(v)).filter(|&v| cut(v) < 0) else { break };
        // The branch at `v` moves until another arc is taut, which then holds it instead.
        let within = |w: usize| (enter[v]..leave[v]).contains(&enter[w]);
        let back = arcs[up[v]].from == v;
        let next = arcs.iter().enumerate().filter(|(_, a)| within(a.from) != back && within(a.to) == back).min_by_key(|(_, a)| slack(&x, a));
        let Some((next, by)) = next.map(|(i, a)| (i, slack(&x, a))) else { break };
        for &w in &order[enter[v]..leave[v]] {
            x[w] += if back { -by } else { by };
        }
        let old = up[v];
        for w in [arcs[old].from, arcs[old].to] {
            tree[w].retain(|&i| i != old);
        }
        tree[arcs[next].from].push(next);
        tree[arcs[next].to].push(next);
    }
    x
}

/// Places that keep every arc, each variable as near the origin as they let it.
fn feasible(n: usize, arcs: &mut Vec<Arc>) -> Vec<i32> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut waits = vec![0usize; n];
    for (i, a) in arcs.iter().enumerate() {
        out[a.from].push(i);
        waits[a.to] += 1;
    }
    let mut x = vec![0i32; n];
    let mut done = vec![false; n];
    let mut dropped = vec![false; arcs.len()];
    let mut ready: Vec<usize> = (0..n).filter(|&v| waits[v] == 0).rev().collect();
    let mut rest = 0;
    while let Some(v) = ready.pop().or_else(|| (rest..n).find(|&v| !done[v])) {
        while rest < n && done[rest] {
            rest += 1;
        }
        done[v] = true;
        for &i in &out[v] {
            let a = arcs[i];
            if done[a.to] {
                dropped[i] = true;
                continue;
            }
            x[a.to] = x[a.to].max(x[v] + a.len);
            waits[a.to] -= 1;
            if waits[a.to] == 0 {
                ready.push(a.to);
            }
        }
    }
    let mut at = 0;
    arcs.retain(|_| {
        at += 1;
        !dropped[at - 1]
    });
    x
}

/// A spanning tree of arcs without slack, grown from the origin; the grown part moves onto each
/// next node. Lists each node's tree arcs.
fn tight_tree(arcs: &[Arc], ends: &[Vec<usize>], x: &mut [i32]) -> Vec<Vec<usize>> {
    let mut tree: Vec<Vec<usize>> = vec![Vec::new(); x.len()];
    let mut joined = vec![false; x.len()];
    // How far the grown part has moved; its nodes' places are kept without it, and so are the
    // slacks of the arcs out of it and into it.
    let mut moved = 0;
    let (mut out, mut into) = (BinaryHeap::new(), BinaryHeap::new());
    let mut next = Some(0);
    while let Some(v) = next.take() {
        joined[v] = true;
        x[v] -= moved;
        for &i in &ends[v] {
            let a = arcs[i];
            if a.from == v && !joined[a.to] {
                out.push(Reverse((x[a.to] - x[v] - a.len, i)));
            } else if a.to == v && !joined[a.from] {
                into.push(Reverse((x[v] - x[a.from] - a.len, i)));
            }
        }
        while out.peek().is_some_and(|r| joined[arcs[r.0.1].to]) {
            out.pop();
        }
        while into.peek().is_some_and(|r| joined[arcs[r.0.1].from]) {
            into.pop();
        }
        let ahead = out.peek().map(|r| (r.0.0 - moved, r.0.1));
        let behind = into.peek().map(|r| (r.0.0 + moved, r.0.1));
        let i = match (ahead, behind) {
            (Some(a), b) if b.is_none_or(|b| a.0 <= b.0) => {
                moved += a.0;
                next = Some(arcs[a.1].to);
                a.1
            }
            (_, Some(b)) => {
                moved -= b.0;
                next = Some(arcs[b.1].from);
                b.1
            }
            _ => break,
        };
        tree[arcs[i].from].push(i);
        tree[arcs[i].to].push(i);
    }
    // Back to where the origin is 0.
    let origin = x[0];
    x.iter_mut().for_each(|x| *x -= origin);
    tree
}

#[cfg(test)]
#[path = "simplex_tests.rs"]
mod tests;
