//! An app-wide shift of its weight tokens, as a stylesheet's dark scheme redeclares them: light
//! text on a dark ground reads heavier than the same weight dark on light (irradiation; Apple's and
//! Material's dark themes thin their text for it), so AI Platform's `theme.css` sets
//! `--font-weight-regular/medium/semibold` to 450/550/650 on light and 400/500/600 on dark. Like
//! those custom properties, the shift moves the app's token weights only, exactly: a weight the app
//! did not name (a literal 440, a bold 700, a display 800) keeps its own. Kept as a mask of the
//! named weights in steps of 50, read without a lock.
//!
//! The shift is a grade, not a weight: text shapes, measures and breaks at the token's own weight
//! in every scheme, and only its outlines paint at the shifted one ([`regrade`]), each centred in
//! the advance it was laid out with ([`nudge`]), so a scheme switch never reflows a line, moves a
//! truncation or changes a fold. Method: the `GRAD` axis of Roboto Flex and Material 3 (Google
//! Fonts' axis registry: stroke thickness "without affecting overall width"; web.dev's "Adapting
//! typography to user preferences" lowers it 25 in dark mode), emulated in a face without `GRAD`
//! from its own `wght` masters, as Core Graphics' smoothing dilates a glyph at paint without
//! touching its advance. Measured on Inter 4 (2026-12-22): 50 lighter is 0.0038 em narrower a
//! glyph on average (0.75%), which moved Vietnamese body text's breaks; painting in the light
//! advance moves a glyph's ink centre 0.0003 em on average, 0.002 em uncentred. Rejected: tracking
//! the lighter weight wider by its mean loss (a string whose glyphs lose more than the mean still
//! breaks apart), feeding the shaper the light weight's advances (the same layout through a shaper
//! hook, still painting here), and eroding the light outline (thins counters and terminals the
//! face's own lighter master draws). A static face has no `wght` to paint at and keeps its own.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::{FontRef, GlyphId, MetadataProvider, Tag};

/// `by`'s bits.
static BY: AtomicU32 = AtomicU32::new(0);
/// Bit `w / 50` set for each named weight `w`.
static NAMED: AtomicU32 = AtomicU32::new(0);

/// Shifts the weight each of the `weights` (multiples of 50 up to 1000) paints at by `by` (-50 for
/// a dark ground) from the next text laid out; `0.0` turns it off. Layout keys and memoised views
/// take it in, so a switch repaints every text once without moving any.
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

/// A face's `wght` axis under one shift: its index among `len` axes, and per named weight its
/// normalized coordinate and the shifted weight's.
struct Axis {
    at: usize,
    len: usize,
    moves: Vec<(i16, i16)>,
}

type Fx = std::hash::BuildHasherDefault<rune_motion::Fx>;
/// Per face (blob id, index), its [`Axis`] (None: no `wght`), under the shift `.0`.
type Axes = ((u32, u32), HashMap<(u64, u32), Option<Axis>, Fx>);
/// Per glyph of a regraded face (blob id, index, glyph, paint coordinates' key, layout `wght`), its
/// [`nudge`] in em.
type Nudges = HashMap<(u64, u32, u32, u64, i16), f32, Fx>;
/// Nudges kept before the table starts again: a glyph per face, optical size and weight.
const MAX_NUDGES: usize = 1 << 16;

thread_local! {
    static AXES: RefCell<Axes> = RefCell::default();
    static NUDGES: RefCell<Nudges> = RefCell::default();
}

/// Moves `coords`, a run's normalized coordinates as it shaped in `font`, to where it paints: the
/// `wght` of a named weight to the shifted weight's. Returns the axis and the coordinate it
/// shaped at, which [`nudge`] centres each glyph by; None when the run paints as it shaped.
pub(crate) fn regrade(font: &parley::FontData, coords: &mut Vec<i16>) -> Option<(u16, i16)> {
    let (by, mask) = weight_shift();
    if by == 0.0 {
        return None;
    }
    AXES.with_borrow_mut(|(shift, axes)| {
        if *shift != (by.to_bits(), mask) {
            *shift = (by.to_bits(), mask);
            axes.clear();
        }
        let axis = axes.entry((font.data.id(), font.index)).or_insert_with(|| wght_axis(font, by, mask)).as_ref()?;
        // Harfrust leaves a default instance's coordinates empty.
        let from = coords.get(axis.at).copied().unwrap_or(0);
        let &(_, to) = axis.moves.iter().find(|m| m.0.abs_diff(from) <= 1)?;
        if coords.len() < axis.len {
            coords.resize(axis.len, 0);
        }
        coords[axis.at] = to;
        Some((axis.at as u16, from))
    })
}

fn wght_axis(font: &parley::FontData, by: f32, mask: u32) -> Option<Axis> {
    let font = FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    let axes = font.axes();
    let wght = Tag::new(b"wght");
    let at = axes.iter().position(|a| a.tag() == wght)?;
    // Skrifa normalizes as harfrust does (`fvar`, then `avar`), so a run's coordinate matches.
    let mut loc = vec![NormalizedCoord::default(); axes.len()];
    let mut coord = |w: f32| {
        axes.location_to_slice([(wght, w)], &mut loc);
        loc[at].to_bits()
    };
    let moves = (0..=20u32).filter(|b| mask & 1 << b != 0).map(|b| (coord(b as f32 * 50.0), coord(b as f32 * 50.0 + by)));
    Some(Axis { at, len: axes.len(), moves: moves.filter(|(a, b)| a != b).collect() })
}

/// How far right `glyph` paints from its pen, in em, when [`regrade`] moved a run shaped at `wght`
/// coordinate `from` on axis `at` to `coords` (keyed `key`): half the advance it loses at the
/// painted weight, so its outline sits centred in the advance it was laid out with, as a `GRAD`
/// master's does.
pub(crate) fn nudge(font: &parley::FontData, key: u64, (at, from): (u16, i16), coords: &[i16], glyph: u32) -> f32 {
    NUDGES.with_borrow_mut(|nudges| {
        if nudges.len() >= MAX_NUDGES {
            nudges.clear();
        }
        *nudges.entry((font.data.id(), font.index, glyph, key, from)).or_insert_with(|| {
            let Ok(face) = FontRef::from_index(font.data.as_ref(), font.index) else { return 0.0 };
            let paint: Vec<NormalizedCoord> = coords.iter().map(|&c| NormalizedCoord::from_bits(c)).collect();
            let mut shaped = paint.clone();
            if let Some(c) = shaped.get_mut(at as usize) {
                *c = NormalizedCoord::from_bits(from);
            }
            let advance = |c: &[NormalizedCoord]| face.glyph_metrics(Size::new(1.0), LocationRef::new(c)).advance_width(GlyphId::new(glyph)).unwrap_or(0.0);
            (advance(&shaped) - advance(&paint)) / 2.0
        })
    })
}

#[cfg(test)]
#[path = "weight_shift_tests.rs"]
mod tests;
