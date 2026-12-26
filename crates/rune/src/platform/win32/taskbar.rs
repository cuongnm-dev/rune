//! The taskbar button's progress, overlay badge and flash (`crate::taskbar`), through the
//! shell's `ITaskbarList3`. The UI thread only compares and hands the state on: a thread of its
//! own (made on the first state that shows something, asleep on its channel in between) makes
//! the shell's object, which loads the shell's taskbar DLLs, draws the badges and makes the
//! calls, which go to Explorer.
//!
//! The badge is an icon drawn here with GDI at the taskbar's small-icon size for the window's
//! scale: a disc with the count on it, anti-aliased, kept per count, size and colours for the
//! run. The count is centred by its ink, not by the font's cell ([`ink_box`]). A button Explorer makes again (it restarted) announces itself with
//! `TaskbarButtonCreated`; each window's subclass hears it and sends its state again.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Shell::{ITaskbarList3, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_PAUSED, TBPFLAG, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::PCWSTR;

use crate::taskbar::{BadgeColors, Taskbar, TaskbarProgress};

const SUBCLASS: usize = 0x5255_4e54;
/// The count is drawn this many times the icon's size, then averaged down into its box.
const SUPER: i32 = 8;
/// How much the averaged coverage is stretched about its half.
const EDGE: f64 = 1.5;

/// The badges made so far, by count, size and colours.
type Icons = HashMap<(u32, i32, BadgeColors), isize>;

/// One state for the worker to show: the window, what it showed, what it shows now.
struct Job {
    hwnd: isize,
    before: Taskbar,
    state: Taskbar,
}

thread_local! {
    /// What each window shows, to skip a call that changes nothing and to send again to a new button.
    static SHOWN: RefCell<HashMap<isize, Taskbar>> = RefCell::new(HashMap::new());
}

fn worker() -> &'static std::sync::Mutex<Sender<Job>> {
    static WORKER: OnceLock<std::sync::Mutex<Sender<Job>>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (to, from) = channel();
        if let Err(e) = std::thread::Builder::new().name("rune-taskbar".into()).spawn(move || run(from)) { eprintln!("rune: taskbar: {e}"); }
        std::sync::Mutex::new(to)
    })
}

/// Shows `state` on `window`'s taskbar button. Call it on the UI thread.
pub(crate) fn set(window: &winit::window::Window, state: Taskbar) {
    let Some(hwnd) = super::hwnd(window) else { return };
    let key = hwnd as isize;
    let before = SHOWN.with_borrow(|s| s.get(&key).cloned());
    if before.as_ref().unwrap_or(&Taskbar::default()) == &state { return; }
    if before.is_none() {
        // SAFETY: the subclass keeps no pointer and goes at WM_NCDESTROY.
        unsafe { windows_sys::Win32::UI::Shell::SetWindowSubclass(hwnd, Some(procedure), SUBCLASS, 0); }
    }
    SHOWN.with_borrow_mut(|s| s.insert(key, state.clone()));
    send(Job { hwnd: key, before: before.unwrap_or_default(), state });
}

fn send(job: Job) {
    worker().lock().unwrap_or_else(|e| e.into_inner()).send(job).ok();
}

fn run(from: Receiver<Job>) {
    // SAFETY: this thread's own single-threaded apartment, for the shell's object.
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() { return; }
    let started = crate::time::now();
    let Some(list) = list() else { return };
    eprintln!("rune: taskbar: the shell's object in {} µs off the UI thread", started.elapsed().as_micros());
    let mut icons = HashMap::new();
    while let Ok(job) = from.recv() {
        apply(&list, &mut icons, HWND(job.hwnd as *mut _), &job.before, &job.state);
    }
}
/// Flashes `window`'s taskbar button twice and leaves it lit until the window comes forward,
/// or stops it (`on` false). Nothing flashes while Focus Assist (Do not disturb) holds
/// notifications back, or for a window in front.
pub(crate) fn flash(window: &winit::window::Window, on: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FLASHW_STOP, FLASHW_TRAY, FLASHWINFO, FlashWindowEx, GetForegroundWindow};
    let Some(hwnd) = super::hwnd(window) else { return };
    // SAFETY: plain calls on a live window this thread owns.
    unsafe {
        if on && (GetForegroundWindow() == hwnd || !accepts_notifications()) { return; }
        let info = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd, dwFlags: if on { FLASHW_TRAY } else { FLASHW_STOP }, uCount: if on { 2 } else { 0 }, dwTimeout: 0 };
        FlashWindowEx(&info);
    }
}

/// Whether the person takes notifications now: not in Focus Assist, a full-screen app, a
/// presentation or the first hour after setup (`SHQueryUserNotificationState`).
fn accepts_notifications() -> bool {
    use windows_sys::Win32::UI::Shell::{QUNS_ACCEPTS_NOTIFICATIONS, SHQueryUserNotificationState};
    let mut state = 0;
    // SAFETY: fills `state`.
    unsafe { SHQueryUserNotificationState(&mut state) >= 0 && state == QUNS_ACCEPTS_NOTIFICATIONS }
}

fn list() -> Option<ITaskbarList3> {
    // SAFETY: the shell's taskbar object in this thread's apartment, initialised before use as
    // its contract asks.
    unsafe {
        let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok()?;
        list.HrInit().ok()?;
        Some(list)
    }
}

fn apply(list: &ITaskbarList3, icons: &mut Icons, hwnd: HWND, before: &Taskbar, state: &Taskbar) {
    // SAFETY: shell calls about a window of this process (gone, they fail harmlessly).
    unsafe {
        if before.progress != state.progress {
            let flag: TBPFLAG = match state.progress {
                TaskbarProgress::None => TBPF_NOPROGRESS,
                TaskbarProgress::Busy => TBPF_INDETERMINATE,
                TaskbarProgress::Paused => TBPF_PAUSED,
                TaskbarProgress::Error => TBPF_ERROR,
            };
            // A paused or failed bar shows its value: full.
            if matches!(state.progress, TaskbarProgress::Paused | TaskbarProgress::Error) { list.SetProgressValue(hwnd, 1, 1).ok(); }
            list.SetProgressState(hwnd, flag).ok();
        }
        if before.badge != state.badge || before.colors != state.colors {
            let (count, description) = &state.badge;
            let icon = if *count == 0 { HICON::default() } else { HICON(badge_icon(icons, hwnd, *count, state.colors) as *mut _) };
            let description: Vec<u16> = description.encode_utf16().chain([0]).collect();
            list.SetOverlayIcon(hwnd, icon, PCWSTR(description.as_ptr())).ok();
        }
    }
}

fn button_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    // SAFETY: the name is NUL-terminated.
    *MESSAGE.get_or_init(|| unsafe { windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW("TaskbarButtonCreated\0".encode_utf16().collect::<Vec<u16>>().as_ptr()) })
}

unsafe extern "system" fn procedure(hwnd: windows_sys::Win32::Foundation::HWND, msg: u32, w: usize, l: isize, _: usize, _: usize) -> isize {
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_NCDESTROY;
    if msg == WM_NCDESTROY {
        SHOWN.with(|s| s.try_borrow_mut().map(|mut s| s.remove(&(hwnd as isize))).ok());
        // SAFETY: removes this subclass from the window it was set on.
        unsafe { RemoveWindowSubclass(hwnd, Some(procedure), SUBCLASS) };
    } else if msg == button_created() {
        // A new button (Explorer restarted): it shows nothing until told again.
        if let Some(state) = SHOWN.with(|s| s.try_borrow().ok().and_then(|s| s.get(&(hwnd as isize)).cloned())) {
            send(Job { hwnd: hwnd as isize, before: Taskbar::default(), state });
        }
    }
    // SAFETY: passes every message on.
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

/// The overlay icon for `count` at the taskbar's small-icon size for `hwnd`'s scale.
fn badge_icon(icons: &mut Icons, hwnd: HWND, count: u32, colors: BadgeColors) -> isize {
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSMICON;
    // SAFETY: reads the window's scale and a system metric.
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd.0).max(96)) }.max(16);
    let count = count.min(10);
    if let Some(&icon) = icons.get(&(count, size, colors)) { return icon; }
    // An icon GDI couldn't make shows no badge, and is tried again the next time it's asked for.
    let Some(icon) = draw_badge(count, size, colors) else { return 0 };
    icons.insert((count, size, colors), icon);
    icon
}

/// The box, in the icon's pixels, that a count's ink `ink_w` by `ink_h` fills: left, top, width,
/// height. Each side has the icon's parity, so the margins at both ends of it are whole pixels and
/// equal. `long` is the two-glyph "9+", drawn shorter and, past its room, narrower.
fn ink_box(size: i32, long: bool, ink_w: i32, ink_h: i32) -> (i32, i32, i32, i32) {
    let odd = size & 1;
    let fit = |v: f64| (((v - f64::from(odd)) / 2.0).round() as i32 * 2 + odd).max(2 - odd);
    let height = fit(f64::from(size) * if long { 0.5 } else { 0.6 });
    let room = size - 2 * ((size + 7) / 8);
    let width = fit(f64::from(height) * f64::from(ink_w) / f64::from(ink_h.max(1))).min(room);
    ((size - width) / 2, (size - height) / 2, width, height)
}

/// How much of each of the icon's `size` square pixels the count covers, 0 to 1: drawn large,
/// then its ink's bounds averaged into [`ink_box`]. None when GDI can't draw it.
fn count_coverage(count: u32, size: i32) -> Option<Vec<f64>> {
    use windows_sys::Win32::Graphics::Gdi::*;
    let long = count >= 10;
    let mut label: Vec<u16> = (if long { "9+".to_owned() } else { count.to_string() }).encode_utf16().collect();
    let big = size * SUPER;
    // SAFETY: a plain C struct, all zeroes valid.
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: big, biHeight: -big, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, biSizeImage: 0, biXPelsPerMeter: 0, biYPelsPerMeter: 0, biClrUsed: 0, biClrImportant: 0 };
    // SAFETY: GDI objects made, used and deleted here; the DIB section, made, holds `big * big`
    // 32-bit pixels at its non-null bits pointer.
    let drawn: Vec<u8> = unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() { return None; }
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() { DeleteObject(bitmap); }
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bitmap);
        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let font = CreateFontW(-(big / 2), 0, 0, 0, FW_BOLD as i32, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, ANTIALIASED_QUALITY as u32, DEFAULT_PITCH as u32, face.as_ptr());
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00FF_FFFF);
        let mut rect = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: big, bottom: big };
        DrawTextW(dc, label.as_mut_ptr(), label.len() as i32, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        GdiFlush();
        let drawn = std::slice::from_raw_parts(bits.cast::<u8>(), (big * big) as usize * 4).chunks_exact(4).map(|p| p[1]).collect();
        SelectObject(dc, old_font);
        DeleteObject(font);
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        drawn
    };
    // The ink's bounds: the pixels more than half covered.
    let (mut x0, mut y0, mut x1, mut y1) = (big, big, 0, 0);
    for (i, _) in drawn.iter().enumerate().filter(|(_, v)| **v >= 128) {
        let (x, y) = (i as i32 % big, i as i32 / big);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
    }
    if x0 >= x1 || y0 >= y1 { return None; }
    let (left, top, width, height) = ink_box(size, long, x1 - x0, y1 - y0);
    // Where sample `s` of box pixel `n` falls in the ink, `from..to` mapped onto `len` pixels.
    let source = |n: i32, s: i32, len: i32, from: i32, to: i32| from + ((f64::from(n) + (f64::from(s) + 0.5) / f64::from(SUPER)) * f64::from(to - from) / f64::from(len)) as i32;
    let mut out = vec![0.0; (size * size) as usize];
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0u32;
            for j in 0..SUPER {
                let row = source(y, j, height, y0, y1) * big;
                for i in 0..SUPER {
                    sum += u32::from(drawn[(row + source(x, i, width, x0, x1)) as usize]);
                }
            }
            let mean = f64::from(sum) / f64::from(255 * SUPER * SUPER);
            // A steeper edge than the plain average's: a stem a few pixels wide reads soft without it.
            out[((top + y) * size + left + x) as usize] = ((mean - 0.5) * EDGE + 0.5).clamp(0.0, 1.0);
        }
    }
    Some(out)
}

/// A `size` square icon's pixels, premultiplied BGRA: the disc with its rim, and `count` (10 reads
/// "9+") on it.
fn badge_pixels(count: u32, size: i32, colors: BadgeColors) -> Option<Vec<u8>> {
    let coverage = count_coverage(count, size)?;
    let r = f64::from(size) / 2.0;
    let rim = (f64::from(size) / 16.0).max(1.0);
    let mut out = Vec::with_capacity(coverage.len() * 4);
    for (i, &t) in coverage.iter().enumerate() {
        let (x, y) = ((i % size as usize) as f64 + 0.5 - r, (i / size as usize) as f64 + 0.5 - r);
        let d = (x * x + y * y).sqrt();
        let a = (r - d + 0.5).clamp(0.0, 1.0);
        let inside = if a > 0.0 { ((r - rim - d + 0.5).clamp(0.0, 1.0) / a).min(1.0) } else { 0.0 };
        let mix = |c: usize| {
            let disc = f64::from(colors.rim[c]) * (1.0 - inside) + f64::from(colors.fill[c]) * inside;
            ((disc * (1.0 - t) + f64::from(colors.ink[c]) * t) * a).round() as u8
        };
        out.extend_from_slice(&[mix(2), mix(1), mix(0), (a * 255.0).round() as u8]);
    }
    Some(out)
}

/// [`badge_pixels`] as an icon. None when GDI can't make one (out of GDI objects or memory).
fn draw_badge(count: u32, size: i32, colors: BadgeColors) -> Option<isize> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};
    let pixels = badge_pixels(count, size, colors)?;
    // SAFETY: a plain C struct, all zeroes valid.
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, biSizeImage: 0, biXPelsPerMeter: 0, biYPelsPerMeter: 0, biClrUsed: 0, biClrImportant: 0 };
    // SAFETY: GDI objects made, used and deleted here; the DIB section, made, holds the
    // `size * size` 32-bit pixels `pixels` has.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() { return None; }
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if color.is_null() || bits.is_null() {
            if !color.is_null() { DeleteObject(color); }
            DeleteDC(dc);
            return None;
        }
        std::slice::from_raw_parts_mut(bits.cast::<u8>(), pixels.len()).copy_from_slice(&pixels);
        let mask = CreateBitmap(size, size, 1, 1, std::ptr::null());
        let icon = CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color });
        DeleteObject(mask);
        DeleteObject(color);
        DeleteDC(dc);
        (!icon.is_null()).then_some(icon as isize)
    }
}

#[cfg(test)]
#[path = "taskbar_tests.rs"]
mod tests;
