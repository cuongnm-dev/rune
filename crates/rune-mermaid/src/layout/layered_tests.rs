use super::*;

fn graph(n: usize, edges: &[(usize, usize)]) -> Graph {
    Graph {
        sizes: vec![[60.0, 30.0]; n],
        reach: vec![24.0; n],
        aside: vec![0.0; n],
        edges: edges.iter().map(|&(from, to)| GEdge { from, to, label: None, minlen: 1, stop: [None; 2] }).collect(),
        node_cluster: vec![None; n],
        clusters: Vec::new(),
        ids: Vec::new(),
    }
}
const SP: Spacing = Spacing { node: 30.0, rank: 40.0, cluster: 10.0, turn: 17.0 };

#[test]
fn a_chain_goes_down_in_a_straight_line() {
    let p = layout(&graph(3, &[(0, 1), (1, 2)]), &SP).unwrap();
    assert!(p.centers[0][1] < p.centers[1][1] && p.centers[1][1] < p.centers[2][1]);
    assert!((p.centers[0][0] - p.centers[2][0]).abs() < 0.5, "{:?}", p.centers);
    assert_eq!(p.centers[1][1] - p.centers[0][1], 30.0 + 40.0, "one rank is a node plus the rank gap");
}

#[test]
fn a_fork_spreads_children_without_overlap_and_centres_the_parent() {
    let p = layout(&graph(3, &[(0, 1), (0, 2)]), &SP).unwrap();
    let (a, b) = (p.centers[1], p.centers[2]);
    assert_eq!(a[1], b[1]);
    assert!((a[0] - b[0]).abs() >= 90.0 - 0.01, "{a:?} {b:?}");
    assert!((p.centers[0][0] - (a[0] + b[0]) / 2.0).abs() < 1.0);
}

#[test]
fn cycles_and_self_loops_lay_out() {
    let p = layout(&graph(3, &[(0, 1), (1, 2), (2, 0), (1, 1)]), &SP).unwrap();
    assert_eq!(p.paths.len(), 4);
    let back = &p.paths[2];
    assert_eq!(back[0][1], p.centers[2][1] - 15.0, "a reversed edge still runs from its source");
    assert_eq!(back[back.len() - 1][1], p.centers[0][1] + 15.0);
    assert!(p.centers.iter().all(|c| c[0].is_finite() && c[1].is_finite()));
}

/// Every stretch of an edge runs along one axis, and an edge a port can line up with has no corner.
#[test]
fn edges_turn_only_at_right_angles() {
    let p = layout(&graph(6, &[(0, 1), (0, 2), (0, 3), (1, 4), (3, 4), (0, 4), (4, 5), (5, 0)]), &SP).unwrap();
    for path in &p.paths {
        assert!(path.windows(2).all(|w| (w[0][0] - w[1][0]).abs() < 0.01 || (w[0][1] - w[1][1]).abs() < 0.01), "{path:?}");
    }
    assert_eq!(p.paths[6].len(), 2, "a lone edge runs straight: {:?}", p.paths[6]);
}

/// An outer group entered from another keeps to ranks of its own: its frame holds its members
/// and no more, however late the edges reach them.
#[test]
fn a_subgraph_is_no_taller_than_its_own_ranks() {
    let mut g = graph(6, &[(0, 1), (1, 2), (2, 3), (3, 4), (3, 5)]);
    let free = GCluster { parent: None, lead: [0.0, 16.0], min_span: [0.0, 0.0] };
    g.clusters = vec![free];
    g.node_cluster[0] = Some(0);
    g.node_cluster[4] = Some(0);
    g.node_cluster[5] = Some(0);
    let p = layout(&g, &SP).unwrap();
    let b = p.clusters[0];
    assert!(b[3] - b[1] < 100.0, "one rank of members: {b:?}");
}

#[test]
fn sibling_clusters_never_overlap_across_layers() {
    let mut g = graph(7, &[(0, 1), (2, 3), (2, 4), (0, 2), (3, 5), (4, 5), (4, 6)]);
    g.clusters = vec![
        GCluster { parent: None, lead: [0.0, 16.0], min_span: [0.0, 0.0] },
        GCluster { parent: None, lead: [0.0, 16.0], min_span: [0.0, 0.0] },
    ];
    g.node_cluster = vec![Some(0), Some(0), Some(1), Some(1), Some(1), None, None];
    let p = layout(&g, &SP).unwrap();
    let (a, b) = (p.clusters[0], p.clusters[1]);
    let apart = a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
    assert!(apart, "{a:?} {b:?}");
    for v in [5, 6] {
        let c = p.centers[v];
        for bx in [a, b] {
            let inside = c[0] > bx[0] && c[0] < bx[2] && c[1] > bx[1] && c[1] < bx[3];
            assert!(!inside, "node {v} at {c:?} inside {bx:?}");
        }
    }
}

/// The shape of `fixtures/plan.mmd`: five subgraphs whose ranks interleave, with edges from
/// one into the next. Sweeps alone ordered the subgraphs differently on different ranks.
#[test]
fn interleaved_subgraphs_keep_one_order_and_never_overlap() {
    let edges = [
        (2, 3), (3, 6), (8, 9), (9, 10), (9, 6), (6, 7), (5, 7), (4, 7), (10, 11), (6, 11), (10, 12), (10, 13),
        (12, 14), (13, 14), (14, 15), (14, 16), (15, 17), (16, 17), (6, 17), (5, 17), (17, 18), (18, 19),
    ];
    let mut g = graph(24, &edges);
    let free = GCluster { parent: None, lead: [0.0, 16.0], min_span: [0.0, 0.0] };
    g.clusters = (0..5).map(|_| GCluster { ..free }).collect();
    g.node_cluster = (0..24).map(|v| Some(match v { 0..=1 => 0, 2..=7 => 1, 8..=11 => 2, 12..=19 => 3, _ => 4 })).collect();
    let p = layout(&g, &SP).unwrap();
    for a in 0..5 {
        for b in a + 1..5 {
            let (x, y) = (p.clusters[a], p.clusters[b]);
            let apart = x[2] <= y[0] || y[2] <= x[0] || x[3] <= y[1] || y[3] <= x[1];
            assert!(apart, "subgraphs {a} and {b} overlap: {x:?} {y:?}");
        }
    }
}

#[test]
fn clusters_stay_contiguous_and_contain_their_members() {
    let mut g = graph(4, &[(0, 1), (0, 2), (0, 3)]);
    g.clusters.push(GCluster { parent: None, lead: [0.0, 16.0], min_span: [0.0, 0.0] });
    g.node_cluster[1] = Some(0);
    g.node_cluster[3] = Some(0);
    let p = layout(&g, &SP).unwrap();
    let b = p.clusters[0];
    for v in [1, 3] {
        let c = p.centers[v];
        assert!(c[0] - 30.0 >= b[0] && c[0] + 30.0 <= b[2] && c[1] - 15.0 >= b[1] + 16.0, "{c:?} in {b:?}");
    }
    let c2 = p.centers[2];
    assert!(c2[0] + 30.0 <= b[0] || c2[0] - 30.0 >= b[2], "a non-member sits outside: {c2:?} {b:?}");
}

#[test]
fn fenwick_crossings_matches_pairwise_on_dense_layer_with_parallel_edges() {
    // 10 nodes on rank 0, 10 nodes on rank 1, 64 edges (above the 32-edge Fenwick threshold),
    // including duplicate/parallel edges and shared endpoints.
    let mut nodes: Vec<LNode> = (0..20)
        .map(|i| LNode {
            kind: Kind::Real,
            rank: usize::from(i >= 10),
            size: [10.0, 10.0],
            cluster: None,
            preds: Vec::new(),
            succs: Vec::new(),
        })
        .collect();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for i in 0..64 {
        let u = (i * 3 + 1) % 10;
        let v = (i * 7 + 2) % 10;
        nodes[u].succs.push(10 + v);
        nodes[10 + v].preds.push(u);
        pairs.push((u, v));
    }
    let layers = vec![(0..10).collect::<Vec<_>>(), (10..20).collect::<Vec<_>>()];
    let mut naive = 0usize;
    for (i, a) in pairs.iter().enumerate() {
        for b in &pairs[i + 1..] {
            if (a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1) {
                naive += 1;
            }
        }
    }
    assert!(naive > 0);
    assert_eq!(crate::layout::order::crossings(&layers, &nodes), naive);
}

/// A chain over a fork stands on one line: evening out the fork's branches would take a node or
/// two of it a few points aside.
#[test]
fn a_chain_over_a_fork_stands_on_one_line() {
    let mut g = graph(10, &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8), (7, 9), (9, 3)]);
    for (size, w) in g.sizes.iter_mut().zip([122.0, 143.0, 195.0, 184.0, 176.0, 129.0, 88.0, 180.0, 136.0, 160.0]) {
        size[0] = w;
    }
    g.reach = g.sizes.iter().map(|s| s[0] / 2.0 - 8.0).collect();
    (g.edges[7].label, g.edges[8].label) = (Some([25.0, 21.0]), Some([45.0, 21.0]));
    let p = layout(&g, &SP).unwrap();
    assert!((4..7).all(|v| p.centers[v][0] == p.centers[v + 1][0]), "{:?}", p.centers);
}
