//! Frames around a table and around a rendered display equation, as
//! [`Markdown::code_frame`] frames a code block: [`Markdown::table_frame`],
//! [`Markdown::table_rows`] and [`Markdown::math_frame`]; and the looks of a whole document, block by
//! block and row by row: [`Markdown::block_frame`] and [`Markdown::table_row_frame`].

use std::hash::Hash;
use std::rc::Rc;

use rune::El;

use super::{Block, Markdown};

pub(super) type TableFrameFn = Rc<dyn Fn(El, &TableFrame<'_>) -> El>;
pub(super) type TableRowsFn = Rc<dyn Fn(usize) -> Option<usize>>;
pub(super) type BlockFrameFn = Rc<dyn Fn(El, &BlockFrame<'_>) -> El>;
pub(super) type RowFrameFn = Rc<dyn Fn(El, &RowFrame) -> El>;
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

/// What a top-level block of a document is.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    /// Its level, 1 to 6.
    Heading(u8),
    List,
    /// A block quote, or a GitHub alert of a kind.
    Quote(Option<super::Alert>),
    Table,
    /// Code, a diff, a diagram, a picture or a rule.
    Other,
}

/// A top-level block [`Markdown::block_frame`] is given.
#[non_exhaustive]
pub struct BlockFrame<'a> {
    /// Its key: the one from [`Markdown::block_keys`], else its place (`b0`).
    pub key: &'a str,
    pub kind: BlockKind,
}

/// A table's row [`Markdown::table_row_frame`] is given.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowFrame {
    /// Its place among the body's rows; `None` for the header.
    pub row: Option<usize>,
    /// How many body rows the table draws.
    pub rows: usize,
    /// Every cell that has words is bold throughout: how Markdown writes a total.
    pub strong: bool,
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
    /// Restyles each top-level block with `f`: a heading's [`El::align`], a paragraph's
    /// [`El::justify`] or [`El::text_indent`], or an element of the app's own in its place. The
    /// block's key, the space above it and its width go on what `f` returns. Pass
    /// [`Self::block_frame_key`] when `f` captures state.
    ///
    /// ```
    /// # use rune::Align;
    /// # use rune_kit::{Markdown, markdown::BlockKind};
    /// # let src = "";
    /// # let _ =
    /// Markdown::new(src).block_frame(|el, b| if b.kind == BlockKind::Heading(1) { el.align(Align::Center) } else { el })
    /// # ;
    /// ```
    pub fn block_frame(mut self, f: impl Fn(El, &BlockFrame<'_>) -> El + 'static) -> Self {
        self.block_frame = Some(Rc::new(f));
        self
    }

    /// Cache key for [`Self::block_frame`] and [`Self::table_row_frame`]: everything their closures
    /// capture. It joins every block's cache key.
    pub fn block_frame_key(mut self, key: impl Hash) -> Self {
        self.block_frame_key = Some(crate::syntax::hash_of(key));
        self
    }

    /// Restyles each row of a table with `f`: the rules a statement sets over its totals. The rules
    /// of the style ([`crate::MarkdownStyle::table_rules`]) stand between the rows `f` returns.
    pub fn table_row_frame(mut self, f: impl Fn(El, &RowFrame) -> El + 'static) -> Self {
        self.table_row_frame = Some(Rc::new(f));
        self
    }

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

impl super::render::Renderer<'_> {
    /// `e`, the drawn block `b`, as [`Markdown::block_frame`] restyles it.
    pub(super) fn framed_block(&self, e: El, b: &Block, key: &str, top_level: bool) -> El {
        let Some(f) = self.block_frame.as_ref().filter(|_| top_level) else { return e };
        let kind = match b {
            Block::Para(_) => BlockKind::Paragraph,
            Block::Heading(l, _) => BlockKind::Heading(*l),
            Block::List { .. } => BlockKind::List,
            Block::Quote(alert, _) => BlockKind::Quote(*alert),
            Block::Table(_) => BlockKind::Table,
            Block::Code(_) | Block::Diff(_) | Block::Mermaid(_) | Block::Image { .. } | Block::Rule => BlockKind::Other,
        };
        f(e, &BlockFrame { key, kind })
    }
}
