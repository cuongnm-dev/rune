//! GFM tables: columns sized from their content with [`rune::text::measure`], then shared out by
//! flex growth so every row's cells line up without a grid.

use super::*;
use super::style::{TableBody, TableFrame};

#[cfg(test)]
mod card_tests;
mod measure;
pub(super) use measure::auto_layout;
#[cfg(test)]
pub(super) use measure::widest_first_widths;
use measure::Columns;

/// A setter's points: zero when negative, NaN or infinite, so a width never goes non-finite.
pub(super) fn pts(x: f32) -> f32 {
    if x.is_finite() { x.max(0.0) } else { 0.0 }
}

/// How a Markdown table narrows its columns when they do not all fit on one line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TableShrink {
    /// Every column narrows in proportion to its content (the default), as a browser's
    /// automatic table layout does.
    #[default]
    Proportional,
    /// Every column takes an equal share of the width; a column whose content needs less keeps
    /// its natural width and leaves the rest to the wider columns, so short columns stay on one
    /// line while prose columns wrap first.
    WidestFirst,
}

/// Flex growth on cells under [`TableShrink::WidestFirst`] with `table_full_width`: a power of
/// two (`2^20`, exact in `bf16`) that swamps the `1.0` total growth of the trailing gaps while
/// any cell can still grow, so gaps receive space only after every cell reaches its natural width.
const WIDEST_FIRST_CELL_GROW: f32 = 1_048_576.0;

/// `features` with tabular figures on, interned so the result is `'static` like a
/// [`TextStyle`]'s features (a style has few distinct feature lists).
pub(super) fn with_tnum(features: &'static str) -> &'static str {
    if features.is_empty() {
        return "'tnum' 1";
    }
    if features.contains("tnum") {
        return features;
    }
    static INTERNED: std::sync::Mutex<Vec<(&'static str, &'static str)>> = std::sync::Mutex::new(Vec::new());
    let mut interned = INTERNED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&(_, out)) = interned.iter().find(|(f, _)| *f == features) {
        return out;
    }
    let out: &'static str = Box::leak(format!("{features}, 'tnum' 1").into_boxed_str());
    interned.push((features, out));
    out
}

/// The width a column's cells may take on one line, padding included, once the table scrolls: about
/// two dozen characters of body text, a short phrase, and still five columns to a wide window.
const SCROLL_COLUMN: f32 = 180.0;
/// The least a column of longer cells narrows to, padding included, in a table that broke out of
/// the text column ([`MarkdownStyle::breakout`]) before the table scrolls instead: two or three
/// words, so eight columns still fit a thousand points.
const READABLE_COLUMN: f32 = 120.0;

impl MarkdownStyle {
    /// A table's outline and row rules, and its header row's fill.
    pub fn table(mut self, border: Color, header_fill: Color) -> Self {
        self.table_outline = Some(border);
        self.table_frame = None;
        self.table_rule = border;
        self.table_head_fill = header_fill;
        self
    }
    /// The rounded outline around a table, or `None` for none; a rule then runs under the
    /// last row too, as on a web page. A [`Self::table_frame`] draws in its place.
    pub fn table_outline(mut self, outline: Option<Color>) -> Self {
        self.table_outline = outline;
        self.table_frame = None;
        self
    }
    /// The hairline under the header and between rows.
    pub fn table_rules(mut self, c: Color) -> Self {
        self.table_rule = c;
        self
    }
    /// A vertical hairline at the leading edge of every column after the first, the full height of
    /// the row (`None` by default). Takes no layout room, so column widths do not change; in a
    /// right-to-left table it stands on each column's right edge.
    pub fn table_column_rules(mut self, c: Option<Color>) -> Self {
        self.table_col_rule = c;
        self
    }
    /// An overlay drawn over a body row while the pointer is over it (`None` by default), as
    /// CSS's `tbody tr:hover`. The header row never takes it.
    pub fn table_row_hover(mut self, c: Option<Color>) -> Self {
        self.table_row_hover = c;
        self
    }
    /// How columns narrow when a table is wider than its text column
    /// ([`TableShrink::Proportional`] by default).
    pub fn table_shrink(mut self, rule: TableShrink) -> Self {
        self.table_shrink = rule;
        self
    }
    /// The header row's text colour (the body text colour by default).
    pub fn table_header_text(mut self, c: Color) -> Self {
        self.table_head_text = c;
        self
    }
    /// The header row's fill alone (`table` sets it with the border).
    pub fn table_header_fill(mut self, c: Color) -> Self {
        self.table_head_fill = c;
        self
    }
    /// The hairline under the header row, when it should stand out from the row rules, as a
    /// web `th { border-bottom }` in a stronger colour than the `td`s'. The row rule colour
    /// by default.
    pub fn table_header_rule(mut self, c: Color) -> Self {
        self.table_head_rule = Some(c);
        self
    }
    /// The header row's weight (the strong weight by default), for a medium-weight `th` beside
    /// bold `strong` text.
    pub fn table_header_weight(mut self, w: f32) -> Self {
        self.table_head_weight = Some(w);
        self
    }
    /// Whether cells set figures at one width (OpenType `tnum`) so numbers line up down a
    /// column. On by default; only digits change.
    pub fn table_tabular_figures(mut self, on: bool) -> Self {
        self.table_tabular = on;
        self
    }
    /// The narrowest a column shrinks to when its longest word is wider (120 points by default).
    pub fn table_min_column(mut self, points: f32) -> Self {
        self.table_min_column = pts(points);
        self
    }
    /// The cells' font (the body font by default). The header takes it at the strong weight,
    /// and inline code scales from its size. A web table at `font-size: 0.93em` is the body
    /// style at 0.93 of its size.
    pub fn table_font(mut self, f: TextStyle) -> Self {
        self.table_font = Some(f);
        self
    }
    /// Each cell's padding: `x` on the left and right, `y` above and below (10 and 6 points by
    /// default).
    pub fn table_cell_padding(mut self, x: f32, y: f32) -> Self {
        self.table_pad = [pts(x), pts(y)];
        self
    }
    /// Whether the first column starts at the table's left edge, with no left padding, so its
    /// text lines up with the paragraphs around it, as a web table whose first cells have
    /// `padding-left: 0`. Off by default.
    pub fn table_flush_left(mut self, on: bool) -> Self {
        self.table_flush_left = on;
        self
    }
    /// Starts with no padding right of the last column, so a right-aligned column ends on the
    /// table's own edge (LaTeX's `booktabs` tables, `@{}` at both ends). Off by default.
    pub fn table_flush_right(mut self, on: bool) -> Self {
        self.table_flush_right = on;
        self
    }
    /// Tables that read like a data [`Table`](crate::Table) beside them: its cell font, cell
    /// padding (sized so a one-line row is the data table's row height), rules and muted header
    /// text. The outline, when there is one, takes the rule colour.
    pub fn table_like(mut self, t: &crate::TableStyle) -> Self {
        self.table_font = Some(t.font);
        self.table_pad = [t.cell_pad, ((t.row_height - t.font.line_height) / 2.0).max(0.0)];
        self.table_rule = t.rule;
        self.table_head_text = t.header_text;
        self.table_outline = self.table_outline.map(|_| t.rule);
        self.table_frame = None;
        self.table_body = None;
        self.table_head_pad = None;
        self
    }
    /// A rounded frame around the table in place of the outline: filled `fill`, with a
    /// half-point `ring` drawn inside its edge and `pad` points between the edge and the rows.
    pub fn table_frame(mut self, fill: Color, ring: Color, pad: f32) -> Self {
        self.table_frame = Some(TableFrame { fill, ring, pad: pts(pad) });
        self
    }
    /// The corner radius of a table's frame or outline, in points (6 by default; 0 for square
    /// corners).
    pub fn table_radius(mut self, radius: f32) -> Self {
        self.table_radius = pts(radius);
        self
    }
    /// The body rows on a card of their own inside the frame: filled `fill`, rounded `radius`,
    /// with `shadows` under it (an elevation, e.g. the kit's `elevation.raised`). The header
    /// then sits on the frame with no fill and no rule under it, and rules run between body
    /// rows only.
    pub fn table_body(mut self, fill: Color, radius: f32, shadows: &[rune::Shadow]) -> Self {
        self.table_body = Some(TableBody { fill, radius: pts(radius), shadows: shadows.to_vec() });
        self
    }
    /// The header cells' padding, `x` on the left and right and `y` above and below (the body
    /// cells' [`Self::table_cell_padding`] by default).
    pub fn table_header_pad(mut self, x: f32, y: f32) -> Self {
        self.table_head_pad = Some([pts(x), pts(y)]);
        self
    }
    /// Whether a table fills the text's width (a web table's `width: 100%`), the extra space
    /// shared out to columns in proportion to their content. Off by default: a narrow table is
    /// as wide as its content. A table wider than the text shrinks or scrolls either way.
    pub fn table_full_width(mut self, on: bool) -> Self {
        self.table_full_width = on;
        self
    }
    /// Whether cells follow their column's `:-:` and `--:` alignment (on by default). Off, every
    /// cell starts at its column's left, as a web table whose CSS sets `text-align: start`.
    pub fn table_column_align(mut self, on: bool) -> Self {
        self.table_align = on;
        self
    }
    /// The space above and below a table (12 and 16 points by default). Like the other blocks'
    /// margins, it collapses with the space a neighbour wants, taking the larger.
    pub fn table_margin(mut self, top: f32, bottom: f32) -> Self {
        self.table_margin = [pts(top), pts(bottom)];
        self
    }
    /// A table that scrolls sideways ([`Markdown::scroll_wide`] with [`Self::text_width`]) gets a
    /// floating 4 point overlay pill along its bottom edge (adding no extra height): hidden at
    /// rest, eased in `thumb` while the pointer is over the table or it scrolls, and `thumb_hover`
    /// while the pointer is over the thumb or drags it. None by default.
    pub fn table_scroll_bar(mut self, thumb: Color, thumb_hover: Color) -> Self {
        self.table_bar = Some([thumb, thumb_hover]);
        self
    }
    /// The [`Self::table_scroll_bar`] shows at rest too, while the table can scroll, so a reader
    /// sees there is more to the side (off by default).
    pub fn table_scroll_bar_always(mut self, on: bool) -> Self {
        self.table_bar_always = on;
        self
    }
    /// A table that scrolls sideways keeps its first column in view on `fill` (the ground under
    /// the table, so cells passing under it don't show through), as CSS `position: sticky;
    /// left: 0` on the first cells. `None` (the default): it scrolls with the rest.
    pub fn table_sticky_first_column(mut self, fill: Option<Color>) -> Self {
        self.table_sticky = fill;
        self
    }
    /// The widest a column grows from its content, in points, before its cells wrap (as wide as
    /// its content by default). A word wider than it still keeps its column that wide.
    pub fn table_max_column(mut self, points: f32) -> Self {
        self.table_max_column = (points.is_finite() && points > 0.0).then_some(points);
        self
    }
    /// A data table on a card, from the kit's tokens: the body rows on a raised `bg_base` card
    /// inset 2 points in a `layer_01` frame that also holds the faint, medium-weight header;
    /// 13-point cells at weight 440 with tabular figures, padded 12 by 10 (the header 12 by 8),
    /// filling the text's width, 16 points above and below.
    pub fn table_card(self, k: &Kit) -> Self {
        let c = &k.c;
        let raised: Vec<rune::Shadow> = k.shadow_layers(&k.elevation.raised).collect();
        self.table_frame(c.layer_01, c.border_muted, 2.0)
            .table_body(c.bg_base, 4.0, &raised)
            .table_rules(c.border_muted)
            .table_header_text(c.text_faint)
            .table_header_weight(500.0)
            .table_header_pad(12.0, 8.0)
            .table_cell_padding(12.0, 10.0)
            .table_font(TextStyle { weight: 440.0, tracking: -0.04, ..k.ty.ui_compact })
            .table_tabular_figures(true)
            .table_full_width(true)
            .table_margin(16.0, 16.0)
    }
}

impl Renderer<'_> {
    pub(super) fn head_font(&self) -> TextStyle {
        self.cell_font(TextStyle { weight: self.s.table_head_weight.unwrap_or(self.s.strong_weight), ..self.s.table_font.unwrap_or(self.s.body) })
    }

    pub(super) fn body_font(&self) -> TextStyle {
        self.cell_font(self.s.table_font.unwrap_or(self.s.body))
    }

    /// Column `j`'s left padding in a row padded `x` on either side.
    pub(super) fn pad_left(&self, j: usize, x: f32) -> f32 {
        if j == 0 && self.s.table_flush_left { 0.0 } else { x }
    }
    /// Column `j` of `n`'s padding on the right.
    pub(super) fn pad_right(&self, j: usize, n: usize, x: f32) -> f32 {
        if j + 1 == n && self.s.table_flush_right { 0.0 } else { x }
    }

    pub(super) fn head_pad(&self) -> [f32; 2] {
        self.s.table_head_pad.unwrap_or(self.s.table_pad)
    }

    fn cell_font(&self, f: TextStyle) -> TextStyle {
        if self.s.table_tabular { TextStyle { features: with_tnum(f.features), ..f } } else { f }
    }

    /// Builds one table row (header or body) through the settled-row digest, so a build that
    /// resolves no digest styles and builds directly and one that does reuses the cached element.
    fn memoized_table_row(
        &self,
        settled: bool,
        digest: impl FnOnce() -> Option<(u64, u64)>,
        style: impl FnOnce(El) -> El,
        build: impl FnOnce() -> El,
    ) -> El {
        match settled.then(digest).flatten() {
            Some(digest) => rune::memo::cached(digest, || {
                super::memo::note_block_build();
                style(build())
            }),
            None => style(build()),
        }
    }

    /// The width a top-level block wanting `want` points breaks out to ([`MarkdownStyle::breakout`]),
    /// or `None` when it fits the text column or may not leave it.
    pub(super) fn breakout_width(&self, want: f32, top_level: bool) -> Option<f32> {
        let text = self.s.text_width?;
        (top_level && self.s.breakout > 0.0 && want > text + 0.5).then(|| want.min(text + 2.0 * self.s.breakout))
    }

    /// The width table `t` breaks out to ([`MarkdownStyle::table_breakout_columns`]): as wide as
    /// its columns at their one-line widths, capped at the breakout track; `None` while that
    /// fits the text column, where the table lays out at the column's width. While rows stream
    /// in the width only grows, with no state kept: a column's natural width is the widest of
    /// the header and the settled rows (`Renderer::columns`), and settled rows are only ever
    /// appended, so the sum never falls (a high-water mark would add nothing).
    pub(super) fn table_breakout(&self, t: &Table, pre: Option<&super::memo::PreTable>, top_level: bool) -> Option<f32> {
        let s = &self.s;
        let centred = s.prose_center && s.prose_width.is_some();
        let n = t.align.len().max(t.head.len()).max(1);
        if !self.scroll_wide || centred || n < s.table_breakout_columns {
            return None;
        }
        let content: f32 = self.columns(t, pre, n).natural.iter().sum::<f32>() + 2.0 * self.table_inset();
        let sides = if s.table_breakout_end { 1.0 } else { 2.0 };
        self.breakout_width(content, top_level).map(|w| w.min(s.text_width.unwrap_or(w) + sides * s.breakout))
    }

    /// How wide table `t` draws ([`super::TableFrame::width`]): its columns on one line, or all
    /// it has when they need more or the style stretches them.
    pub(super) fn table_width(&self, t: &Table, pre: Option<&super::memo::PreTable>, top_level: bool, broken: Option<f32>) -> Option<f32> {
        let s = &self.s;
        let text = s.text_width.filter(|_| self.scroll_wide)?;
        let column = if top_level { text } else { s.prose_width.map_or(text, |pw| pw.min(text)) };
        let have = broken.unwrap_or((column - self.flow.get().inset).max(0.0));
        if s.table_full_width {
            return Some(have);
        }
        let n = t.align.len().max(t.head.len()).max(1);
        Some((self.columns(t, pre, n).natural.iter().sum::<f32>() + 2.0 * self.table_inset()).min(have))
    }

    /// A broken-out table's room ([`super::TableFrame::room`]).
    pub(super) fn table_room(&self, width: Option<f32>) -> f32 {
        self.breakout_room(width) * if self.s.table_breakout_end { 2.0 } else { 1.0 }
    }

    /// `e`, table `t` widened to `width`: on both sides ([`Self::broken_out`]), or past the far
    /// side only ([`MarkdownStyle::table_breakout_end`]).
    pub(super) fn table_broken_out(&self, e: El, t: &Table, width: Option<f32>) -> El {
        let Some(w) = width.filter(|_| self.s.table_breakout_end) else { return self.broken_out(e, width) };
        let m = -self.table_room(width);
        if super::bidi::table_dir(t) == Some(rune::Direction::Rtl) { e.w(w).ml(m) } else { e.w(w).mr(m) }
    }

    /// The frame's inset around a table's cells: the frame's padding, or half a point inside an
    /// outline.
    fn table_inset(&self) -> f32 {
        match (self.s.table_frame, self.s.table_outline) {
            (Some(f), _) => f.pad.max(0.5),
            (None, Some(_)) => 0.5,
            (None, None) => 0.0,
        }
    }

    /// How far a block `width` wide (from [`Self::breakout_width`]) overhangs each side of the
    /// text column.
    pub(super) fn breakout_room(&self, width: Option<f32>) -> f32 {
        match (width, self.s.text_width) {
            (Some(w), Some(text)) => ((w - text) / 2.0).max(0.0),
            _ => 0.0,
        }
    }

    /// `e`, `width` wide and centred on the text column it overhangs (negative side margins).
    pub(super) fn broken_out(&self, e: El, width: Option<f32>) -> El {
        match (width, self.s.text_width) {
            (Some(w), Some(text)) => {
                let m = -(w - text) / 2.0;
                e.w(w).ml(m).mr(m)
            }
            _ => e,
        }
    }

    /// Table `t`, `broken` the width it breaks out to ([`Self::table_breakout`] of the whole
    /// table, so a table cut to its first rows keeps the width of all of them).
    pub(super) fn table(&self, t: &Table, pre: Option<&super::memo::PreTable>, head_maps: &[SpanMap], row_maps: &[Vec<SpanMap>], top_level: bool, broken: Option<f32>) -> El {
        let s = &self.s;
        // Only a top-level table under a prose measure centres and breaks out; one in a quote or
        // list stays flush at its indent, inside the measure that caps its container.
        let center = top_level && s.prose_center && s.prose_width.is_some();
        let n = t.align.len().max(t.head.len()).max(1);
        let cols = self.columns(t, pre, n);
        let total: f32 = cols.natural.iter().sum();
        // Without an outline the corners stay square, so the rules run the full width, and no
        // border inset moves the cells off the text around the table. Either way columns too
        // wide to fit stop at the frame.
        let inset = self.table_inset();
        let (ring, fill) = match (s.table_frame, s.table_outline) {
            (Some(f), _) => (Some(f.ring), Some(f.fill)),
            (None, Some(outline)) => (Some(outline), None),
            (None, None) => (None, None),
        };
        // A frame's ring is `box-shadow: inset 0 0 0 0.5px`, which keeps its fractional width;
        // an outline is a border, which snaps to whole device pixels.
        let framed = s.table_frame.is_some();
        let ringed = |e: El, c: Color| if framed {
            e.box_shadow(rune::Shadow { spread: 0.5, color: c, inset: true, ..rune::Shadow::default() })
        } else {
            e.border(0.5, c)
        };
        // Sized exactly in the known text width, the rows scroll inside a frame that stays put,
        // as a web page's `overflow-x: auto` wrapper keeps its fill and ring while the table
        // inside it scrolls.
        let fixed = s.text_width.filter(|_| self.scroll_wide).map(|w| {
            let col_w = if top_level { w } else { s.prose_width.map_or(w, |pw| pw.min(w)) };
            let text = (col_w - self.flow.get().inset).max(0.0);
            // Centred in a wider column, a table that fits the prose measure keeps that measure so
            // it lines up with the text above and below; one wider than it widens toward the
            // column and breaks out evenly on both sides before it has to scroll.
            // Broken out, it fills its widened box, which is as wide as its content up to the
            // breakout track (`table_breakout`).
            let target = match (broken, s.prose_width.filter(|_| center)) {
                (Some(b), _) => b,
                (None, Some(pw)) => (total + 2.0 * inset).clamp(pw.min(text), text),
                (None, None) => text,
            };
            let avail = (target - 2.0 * inset).max(0.0);
            // Under `wrap_anywhere` a long word breaks, so it no longer sets its column's floor
            // (CSS Text 3 `overflow-wrap: anywhere`: its break points count toward min-content,
            // unlike `break-word`'s). The floor is the `table_min_column` cap the unfixed path
            // uses; measured as unbreakable, one long code span froze every column at its
            // narrowest and pushed the table past the column.
            let floor = if self.wrap_anywhere { &cols.min } else { &cols.fit };
            let mut widths = auto_layout(&cols.natural, floor, avail, s.table_full_width || broken.is_some(), s.table_shrink);
            // A table already past the text column scrolls sooner than it breaks its phrases: twelve
            // two-word columns fitted a thousand points only at three lines a cell.
            let readable = cols.natural.iter().map(|n| n.min(READABLE_COLUMN)).sum::<f32>();
            let over = widths.iter().sum::<f32>() > avail + 0.5 || broken.is_some() && readable > avail + 0.5;
            // A table that scrolls anyway gains nothing from columns a word wide: each takes its
            // content's width up to a readable one, and wraps past it.
            if over {
                widths.iter_mut().zip(&cols.natural).for_each(|(w, n)| *w = w.max(n.min(SCROLL_COLUMN)));
            }
            (widths, over)
        });
        let stationary_body = fixed.is_some() && s.table_body.is_some();
        let rad = s.table_radius;
        let mut frame = col().role(if fixed.is_some() { "" } else { "table" }).w_full();
        if !stationary_body {
            frame = frame.padding(inset);
        }
        let mut decor = col().role("table").w_full();
        if stationary_body {
            decor = decor.padding(inset);
        }
        if !s.table_full_width && broken.is_none() {
            frame = frame.max_w(total + 2.0 * inset);
        }
        // The first column holds still only while the rest can scroll under it.
        let sticky = s.table_sticky.filter(|_| fixed.as_ref().is_some_and(|f| f.1));
        if let Some(fill) = fill {
            match fixed {
                Some(_) => decor = decor.radius(rad).fill(fill),
                None => frame = frame.radius(rad).fill(fill),
            }
        }
        if self.streaming {
            match fixed {
                Some(_) => {
                    decor = decor.growth_card(0.0, 38.0);
                    frame = frame.growth_card(0.0, 38.0);
                }
                None => frame = frame.growth_card(0.0, 38.0),
            }
        }
        let widths = fixed.as_ref().map(|(w, _)| w.as_slice());
        let table_dir = super::bidi::table_dir(t);
        let head_font = self.head_font();
        let body_font = self.body_font();
        let head_pad = self.head_pad();
        let build_head = || self.table_row(&t.head, head_maps, t, &cols, widths, head_font, s.table_head_text, head_pad, "columnheader", sticky).key("th");
        let rule = |key: String| el().key(key).w_full().h(0.5).fill(s.table_rule).a11y_hidden();
        let row_at = |i: usize, cells: &[Inline]| {
            let rmap = row_maps.get(i).map_or(&[][..], Vec::as_slice);
            let r = self.table_row(cells, rmap, t, &cols, widths, body_font, s.text, s.table_pad, "cell", sticky).key(format!("r{i}"));
            match s.table_row_hover {
                Some(c) => {
                    let r = r.hover(c);
                    match s.hover_motion {
                        Some((enter, exit)) => r.token_hover_motion(enter, exit),
                        None => r,
                    }
                }
                None => r,
            }
        };
        let round = ring.is_some() || fill.is_some();
        let mut viewport_corners = if round { [rad; 4] } else { [0.0; 4] };
        if let Some(body) = &s.table_body {
            // The frame doesn't clip, so the card's shadow shows past it; the header row and
            // the card clip their own overflow instead.
            if let Some(ring) = ring {
                match fixed {
                    Some(_) => decor = ringed(decor.radius(rad), ring),
                    None => frame = ringed(frame.radius(rad), ring),
                }
            }
            // The header's overflow stops at the frame's rounded top corners (handled by the
            // stationary viewport when `fixed` is set).
            let r = if round { (rad - inset).max(0.0) } else { 0.0 };
            let clip_head = round && !stationary_body;
            let live_cols = self.streaming && t.open;
            let head_extra = hash_of((1u8, clip_head, r.to_bits(), live_cols, sticky));
            let style_head = |h: El| if clip_head { h.clip_corners([r, r, 0.0, 0.0]) } else { h.clip_soft(0.0) };
            let head = self.memoized_table_row(
                true,
                || self.settled_table_row_digest(&t.head, pre.map(|p| &p.head), head_maps, &t.align, table_dir, &cols.natural, &cols.min, widths, head_font, s.table_head_text, head_pad, "columnheader", "th", head_extra),
                style_head,
                build_head,
            );
            frame = frame.child(self.framed_row(head, None, &t.head, t.rows.len()));
            let bot_r = if t.rows.is_empty() { r } else { body.radius };
            viewport_corners = [r, r, bot_r, bot_r];
            if !t.rows.is_empty() {
                let mut rows = col().key("tbc").w_full().clip_rounded(body.radius);
                for (i, cells) in t.rows.iter().enumerate() {
                    // `tbody tr:not(:last-child) td { border-bottom: 0.5px }`: a border that
                    // takes a whole device pixel of the row, as Chromium lays it out.
                    let bordered = i + 1 < t.rows.len();
                    let settled = !self.streaming || !t.open || bordered;
                    let rmap = row_maps.get(i).map_or(&[][..], Vec::as_slice);
                    let rpre = pre.and_then(|p| p.rows.get(i));
                    let rkey = format!("r{i}");
                    let extra = hash_of((2u8, bordered, live_cols, sticky));
                    let style_row = |row: El| if bordered { row.border_sides([0.0, 0.0, 0.5, 0.0], s.table_rule).border_layout() } else { row };
                    let row = self.memoized_table_row(
                        settled,
                        || self.settled_table_row_digest(cells, rpre, rmap, &t.align, table_dir, &cols.natural, &cols.min, widths, body_font, s.text, s.table_pad, "cell", &rkey, extra),
                        style_row,
                        || row_at(i, cells),
                    );
                    rows = rows.child(self.framed_row(row, Some(i), cells, t.rows.len()));
                }
                let rows = if self.streaming { rows.growth_card(inset, 0.0) } else { rows };
                if fixed.is_some() {
                    // Keep the raised `bg_base` body card stationary inside `decor` behind the
                    // horizontal scroll viewport—spanning `tbc`'s exact laid-out vertical bounds—so
                    // `scroll_edge_fade` fades only cell ink and row rules while all four inner
                    // corners, row-hover corner clips and the elevation stay put.
                    let card_bg = el()
                        .key("tb")
                        .pin(Some(inset), Some(0.0), Some(inset), None)
                        .span_y_of("tbc")
                        .radius(body.radius)
                        .fill(body.fill)
                        .a11y_hidden();
                    let card_bg = if self.streaming { card_bg.growth_card(inset, 0.0) } else { card_bg };
                    decor = decor.child(body.shadows.iter().fold(card_bg, |c, sh| c.box_shadow(*sh)));
                    frame = frame.child(rows.clip_in_scroll());
                } else {
                    let card = col().key("tb").w_full().radius(body.radius).fill(body.fill);
                    let card = if self.streaming { card.growth_card(inset, 0.0) } else { card };
                    frame = frame.child(body.shadows.iter().fold(card, |c, sh| c.box_shadow(*sh)).child(rows));
                }
            }
        } else {
            match (ring, fixed.is_some()) {
                (Some(ring), true) => decor = ringed(decor.radius(rad), ring),
                (Some(ring), false) => frame = ringed(frame.radius(rad), ring).clip_rounded(rad),
                (None, true) => {}
                (None, false) => frame = frame.clip_soft(0.0),
            }
            // The header's square fill would paint over the outline where it curves in at the
            // frame's corners, so it rounds by the radius left inside the inset.
            let r = (rad - inset).max(0.0);
            let b = if t.rows.is_empty() { r } else { 0.0 };
            let live_cols = self.streaming && t.open;
            let head_extra = hash_of((3u8, ring.is_some(), r.to_bits(), b.to_bits(), live_cols, sticky));
            let style_head = |h: El| {
                let h = h.fill(s.table_head_fill);
                if ring.is_some() { h.clip_corners([r, r, b, b]) } else { h }
            };
            let head = self.memoized_table_row(
                true,
                || self.settled_table_row_digest(&t.head, pre.map(|p| &p.head), head_maps, &t.align, table_dir, &cols.natural, &cols.min, widths, head_font, s.table_head_text, head_pad, "columnheader", "th", head_extra),
                style_head,
                build_head,
            );
            frame = frame.child(self.framed_row(head, None, &t.head, t.rows.len()));
            for (i, cells) in t.rows.iter().enumerate() {
                let sep = rule(format!("s{i}"));
                let sep = match s.table_head_rule { Some(c) if i == 0 => sep.fill(c), _ => sep };
                let settled = !self.streaming || !t.open || i + 1 < t.rows.len();
                let rmap = row_maps.get(i).map_or(&[][..], Vec::as_slice);
                let rpre = pre.and_then(|p| p.rows.get(i));
                let rkey = format!("r{i}");
                let round_bottom = ring.is_some() && s.table_row_hover.is_some() && i + 1 == t.rows.len();
                let extra = if round_bottom { hash_of((4u8, true, r.to_bits(), live_cols, sticky)) } else { hash_of((4u8, false, live_cols, sticky)) };
                let style_row = |row: El| if round_bottom { row.clip_corners([0.0, 0.0, r, r]) } else { row };
                let row = self.memoized_table_row(
                    settled,
                    || self.settled_table_row_digest(cells, rpre, rmap, &t.align, table_dir, &cols.natural, &cols.min, widths, body_font, s.text, s.table_pad, "cell", &rkey, extra),
                    style_row,
                    || row_at(i, cells),
                );
                frame = frame.child(sep).child(self.framed_row(row, Some(i), cells, t.rows.len()));
            }
            if ring.is_none() {
                let end = rule("s-end".into());
                frame = frame.child(match s.table_head_rule { Some(c) if t.rows.is_empty() => end.fill(c), _ => end });
            }
        }
        if let Some((widths, over)) = fixed {
            let total: f32 = widths.iter().sum();
            let card = total + 2.0 * inset;
            let rows_w = if stationary_body { total } else { card };
            if stationary_body && !s.table_full_width {
                decor = decor.max_w(card);
            }
            // Centred, the frame and its scroll viewport are only as wide as the table, so they
            // sit in the middle of the column; wider than the column, the viewport keeps the
            // column's width and the rows scroll inside it.
            return self.wide_frame(decor, frame.w(rows_w), over, center.then_some(card), viewport_corners);
        }
        let card = total + 2.0 * inset;
        let prose_cap = s.prose_width.filter(|_| center).map(|pw| if s.table_full_width { card.max(pw) } else { card });
        if self.scroll_wide {
            // Every column at its natural width, scrolling when the table is wider than the text.
            // Full width: the viewport makes `w_full` content its natural width, or its own if wider.
            // Capped at the natural width either way, so a row still streaming in can't widen
            // the frame in the viewport's max-content pass and shift every column.
            let frame = if s.table_full_width { frame.max_w(prose_cap.unwrap_or(card)) } else { frame.w(card) };
            let mut viewport = col().key("scroll").w_full();
            if let Some(cap) = prose_cap {
                viewport = viewport.max_w(cap).self_center();
            }
            let mut viewport = viewport.scroll_x();
            if s.table_fade > 0.0 {
                viewport = viewport.scroll_edge_fade(s.table_fade);
            }
            return viewport.child(frame);
        }
        if let Some(cap) = prose_cap {
            frame = frame.max_w(cap).self_center();
        }
        frame
    }

    /// `e`, the drawn row of `cells`, as [`Markdown::table_row_frame`] restyles it.
    fn framed_row(&self, e: El, row: Option<usize>, cells: &[Inline], rows: usize) -> El {
        let Some(f) = &self.table_row_frame else { return e };
        f(e, &RowFrame { row, rows, strong: strong_row(cells) })
    }

    /// `rows`, a table sized to the text width, scrolling sideways in `decor` when `over` it, with
    /// a floating overlay scroll bar over its bottom edge that adds zero layout height.
    fn wide_frame(&self, decor: El, rows: El, over: bool, cap: Option<f32>, corners: [f32; 4]) -> El {
        let decor = match cap {
            Some(cap) => decor.max_w(cap).self_center(),
            None => decor,
        };
        let mut viewport = col().key("scroll").w_full().scroll_x();
        viewport = if corners == [0.0; 4] { viewport.clip_soft(0.0) } else { viewport.clip_corners(corners) };
        if self.streaming {
            viewport = viewport.growth_card(0.0, 38.0);
        }
        if self.s.table_fade > 0.0 {
            viewport = viewport.scroll_edge_fade(self.s.table_fade);
        }
        let viewport = viewport.child(rows);
        let Some([thumb, hover]) = self.s.table_bar.filter(|_| over) else { return decor.child(viewport) };
        let bar = crate::ScrollBarStyle::table_overlay(thumb, hover).horizontal();
        let bar = if self.s.table_bar_always { bar.always_visible() } else { bar };
        decor.child(crate::ScrollBar::scroll_bar_styled(viewport, bar))
    }

    #[allow(clippy::too_many_arguments)]
    fn table_row(&self, cells: &[Inline], maps: &[SpanMap], t: &Table, cols: &Columns, widths: Option<&[f32]>, font: TextStyle, color: Color, [pad_x, pad_y]: [f32; 2], cell_role: &'static str, sticky: Option<Color>) -> El {
        let empty = Inline::default();
        let total: f32 = cols.natural.iter().sum();
        let mut r = row().role("row").w_full();
        let table_dir = super::bidi::table_dir(t);
        let widest_first = widths.is_none() && !self.scroll_wide && self.s.table_shrink == TableShrink::WidestFirst;
        let full = self.s.table_full_width && total > 0.0;
        let with_col_rule = |e: El, c: Option<Color>| match c {
            Some(c) => e.child(el().key("rule").pin(Some(0.0), Some(0.0), None, Some(0.0)).w(0.5).fill(c).a11y_hidden()),
            None => e,
        };
        for (j, (natural, min)) in cols.natural.iter().zip(&cols.min).enumerate() {
            let inl = cells.get(j).unwrap_or(&empty);
            let resolved = self.resolve_links(inl);
            let col_align = if self.s.table_align { t.align.get(j).copied().unwrap_or_default() } else { Align::Start };
            // A cell's words read their own way, and its column keeps the table's alignment: a
            // path in an Arabic table still starts at the column's right.
            let dir = super::bidi::inline_dir(inl);
            let align = match col_align {
                Align::Start if dir.is_some() && dir != table_dir => Align::End,
                Align::End if dir.is_some() && dir != table_dir => Align::Start,
                a => a,
            };
            let mut cell_text = rich(inl.text.clone(), self.spans_resolved(&resolved, font)).font(font).color(color).align(align).wrap_greedy();
            if self.wrap_anywhere {
                cell_text = cell_text.wrap_anywhere();
            }
            let content = self
                .with_reveal(self.with_emoji(self.with_math(cell_text, inl, font, color), inl, font))
                .w_full();
            let content = super::bidi::directed(super::bidi::isolated(content, inl), dir);
            // Full width: each column's share of the row is its share of the natural width, so
            // a wider row widens columns in proportion and a narrower one shrinks them as
            // without it. A table that scrolls never shrinks a column below its content.
            // Under WidestFirst, every cell grows from zero at one rate up to its natural width so
            // flex freezing gives short columns their content's width first; in a full-width table,
            // hidden gaps with proportional growth hand out any width left after every cell stops.
            let cell = col().key(format!("c{j}")).role(cell_role);
            let cell = match (widths.and_then(|w| w.get(j)), full, self.scroll_wide, widest_first) {
                (Some(w), ..) => cell.w(*w),
                (None, false, _, true) => cell.grow(1.0).min_w(*min).max_w(natural.max(*min)),
                (None, true, false, true) => cell.grow(WIDEST_FIRST_CELL_GROW).min_w(*min).max_w(natural.max(*min)),
                (None, false, _, false) => cell.w(*natural).shrink().min_w(*min),
                (None, true, false, false) => cell.w_frac(natural / total).shrink().min_w(*min),
                (None, true, true, _) => cell.w_frac(natural / total).shrink().min_w(*natural),
            };
            // Clipped: a word wider than a shrunk column (or a row still streaming in) must
            // not run into the next column.
            let live_cols = self.streaming && t.open;
            let col_spring = rune::Spring::new(0.20, 0.0);
            let mut cell = cell
                .pl(self.pad_left(j, pad_x))
                .pr(self.pad_right(j, cols.natural.len(), pad_x))
                .py(pad_y)
                .clip_soft(0.0);
            if live_cols {
                cell = cell.animate_layout().animated_changes().frame_motion(col_spring);
            }
            if let Some(fill) = sticky.filter(|_| j == 0) {
                cell = cell.sticky_left(0.0).fill(fill);
            }
            let cell = cell.child(self.select_inline_resolved(content, &resolved, maps.get(j)));
            let col_rule = self.s.table_col_rule.filter(|_| j > 0);
            if widest_first && full {
                let share = natural / total;
                let gap = |key: String, g: f32| {
                    let g = el().key(key).grow(g).a11y_hidden();
                    if live_cols { g.animate_layout().animated_changes().frame_motion(col_spring) } else { g }
                };
                match col_align {
                    Align::Start => r = r.child(with_col_rule(cell, col_rule)).child(gap(format!("g{j}"), share)),
                    Align::End => r = r.child(with_col_rule(gap(format!("g{j}"), share), col_rule)).child(cell),
                    Align::Center => {
                        r = r
                            .child(with_col_rule(gap(format!("g{j}l"), share * 0.5), col_rule))
                            .child(cell)
                            .child(gap(format!("g{j}r"), share * 0.5));
                    }
                }
            } else {
                r = r.child(with_col_rule(cell, col_rule));
            }
        }
        r
    }
}

/// Whether every cell of a row that has words is bold throughout, as a total is written.
pub(super) fn strong_row(cells: &[Inline]) -> bool {
    let bold = |c: &Inline| c.spans.iter().any(|s| matches!(s.2, Style::Strong) && c.text[..s.0].trim().is_empty() && c.text[s.1..].trim().is_empty());
    let mut worded = cells.iter().filter(|c| !c.text.trim().is_empty()).peekable();
    worded.peek().is_some() && worded.all(bold)
}
