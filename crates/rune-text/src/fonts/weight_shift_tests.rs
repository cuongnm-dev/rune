use super::{bit, shift_weight};

#[test]
fn shifts_the_named_weights_only() {
    let mask = [450.0, 550.0, 650.0].iter().filter_map(|&w| bit(w)).fold(0, |m, b| m | b);
    assert_eq!([450.0, 550.0, 650.0].map(|w| shift_weight(w, -50.0, mask)), [400.0, 500.0, 600.0]);
    // Weights the app did not name keep theirs: a literal 440, a 600 title, bold, display, odd steps.
    assert_eq!([440.0, 600.0, 700.0, 800.0, 455.0].map(|w| shift_weight(w, -50.0, mask)), [440.0, 600.0, 700.0, 800.0, 455.0]);
    assert_eq!(shift_weight(450.0, 0.0, mask), 450.0);
}
