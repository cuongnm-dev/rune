//! Which rows an index-built list lays out ahead of its window: the window's runtime does it
//! between frames (`runtime/commit/prepare.rs`), one row a turn, nearest the viewport first.

use super::VirtualList;
use crate::runtime::HashSet;

/// How far past the overscan rows are laid out ahead, in viewports either side: the rows the
/// next few window moves mount, so a reader scrolling on finds their text already shaped.
pub(crate) const AHEAD: f32 = 1.0;

/// The rows a list has laid out ahead and not mounted since, and the width it laid them out at.
#[derive(Debug, Default)]
pub(crate) struct Ahead {
    #[cfg(not(target_arch = "wasm32"))]
    width: f32,
    keys: HashSet<String>,
}

impl Ahead {
    /// Notes that row `key` was laid out `width` points wide. Rows laid out at another width
    /// wrap differently, so a new width starts the set over.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn laid(&mut self, key: String, width: f32) {
        if width != self.width {
            self.keys.clear();
            self.width = width;
        }
        self.keys.insert(key);
    }

    /// Forgets the rows now mounted: the commit used what was laid out for them, and once they
    /// leave the window the cache may let it go, so they are laid out again if wanted.
    pub(crate) fn mounted(&mut self, keys: &[String]) {
        if self.keys.is_empty() { return; }
        for k in keys { self.keys.remove(k); }
    }

    /// Forgets every row: the window rested and dropped what wasn't on screen.
    pub(crate) fn clear(&mut self) {
        self.keys = HashSet::default();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn has(&self, key: &str, width: f32) -> bool {
        self.width == width && self.keys.contains(key)
    }
}

impl VirtualList {
    /// The span rows are laid out ahead within, around a viewport at `offset`: [`AHEAD`]
    /// viewports past the overscan either side.
    fn reach(&self, offset: f32) -> (f32, f32) {
        let reach = self.viewport * (self.overscan_vp() + AHEAD);
        (offset - reach, offset + self.viewport + reach)
    }

    /// Forgets the rows laid out ahead that the viewport at `offset` left out of reach: the
    /// cache may let their layouts go before the reader comes back, so they are laid out again
    /// once back in reach.
    pub(crate) fn forget_far_ahead(&mut self, offset: f32) {
        if self.ahead.keys.is_empty() { return; }
        let ((lo, hi), pad) = (self.reach(offset), self.pad_start());
        let far: Vec<String> = self.ahead.keys.iter()
            .filter(|k| !self.index_of(k).is_some_and(|r| pad + self.row_end(r + 1) > lo && pad + self.prefix(r) < hi))
            .cloned()
            .collect();
        for k in &far { self.ahead.keys.remove(k); }
    }

    /// The row to lay out ahead next, for a viewport at `offset` (the end when `pinned`) and
    /// rows `width` points wide: of the unmounted rows in reach, the one nearest the viewport
    /// not yet laid out at that width. `None` once they all are, and for lists whose rows
    /// aren't built by index in one vertical column. Native only: the browser has no idle turns.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn next_ahead(&self, offset: f32, pinned: bool, width: f32) -> Option<usize> {
        if !self.indexed || self.horizontal || self.grid_cols > 1 || self.keys.is_empty() || self.viewport <= 0.0 {
            return None;
        }
        let offset = if pinned { self.max_offset() } else { offset.clamp(0.0, self.max_offset()) };
        let (lo, hi) = self.reach(offset);
        let (pad, rows, cur) = (self.pad_start(), self.row_count(), self.mounted_row_range());
        let todo = |r: &usize| !self.ahead.has(&self.keys[*r], width);
        let below = (cur.end.min(rows)..rows).take_while(|&r| pad + self.prefix(r) < hi).find(todo);
        let above = (0..cur.start.min(rows)).rev().take_while(|&r| pad + self.row_end(r + 1) > lo).find(todo);
        match (above, below) {
            (Some(a), Some(b)) => {
                let (gap_above, gap_below) = (offset - (pad + self.row_end(a + 1)), pad + self.prefix(b) - (offset + self.viewport));
                Some(if gap_above <= gap_below { a } else { b })
            }
            (a, b) => a.or(b),
        }
    }
}
