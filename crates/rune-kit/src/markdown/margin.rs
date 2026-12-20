//! The space around lists, quotes and rules, beside [`MarkdownStyle::paragraph_margin`].

use super::MarkdownStyle;
use super::table::pts;

impl MarkdownStyle {
    /// The space above and below a list (8 and 12 points by default), collapsed with a
    /// neighbour's margin (and through a block quote that wraps the list). A list nested in a
    /// list item keeps its own 4 each way.
    ///
    /// ```
    /// # use rune_kit::MarkdownStyle;
    /// let _s = MarkdownStyle::neutral(false).paragraph_margin(0.0, 6.0).list_margin(0.0, 6.0);
    /// ```
    pub fn list_margin(mut self, top: f32, bottom: f32) -> Self {
        self.block_margin[0] = [pts(top), pts(bottom)];
        self
    }
    /// The space above and below a block quote (16 and 16 points by default), collapsed with a
    /// neighbour's margin.
    ///
    /// ```
    /// # use rune_kit::MarkdownStyle;
    /// let _s = MarkdownStyle::neutral(false).quote_margin(8.0, 8.0);
    /// ```
    /// Extra space after a list nested in a list item, before the parent list's next item (0 by
    /// default), added to the item gap so an item and its sub-list read as one group: in
    /// "- A / - a1 / - B" B then sits further from a1 than a1 does from A.
    ///
    /// ```
    /// # use rune_kit::MarkdownStyle;
    /// let _s = MarkdownStyle::neutral(false).list(32.0, 6.0).list_nested_margin(6.0);
    /// ```
    pub fn list_nested_margin(mut self, bottom: f32) -> Self {
        self.list_nested_margin = pts(bottom);
        self
    }
    pub fn quote_margin(mut self, top: f32, bottom: f32) -> Self {
        self.block_margin[1] = [pts(top), pts(bottom)];
        self
    }
    /// The space above and below a horizontal rule (32 and 32 points by default), collapsed with
    /// a neighbour's margin.
    ///
    /// ```
    /// # use rune_kit::MarkdownStyle;
    /// let _s = MarkdownStyle::neutral(false).rule_margin(16.0, 16.0);
    /// ```
    pub fn rule_margin(mut self, top: f32, bottom: f32) -> Self {
        self.block_margin[2] = [pts(top), pts(bottom)];
        self
    }
}
