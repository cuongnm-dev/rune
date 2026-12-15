//! Text laid out ahead (`Tx::prepare_text`): a view the app names, measured as the window would
//! measure it, into the window's layout cache, without mounting anything. Its nodes, layout tree,
//! ids and memo are the pass's own and go when it ends, so nothing draws, hits, animates or is
//! announced, and no handler or live value sees it. What it shaped stays in the cache until a view
//! shows it (then it is found, not shaped) or the cache lets it go: past [`PREPARE_BYTES`] of
//! prepared layouts the oldest go first, and all of them at the window's next rest. One request is
//! held at a time, the latest; it runs in the window's next idle turn after its first frame, and
//! none while input waits.
//!
//! The same idle turns lay out an index-built list's rows ahead of its window, one row a turn,
//! nearest the viewport first, as Android's RecyclerView prefetches the rows a scroll is about to
//! reach in the gap between frames (its `GapWorker`). Mounting a row shapes its text in the frame
//! that mounts it, a few milliseconds a paragraph-heavy row; laid out ahead, that frame finds it
//! shaped. A wider overscan would also have it ready, but keeps the rows mounted, paid for in
//! every frame's commit, paint and memory, which is why lists keep it small.

use super::*;

/// The most prepared layouts no view holds may take in the layout cache, by the cache's own count
/// (`LAYOUT_PER_BYTE`): about one transcript screen.
pub(crate) const PREPARE_BYTES: usize = 1 << 20;

/// The same for rows laid out ahead, which share the pool: room for the rows a viewport past the
/// overscan either side holds, a transcript's long replies included, so the nearest rows, laid out
/// first and so the first the pool lets go, stay while the farther ones are laid out.
const AHEAD_BYTES: usize = 2 << 20;

struct PrepareView<'a, S: 'static> {
    state: &'a S,
    view: fn(&S, &mut Cx<S>) -> El,
}

impl<S: 'static> ViewDriver for PrepareView<'_, S> {
    fn states_ref(&self) -> crate::states::StatesRef<'_> {
        crate::states::StatesRef::one(handler_state_ref(self.state))
    }

    fn view(&self, cx: cx::CxCore, _viewport: (f32, f32)) -> (El, cx::CxCore) {
        let mut cx = Cx { core: cx, _s: PhantomData };
        let root = crate::playground::call(self.view, self.state, &mut cx);
        (root, cx.core)
    }

    fn has_panic_fallback(&self) -> bool { false }

    fn panic_fallback(&self, _: &panic_recovery::PanicReport, _: cx::CxCore, _: (f32, f32)) -> Option<(El, cx::CxCore)> { None }
}

/// One row of an index-built list, built from its source and laid out alone at its rows' width.
struct AheadRow<'a, S: 'static> {
    state: &'a S,
    rows: &'a crate::el::virtual_rows::RowSource,
    index: usize,
    width: f32,
}

impl<S: 'static> ViewDriver for AheadRow<'_, S> {
    fn states_ref(&self) -> crate::states::StatesRef<'_> {
        crate::states::StatesRef::one(handler_state_ref(self.state))
    }

    fn view(&self, cx: cx::CxCore, _viewport: (f32, f32)) -> (El, cx::CxCore) {
        let row = (self.rows.build)(self.states_ref(), self.index);
        (crate::col().w(self.width).child(row), cx)
    }

    fn has_panic_fallback(&self) -> bool { false }

    fn panic_fallback(&self, _: &panic_recovery::PanicReport, _: cx::CxCore, _: (f32, f32)) -> Option<(El, cx::CxCore)> { None }
}

/// The next row an idle turn lays out ahead: its list's path and source, the row's index and
/// key, and the width the list's mounted rows have.
struct AheadTarget {
    list: String,
    rows: Rc<crate::el::virtual_rows::RowSource>,
    index: usize,
    key: String,
    width: f32,
}

impl RuntimeCore {
    /// Whether a virtual list has rows to lay out ahead of its window.
    pub(crate) fn ahead_owed(&self) -> bool { self.ahead_target().is_some() }

    fn ahead_target(&self) -> Option<AheadTarget> {
        if !self.tree.is_built() { return None; }
        let nodes = &self.tree.nodes;
        self.commit.virtuals.iter().find_map(|(path, v)| {
            let rows = v.selection.pins.source().and_then(|s| s.rebuild())?;
            let list = self.tree.index_of_path(path).filter(|&i| !self.subtree_exiting(i))?;
            // The width the list lays its rows out in, which a row laid out ahead must match
            // for the commit that mounts it to find its text: inside its padding and border.
            let n = &nodes[list];
            let width = Some(n.local.w - n.inset[0] - n.inset[2]).filter(|w| *w > 0.0)?;
            let (offset, pinned) = self.tree.virtual_window_offset(&self.scroll.scrolls, v);
            let index = v.next_ahead(offset, pinned, width)?;
            Some(AheadTarget { list: path.clone(), rows: rows.clone(), index, key: v.keys[index].clone(), width })
        })
    }
}

impl<S: 'static> Runtime<S> {
    /// Whether an idle turn has text to lay out for this window: a view asked to be prepared, or
    /// a list's rows ahead of its window.
    pub(crate) fn text_idle_owed(&self) -> bool {
        Tx::prepare_owed::<S>() || self.core().ahead_owed()
    }

    /// One idle turn's text work: the view asked to be prepared if any, else one row ahead of a
    /// list's window; true while more is owed.
    pub(crate) fn text_idle_turn(&mut self) -> bool {
        if let Some((view, size)) = Tx::take_prepared::<S>() {
            self.prepare_text(view, size.unwrap_or(self.viewport));
        } else if let Some(t) = self.core().ahead_target() {
            let height = self.viewport.1;
            self.with_scoped_driver(|core, app| {
                let row = AheadRow { state: &*app.state, rows: &t.rows, index: t.index, width: t.width };
                core.prepare_text_with(&row, (t.width, height), AHEAD_BYTES);
                if let Some(v) = core.commit.virtuals.get_mut(&t.list) { v.ahead.laid(t.key, t.width); }
            });
        }
        self.text_idle_owed()
    }

    /// Runs one idle turn, as a window's loop does between frames when no input waits: lays out
    /// the view [`Tx::prepare_text`] asked for, or one row of a virtual list ahead of its window.
    /// Returns whether more idle work is owed. For headless runs, which have no loop of their own.
    #[doc(hidden)]
    pub fn idle_turn(&mut self) -> bool {
        self.text_idle_turn()
    }

    /// Measures `view` at `size` (points) with this window's text system and scratch everything
    /// else, then drops it. Returns the layouts it added.
    pub(crate) fn prepare_text(&mut self, view: fn(&S, &mut Cx<S>) -> El, size: (f32, f32)) -> usize {
        self.with_scoped_driver(|core, app| {
            let prepare = PrepareView { state: &*app.state, view };
            core.prepare_text_with(&prepare, size, PREPARE_BYTES)
        })
    }
}

impl RuntimeCore {
    pub(super) fn prepare_text_with(&mut self, app: &dyn ViewDriver, size: (f32, f32), budget: usize) -> usize {
        let _warm = crate::frame::stage::StageGuard::enter(crate::frame::stage::FrameStage::TextWarm);
        let before = self.text.layout_keys();
        let (mut nodes, mut spare_nodes, mut layout) = (Vec::new(), Vec::new(), LayoutEngine::new());
        let (mut node_index, mut path_ids, mut memo) = (NodeIndex::default(), HashMap::default(), crate::memo::MemoCache::default());
        let (mut next_id, mut scrolls, mut virtuals) = (0u64, HashMap::default(), HashMap::default());
        let mut virtual_items = virtual_items::VirtualItemsState::default();
        let scroll_requests = scroll::requests::Requests::default();
        let mut resize_proportions = measure::ResizeProportions::default();
        let mut touch_scroll = None;
        let (mut virtual_culled, mut virtual_inputs, mut stats, mut key_warnings) = (HashSet::default(), HashMap::default(), FrameStats::default(), None);
        let mut released_layouts = Vec::new();
        let mut panic = panic_recovery::PanicRecovery::default();
        panic.set_enabled(self.commit.panic.enabled());
        let m = measurement!(self, {
            app,
            viewport: size,
            window_size: size,
            content_sizing: crate::ContentSizing::Fixed,
            content_limits: (None, None),
            caret: None,
            caret_read: false,
            window_size_read: false,
            wm_state: self.host.wm_state,
            wm_state_read: false,
            primary_pointer: self.host.primary_pointer,
            primary_pointer_read: false,
            app_drag_pointer: None,
            app_drag_read: 0,
            // The rects the window last laid out, as its next frame reads them, so a view that
            // measures against them (a header fitting its title) measures here too.
            layout_seen: self.commit.layout_seen.rects.clone(),
            layout_reads: Vec::new(),
            nodes: &mut nodes,
            committing: false,
            spare_nodes: &mut spare_nodes,
            layout: &mut layout,
            node_index: &mut node_index,
            path_ids: &mut path_ids,
            memo: &mut memo,
            next_id: &mut next_id,
            scrolls: &mut scrolls,
            scroll_requests: &scroll_requests,
            resize_proportions: &mut resize_proportions,
            touch_scroll: &mut touch_scroll,
            virtuals: &mut virtuals,
            virtual_items: &mut virtual_items,
            virtual_culled: &mut virtual_culled,
            virtual_inputs: &mut virtual_inputs,
            stats: &mut stats,
            key_warnings: &mut key_warnings,
            focused: None,
            state_unchanged: false,
            pass: measure::Pass::First,
            hold_windows: false,
            windowed: HashMap::default(),
            kept_lists: Vec::new(),
            released_layouts: &mut released_layouts,
            panic: &mut panic,
        });
        drop(m.finish(&mut self.text, &Tx::default()));
        self.text.keep_prepared(&before, budget)
    }
}
