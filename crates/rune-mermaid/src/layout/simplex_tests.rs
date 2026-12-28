use super::*;

fn arc(from: usize, to: usize, len: i32, weight: i32) -> Arc {
    Arc { from, to, len, weight }
}

#[test]
fn every_arc_holds_and_the_heavy_ones_are_taut() {
    // 1 and 2 stand 10 apart; 3 follows 1 by 4 or more, dearly, and 2 lightly.
    let arcs = vec![arc(1, 2, 10, 0), arc(1, 3, 4, 5), arc(3, 2, 0, 1)];
    let x = solve(4, arcs.clone());
    assert!(arcs.iter().all(|a| x[a.to] - x[a.from] >= a.len), "{x:?}");
    assert_eq!((x[3] - x[1], x[2] - x[1]), (4, 10));
}

#[test]
fn a_node_pulled_by_its_neighbours_lines_up_with_the_middle_one() {
    // 1, 2, 3 in a row 30 apart; 4 wants to be level with each (5, 6, 7 past both ends of a pair).
    let mut arcs = vec![arc(1, 2, 30, 0), arc(2, 3, 30, 0)];
    for (v, aux) in [(1, 5), (2, 6), (3, 7)] {
        arcs.extend([arc(v, aux, 0, 1), arc(4, aux, 0, 1)]);
    }
    let x = solve(8, arcs);
    assert_eq!((x[4], x[2] - x[1], x[3] - x[2]), (x[2], 30, 30), "{x:?}");
}

#[test]
fn arcs_that_close_a_ring_are_dropped_instead_of_hanging() {
    let x = solve(4, vec![arc(1, 2, 5, 1), arc(2, 3, 5, 1), arc(3, 1, 5, 1)]);
    assert_eq!((x[2] - x[1], x[3] - x[2]), (5, 5), "{x:?}");
}

#[test]
fn parts_with_nothing_between_them_stay_at_the_origin() {
    assert_eq!(solve(3, vec![]), vec![0, 0, 0]);
    assert_eq!(solve(3, vec![arc(0, 2, 7, 3)]), vec![0, 0, 7]);
}
