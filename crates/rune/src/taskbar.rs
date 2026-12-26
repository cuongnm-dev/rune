//! What a window's taskbar button says about the work behind it: a progress state and a count
//! badge, set with [`crate::WindowHandle::set_taskbar`], and a bounded flash for something that
//! needs the person ([`crate::WindowHandle::flash`]).
//!
//! Windows draws both on the window's taskbar button (`ITaskbarList3`): the progress bar under it,
//! and the badge as an overlay icon over its corner. Explorer animates an indeterminate bar
//! itself, so a window showing work wakes no more than one showing nothing. Nothing is made
//! until the first call that shows something: a window that never sets a state never starts
//! the taskbar's COM object. Explorer restarting gives every window a new button; each gets
//! its state again.
//!
//! macOS shows the badge on the Dock icon, for the app as a whole: the sum of its windows'
//! counts (`NSDockTile.badgeLabel`); the Dock has no progress bar, so progress shows nothing there.
//! Linux's counterpart, Unity's `LauncherEntry` over D-Bus, isn't built: the calls do nothing.

/// The bar under a window's taskbar button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskbarProgress {
    /// No bar.
    #[default]
    None,
    /// Work runs with no known end: Windows' indeterminate bar.
    Busy,
    /// Work waits on the person: a full amber bar.
    Paused,
    /// Work failed: a full red bar.
    Error,
}

/// The badge's colours as sRGB bytes: the disc, the count on it, and the rim that parts the disc
/// from the icon under it. The default is Windows 11's critical red with a white count and no rim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct BadgeColors {
    pub fill: [u8; 3],
    pub ink: [u8; 3],
    pub rim: [u8; 3],
}

impl Default for BadgeColors {
    fn default() -> Self {
        const RED: [u8; 3] = [0xC4, 0x2B, 0x1C];
        Self { fill: RED, ink: [0xFF; 3], rim: RED }
    }
}

/// A window's taskbar state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taskbar {
    pub(crate) progress: TaskbarProgress,
    /// The count shown, 0 for none, and what a screen reader says for it.
    pub(crate) badge: (u32, String),
    pub(crate) colors: BadgeColors,
}

impl Taskbar {
    pub fn new() -> Self { Self::default() }

    pub fn progress(mut self, progress: TaskbarProgress) -> Self {
        self.progress = progress;
        self
    }

    /// A count over the button's corner (above 9 it reads "9+"); 0 shows none. `description` is
    /// what the taskbar tells a screen reader, such as "2 sessions need you".
    pub fn badge(mut self, count: u32, description: impl Into<String>) -> Self {
        self.badge = (count, if count == 0 { String::new() } else { description.into() });
        self
    }

    /// The badge's disc, the count on it and the rim round it, for an app whose badge wears its
    /// own colours. Their alpha is not used. Windows only: the macOS Dock draws its own.
    pub fn badge_colors(mut self, fill: crate::Color, ink: crate::Color, rim: crate::Color) -> Self {
        let bytes = |c: crate::Color| [c.r, c.g, c.b].map(|v| (crate::color::srgb_encode(v).clamp(0.0, 1.0) * 255.0).round() as u8);
        self.colors = BadgeColors { fill: bytes(fill), ink: bytes(ink), rim: bytes(rim) };
        self
    }

    pub fn count(&self) -> u32 { self.badge.0 }
    pub fn shown_progress(&self) -> TaskbarProgress { self.progress }
}
