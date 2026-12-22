//! The one line under a diagram or display formula that couldn't draw and shows its source
//! instead: what tripped (a stable code), where (a line of the source, when known) and the way
//! out, so the source never shows without saying why.

use rune::{El, TextStyle, text};

use super::render::Renderer;

/// Why a diagram or display formula shows its source instead of drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct BlockError {
    /// A stable code for what tripped, for callers to branch on: a Mermaid error's
    /// ([`MermaidError::code`](crate::mermaid::MermaidError::code)), `math_parse` (the TeX doesn't
    /// read), `math_limit` (over the sandbox's input, fuel, memory, time or bitmap caps) or
    /// `math_unavailable` (no renderer on this platform or its worker couldn't start).
    pub code: &'static str,
    /// The 1-based line of the block's source it failed at, when known.
    pub line: Option<usize>,
    /// The limit it ran into, for the limit errors that name one.
    pub limit: Option<usize>,
}

impl BlockError {
    pub const fn new(code: &'static str, line: Option<usize>, limit: Option<usize>) -> Self {
        Self { code, line, limit }
    }

    /// What it reads: `What went wrong · line n. The way out.`, each part named through
    /// `rune::labels` (`Label::BlockFailed`, `BlockFailedAt`, `BlockFailedFix`) so the app can
    /// say it in its language. The [`code`](BlockError::code) a report quotes is the line's tooltip.
    pub fn text(&self) -> String {
        use rune::{Label, labels::label};
        let what = label(Label::BlockFailed { code: self.code, limit: self.limit });
        let at = self.line.map(|n| format!(" · {}", label(Label::BlockFailedAt(n)))).unwrap_or_default();
        let fix = label(Label::BlockFailedFix(self.code));
        format!("{what}{at}. {fix}.")
    }
}

impl Renderer<'_> {
    /// `e`, the source a block fell back to, with `err`'s line under it in muted text a step
    /// smaller than the body. It only warns: the source above is still there to read and copy.
    pub(in crate::markdown) fn with_block_error(&self, e: El, err: BlockError) -> El {
        let s = &self.s;
        let font = TextStyle { size: (s.body.size - 1.0).max(1.0), line_height: (s.body.line_height - 2.0).max(1.0), ..s.body };
        let line = text(err.text()).font(font).color(s.muted).wrap().w_full().mt(6.0).role("note").help(err.code).key("error");
        rune::col().w_full().child(e).child(self.select(self.with_reveal(line)))
    }
}
