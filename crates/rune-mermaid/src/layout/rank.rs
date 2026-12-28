//! Which rank each node of a layered diagram goes on. Every subgraph is ranked on its own, inside
//! out, then stands in its parent as one block as many ranks deep as it holds. A subgraph that
//! leads into another ends before it begins, so its frame hugs its members, instead of stretching
//! over ranks of nodes it doesn't hold. ELK and Mermaid 12's `layered` nest their layouts for the
//! same reason; here only the ranks nest, so edges still cross frames without a detour.

use super::layered::Graph;

/// `[rank]` per node, on a scale where edge `i` spans at least `span(i)`. An edge then runs from
/// its end of lower rank to the other; no two linked nodes share a rank.
pub(super) fn ranks(g: &Graph, chains: &[Vec<usize>], span: &dyn Fn(usize) -> usize) -> Vec<usize> {
    let n = g.sizes.len();
    let chain_of = |v: usize| g.node_cluster[v].map_or(&[][..], |c| chains[c].as_slice());
    // What a container holds: nodes by index and subgraphs after them. The last one is the diagram.
    let root = g.clusters.len();
    let mut units: Vec<Vec<usize>> = vec![Vec::new(); root + 1];
    let mut placed = vec![false; root];
    for v in 0..n {
        let mut within = root;
        for &c in chain_of(v) {
            if !std::mem::replace(&mut placed[c], true) {
                units[within].push(n + c);
            }
            within = c;
        }
        units[within].push(v);
    }
    // Each edge joins two units of the innermost container that holds both its ends.
    let mut links: Vec<Vec<(usize, usize, usize)>> = vec![Vec::new(); root + 1];
    for (i, e) in g.edges.iter().enumerate().filter(|(_, e)| e.from != e.to) {
        let (a, b) = (chain_of(e.from), chain_of(e.to));
        let common = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        let unit = |v: usize, chain: &[usize]| chain.get(common).map_or(v, |c| n + c);
        links[common.checked_sub(1).map_or(root, |k| a[k])].push((unit(e.from, a), unit(e.to, b), span(i)));
    }
    let mut start = vec![0usize; n + root];
    let mut depth = vec![0usize; n + root];
    let mut inner_first: Vec<usize> = (0..root).collect();
    inner_first.sort_by_key(|&c| std::cmp::Reverse(chains[c].len()));
    for c in inner_first.into_iter().chain([root]) {
        rank_units(&units[c], &links[c], &depth, &mut start);
        if c < root {
            depth[n + c] = units[c].iter().map(|&u| start[u] + depth[u]).max().unwrap_or(0);
        }
    }
    (0..n).map(|v| start[v] + chain_of(v).iter().map(|&c| start[n + c]).sum::<usize>()).collect()
}

/// Starts each of `units`, `depth` ranks deep, by the longest path that leads to it. Links back
/// to a unit still being walked, which close a ring, count the other way round.
fn rank_units(units: &[usize], links: &[(usize, usize, usize)], depth: &[usize], start: &mut [usize]) {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); depth.len()];
    for (i, l) in links.iter().enumerate() {
        out[l.0].push(i);
    }
    let mut back = vec![false; links.len()];
    // 0 unseen, 1 on the path walked, 2 finished.
    let mut seen = vec![0u8; depth.len()];
    let mut order = Vec::with_capacity(units.len());
    for &unit in units {
        let mut path = if seen[unit] == 0 { vec![(unit, 0usize)] } else { Vec::new() };
        seen[unit] = seen[unit].max(1);
        while let Some((u, k)) = path.last_mut() {
            let u = *u;
            let Some(&i) = out[u].get(*k) else {
                seen[u] = 2;
                order.push(u);
                path.pop();
                continue;
            };
            *k += 1;
            let to = links[i].1;
            match seen[to] {
                0 => {
                    seen[to] = 1;
                    path.push((to, 0));
                }
                1 => back[i] = true,
                _ => {}
            }
        }
    }
    order.reverse();
    // Finished last first is an order every link runs along, once the ones back are turned.
    let (mut from, mut into) = (vec![Vec::new(); depth.len()], vec![Vec::new(); depth.len()]);
    for (l, back) in links.iter().zip(back) {
        let (a, b) = if back { (l.1, l.0) } else { (l.0, l.1) };
        from[a].push((b, l.2));
        into[b].push((a, l.2));
    }
    for &u in &order {
        start[u] = into[u].iter().map(|&(a, span)| start[a] + depth[a] + span).max().unwrap_or(0);
    }
    // One nothing leads into moves down next to what it leads to, so it doesn't trail a long edge.
    for &u in order.iter().rev().filter(|&&u| into[u].is_empty()) {
        start[u] = from[u].iter().map(|&(b, span)| start[b] - depth[u] - span).min().unwrap_or(start[u]);
    }
}
