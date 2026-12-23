//! Frames around a table and around a rendered display equation, as
//! [`Markdown::code_frame`] frames a code block: [`Markdown::table_frame`],
//! [`Markdown::table_rows`] and [`Markdown::math_frame`].

use std::hash::Hash;
use std::rc::Rc;

use rune::El;

use super::Markdown;

pub(super) type TableFrameFn = Rc<dyn Fn(El, &TableFrame<'_>) -> El>;
pub(super) type TableRowsFn = Rc<dyn Fn(usize) -> Option<usize>>;
pub(super) type MathFrameFn = Rc<dyn Fn(El, &MathFrame<'_>) -> El>;

/// A table [`Markdown::table_frame`] is wrapping.
#[non_exhaustive]
pub struct TableFrame<'a> {
    /// Where the table starts in the source, as a byte offset: its identity, which stays put
    /// while a reply streams in after it (rejected: an ordinal among tables, which a cached
    /// block skips over without counting).
    pub at: usize,
    /// The table as written: its lines of the source, header to last row (inside a quote or a
    /// list, with their markers).
    pub source: &'a str,
    /// How many body rows it has.
    pub rows: usize,
    /// How many of them it draws ([`Markdown::table_rows`]; `rows` when uncapped).
    pub shown: usize,
    /// The table is still arriving.
    pub open: bool,
    /// How far it overhangs each side of the text column ([`crate::MarkdownStyle::breakout`]), or
    /// its far side alone under [`crate::MarkdownStyle::table_breakout_end`]; 0 when it stays in
    /// it. The frame is placed at the widened width.
    pub room: f32,
    /// How wide the table draws, when [`crate::MarkdownStyle::text_width`] is known: narrower
    /// than its frame when its columns need less, so a frame can stand its controls at the
    /// table's own edge.
    pub width: Option<f32>,
}

/// A rendered display equation [`Markdown::math_frame`] is wrapping. One that fails to render
/// shows as a code block, through [`Markdown::code_frame`].
#[non_exhaustive]
pub struct MathFrame<'a> {
    /// Its place among the document's fenced blocks (code, diagrams and math), counted from 0,
    /// as [`super::CodeFrame::index`] counts them.
    pub index: usize,
    /// Its TeX as written in the fence.
    pub source: &'a str,
}

impl Markdown {
    /// Wraps each table with `f`, which gets the drawn table and a [`TableFrame`] describing
    /// it: a toolbar that copies [`TableFrame::source`], or a "Show all" row under a table that
    /// [`Self::table_rows`] cut short. Pass [`Self::table_frame_key`] when `f` captures state.
    ///
    /// ```
    /// # use rune::{El, col};
    /// # use rune_kit::Markdown;
    /// # fn copy_button(_: &str) -> El { col() }
    /// # let src = "";
    /// # let _ =
    /// Markdown::new(src).table_frame(|table, t| col().key(format!("table-{}", t.at)).child(copy_button(t.source)).child(table))
    /// # ;
    /// ```
    pub fn table_frame(mut self, f: impl Fn(El, &TableFrame<'_>) -> El + 'static) -> Self {
        self.table_frame = Some(Rc::new(f));
        self
    }

    /// Draws only the first `n` body rows of the table at source offset `at` when `f(at)` is
    /// `Some(n)` ([`TableFrame::at`]); `None` draws them all.
    pub fn table_rows(mut self, f: impl Fn(usize) -> Option<usize> + 'static) -> Self {
        self.table_rows = Some(Rc::new(f));
        self
    }

    /// Cache key for [`Self::table_frame`] and [`Self::table_rows`]: everything their closures
    /// capture beyond the [`TableFrame`] they get (which rows are shown, a copied tick). It joins
    /// every block's cache key, so a change redraws the document's cached blocks once.
    pub fn table_frame_key(mut self, key: impl Hash) -> Self {
        self.table_frame_key = Some(crate::syntax::hash_of(key));
        self
    }

    /// Wraps each rendered display equation (a closed ```` ```latex ```` or ```` ```math ````
    /// fence) with `f`: a button that copies [`MathFrame::source`].
    pub fn math_frame(mut self, f: impl Fn(El, &MathFrame<'_>) -> El + 'static) -> Self {
        self.math_frame = Some(Rc::new(f));
        self
    }
}
