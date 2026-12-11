//! An app-wide shift of its weight tokens, as a stylesheet's dark scheme redeclares them: light
//! text on a dark ground reads heavier than the same weight dark on light (irradiation; Apple's and
//! Material's dark themes thin their text for it), so AI Platform's `theme.css` sets
//! `--font-weight-regular/medium/semibold` to 450/550/650 on light and 400/500/600 on dark. Like
//! those custom properties, the shift moves the app's token weights only, exactly: a weight the app
//! did not name (a literal 440, a bold 700, a display 800) keeps its own. Rune applies it where a
//! style enters (an element's font and spans, a field's placeholder, and the free measures), so
//! what an app measures with a token is what the token draws, and one set of tokens serves both
//! schemes. Kept as a mask of the named weights in steps of 50, read without a lock on every
//! element built.

use std::sync::atomic::{AtomicU32, Ordering};

use rune_core::tok::TextStyle;

use crate::Span;

/// `by`'s bits.
static BY: AtomicU32 = AtomicU32::new(0);
/// Bit `w / 50` set for each named weight `w`.
static NAMED: AtomicU32 = AtomicU32::new(0);

/// Shifts each of the `weights` (multiples of 50 up to 1000) by `by` (-50 for a dark ground)
/// from the next element built; `0.0` turns it off. Memoised views rebuild when it changes.
pub fn set_weight_shift(by: f32, weights: &[f32]) {
    NAMED.store(weights.iter().filter_map(|&w| bit(w)).fold(0, |m, b| m | b), Ordering::Relaxed);
    BY.store(by.to_bits(), Ordering::Relaxed);
}

/// The shift [`set_weight_shift`] set, as `(by, mask)`: what a cache keyed on it hashes.
pub fn weight_shift() -> (f32, u32) {
    (f32::from_bits(BY.load(Ordering::Relaxed)), NAMED.load(Ordering::Relaxed))
}

fn bit(w: f32) -> Option<u32> {
    (w % 50.0 == 0.0 && (0.0..=1000.0).contains(&w)).then(|| 1 << (w / 50.0) as u32)
}

/// `weight` moved by `by` when `mask` names it.
pub fn shift_weight(weight: f32, by: f32, mask: u32) -> f32 {
    if bit(weight).is_some_and(|b| mask & b != 0) { weight + by } else { weight }
}

/// `style` at its shifted weight.
pub fn shifted(style: TextStyle) -> TextStyle {
    match weight_shift() {
        (0.0, _) => style,
        (by, mask) => TextStyle { weight: shift_weight(style.weight, by, mask), ..style },
    }
}

/// `spans` with their own weights shifted.
pub fn shifted_spans(spans: &mut [Span]) {
    let (by, mask) = weight_shift();
    if by != 0.0 {
        spans.iter_mut().for_each(|s| s.weight = s.weight.map(|w| shift_weight(w, by, mask)));
    }
}

/// `f` on `style` and `spans` shifted, copying the spans only when one has a weight to move.
pub(crate) fn with_shifted<R>(style: TextStyle, spans: &[Span], f: impl FnOnce(TextStyle, &[Span]) -> R) -> R {
    if weight_shift().0 == 0.0 || spans.iter().all(|s| s.weight.is_none()) {
        return f(shifted(style), spans);
    }
    let mut own = spans.to_vec();
    shifted_spans(&mut own);
    f(shifted(style), &own)
}

#[cfg(test)]
#[path = "weight_shift_tests.rs"]
mod tests;
