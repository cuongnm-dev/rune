use super::{count_coverage, ink_box};

#[test]
fn the_box_leaves_equal_whole_margins() {
    for size in [16, 20, 24, 28, 32] {
        for (long, w, h) in [(false, 37, 90), (false, 55, 90), (true, 150, 90)] {
            let (left, top, width, height) = ink_box(size, long, w, h);
            assert_eq!((size - width - left, size - height - top), (left, top), "{size} {long} {w}x{h}");
            assert!(left > 0 && top > 0);
        }
    }
}

#[test]
fn every_count_stands_in_the_middle_of_its_icon() {
    for size in [16, 20, 24, 32] {
        for count in 1..=10 {
            let cover = count_coverage(count, size).expect("GDI draws it");
            let inked: Vec<(usize, usize)> = cover.iter().enumerate().filter(|(_, v)| **v > 0.0).map(|(i, _)| (i % size as usize, i / size as usize)).collect();
            let span = |axis: fn(&(usize, usize)) -> usize| (inked.iter().map(axis).min().unwrap_or(0), inked.iter().map(axis).max().unwrap_or(0));
            let ((x0, x1), (y0, y1)) = (span(|p| p.0), span(|p| p.1));
            assert_eq!(x0, size as usize - 1 - x1, "{count} at {size}: left and right");
            assert_eq!(y0, size as usize - 1 - y1, "{count} at {size}: top and bottom");
        }
    }
}
