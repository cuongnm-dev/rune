//! Soft wrap opportunities inside inline code (mono spans): after a run of `_`, `/`, `.`, `:` or
//! `,`, so a long identifier or path wraps at its parts ("latency_reports_no_" /
//! "percentiles") and a mid-word break stays the `overflow-wrap: anywhere` last resort.
//!
//! Method: rustdoc's `EscapeBodyTextWithWbr` (`src/librustdoc/html/escape.rs`), which puts a
//! `<wbr>` after a run of `_` and after `::`, never after a span's first character, and leaves
//! text under 8 bytes whole; we add `/`, `.` and `,` for paths and lists, skip a `.` or `,`
//! between digits ("1.5", "9,000"), and raise the length gate to [`LONG_CODE`].
//! Copied text is unchanged: the opportunities are a line-break override, not inserted
//! characters. Rejected: inserting U+200B, which changes byte offsets, copies and search;
//! rustdoc's camelCase breaks, which split words a reader keeps whole.

use std::ops::Range;

/// The shortest code span, in bytes, that breaks at its separators. A shorter one (about 300 pt
/// of 13 pt mono, under half a reply's column) moves to the next line whole, as a chip should
/// when the gap it leaves is small; a longer one would leave most of a line empty, or take the
/// mid-word last resort.
pub(super) const LONG_CODE: usize = 40;

/// Whether a soft wrap opportunity is forced between `before` and `after`, `after` at byte
/// `at` of the text, given the text's sorted, non-overlapping inline code byte ranges (`prev`
/// is the character before `before`); `None` defers to the other rules, as it does in a span
/// shorter than [`LONG_CODE`].
pub(super) fn opportunity(code: &[Range<usize>], prev: Option<char>, before: char, after: char, at: usize) -> Option<bool> {
    if !matches!(before, '_' | '/' | '.' | ':' | ',') || after == before || after.is_whitespace() {
        return None;
    }
    if matches!(before, '.' | ',') && after.is_ascii_digit() && prev.is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    // The span holding `after`; `before` (one ASCII byte) must not be the span's first character.
    let i = code.partition_point(|r| r.end <= at);
    code.get(i).filter(|r| r.start + 2 <= at && at < r.end && r.len() >= LONG_CODE).map(|_| true)
}
