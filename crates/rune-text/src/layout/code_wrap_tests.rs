//! Soft wrap opportunities inside inline code (`code_wrap`).

use super::code_wrap::{LONG_CODE, opportunity};

/// The byte offsets after which `s`, one code span padded to [`LONG_CODE`] with spaces, may
/// break.
fn breaks(s: &str) -> Vec<usize> {
    let span = 0..s.len().max(LONG_CODE);
    let code = std::slice::from_ref(&span);
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    (1..chars.len())
        .filter(|&i| opportunity(code, i.checked_sub(2).map(|j| chars[j].1), chars[i - 1].1, chars[i].1, chars[i].0) == Some(true))
        .map(|i| chars[i].0)
        .collect()
}

#[test]
fn breaks_after_each_run_of_separators() {
    assert_eq!(breaks("a_b/c.d"), [2, 4, 6]);
    assert_eq!(breaks("std::fmt::Display"), [5, 10]);
    assert_eq!(breaks("x__y"), [3]);
    assert_eq!(breaks("a,b"), [2]);
}

#[test]
fn keeps_numbers_leading_separators_and_spaces_whole() {
    assert_eq!(breaks("1.5"), Vec::<usize>::new());
    assert_eq!(breaks("9,000"), Vec::<usize>::new());
    assert_eq!(breaks("_private"), Vec::<usize>::new());
    assert_eq!(breaks("a: b"), Vec::<usize>::new());
}

#[test]
fn only_inside_code_spans() {
    assert_eq!(opportunity(&[0..4, 50..100], Some('a'), '_', 'b', 6), None);
    assert_eq!(opportunity(std::slice::from_ref(&(4..60)), Some('a'), '_', 'b', 6), Some(true));
    assert_eq!(opportunity(std::slice::from_ref(&(4..20)), Some('a'), '_', 'b', 6), None, "a short span moves whole");
}
