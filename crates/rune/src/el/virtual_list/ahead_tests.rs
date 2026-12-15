use super::*;

fn list() -> VirtualList {
    let mut v = VirtualList { viewport: 200.0, indexed: true, ..Default::default() };
    v.set_estimate(20.0);
    v.set_keys((0..200).map(|i| format!("r{i}")).collect(), 0, None);
    v.set_overscan(clamp_virtual_overscan(0.5, 0.25));
    v
}

#[test]
fn lays_out_the_rows_past_the_overscan_nearest_first_then_stops() {
    let mut v = list();
    // Row 100 at the top: the window mounts 95..115, an overscan of 5 rows either side.
    v.select(2000.0, false, None);
    assert_eq!(v.range, 95..115);
    let mut order = Vec::new();
    while let Some(r) = v.next_ahead(2000.0, false, 300.0) {
        order.push(r);
        let key = v.keys[r].clone();
        v.ahead.laid(key, 300.0);
        assert!(order.len() <= 30, "never stops: {order:?}");
    }
    // A viewport past the overscan either side, 10 rows, alternating outward from the window.
    assert_eq!(order[..4], [94, 115, 93, 116]);
    order.sort_unstable();
    assert_eq!(order, (85..95).chain(115..125).collect::<Vec<_>>());
    // Rows laid out at another width wrap differently: they are laid out again.
    assert_eq!(v.next_ahead(2000.0, false, 320.0), Some(94));
    v.ahead.clear();
    assert_eq!(v.next_ahead(2000.0, false, 300.0), Some(94));
}

#[test]
fn a_row_mounted_and_left_again_is_laid_out_again() {
    let mut v = list();
    v.select(2000.0, false, None);
    while let Some(r) = v.next_ahead(2000.0, false, 300.0) { let k = v.keys[r].clone(); v.ahead.laid(k, 300.0); }
    // Down four rows, the rows laid out above stay in reach and 115..119 mount.
    v.select(2080.0, false, None);
    assert_eq!(v.range, 99..119);
    v.select(2000.0, false, None);
    // Back where it was: the cache may have let the rows mounted since go.
    assert_eq!(v.next_ahead(2000.0, false, 300.0), Some(115));
}

#[test]
fn a_list_at_its_start_lays_out_below_only() {
    let mut v = list();
    v.select(0.0, false, None);
    assert_eq!(v.next_ahead(0.0, false, 300.0), Some(v.range.end));
    v.horizontal = true;
    assert_eq!(v.next_ahead(0.0, false, 300.0), None);
}

#[test]
fn a_row_laid_out_ahead_then_left_out_of_reach_is_laid_out_again() {
    let mut v = list();
    v.select(2000.0, false, None);
    while let Some(r) = v.next_ahead(2000.0, false, 300.0) { let k = v.keys[r].clone(); v.ahead.laid(k, 300.0); }
    // Far down, rows 85..95 laid out above are out of reach: the cache may drop them.
    v.select(3000.0, false, None);
    v.select(2000.0, false, None);
    assert_eq!(v.next_ahead(2000.0, false, 300.0), Some(94));
}
