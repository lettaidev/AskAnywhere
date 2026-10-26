//! Message handling of the screen-area overlay window: drag, paint, and every way it ends.
//! The overlay's state lives in a thread-local, so the window procedure never holds a raw
//! pointer; re-entrant messages (sent while another is handled) find it busy and skip.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, PAINTSTRUCT,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GetForegroundWindow, PostQuitMessage, WA_CLICKACTIVE,
    WA_INACTIVE, WM_ACTIVATE, WM_CANCELMODE, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WM_TIMER,
};

use super::screen_region_geometry::{ScreenRect, is_tiny, normalize_drag, repaint_rect};
use super::screen_region_overlay_paint::{BORDER, OverlayCanvas};

struct Overlay {
    canvas: OverlayCanvas,
    /// Top-left of the window on the virtual screen (client → screen coordinates).
    origin: (i32, i32),
    anchor: Option<(i32, i32)>,
    /// Client coordinates.
    selection: Option<ScreenRect>,
    result: Option<ScreenRect>,
    /// The overlay has had the foreground, so losing it means the user went elsewhere.
    activated: bool,
    done: bool,
}

thread_local! {
    static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) };
}

/// Makes `canvas` this thread's overlay (window at `origin`), before the window is created.
pub(super) fn install(canvas: OverlayCanvas, origin: (i32, i32)) {
    OVERLAY.with(|o| {
        *o.borrow_mut() = Some(Overlay {
            canvas,
            origin,
            anchor: None,
            selection: None,
            result: None,
            activated: false,
            done: false,
        });
    });
}

/// Removes this thread's overlay: its region in client coordinates (`None`: cancelled) and
/// its canvas (to crop from). `None`: there was no overlay.
pub(super) fn take() -> Option<(Option<ScreenRect>, OverlayCanvas)> {
    OVERLAY
        .with(|o| o.borrow_mut().take())
        .map(|o| (o.result, o.canvas))
}

/// The overlay took the foreground (verified by the caller).
pub(super) fn mark_activated() {
    with(|o| o.activated = true);
}

pub(super) unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    crate::ffi_guard!(LRESULT(0), {
        match handle(hwnd, msg, wp, lp) {
            Some(result) => result,
            // SAFETY: default handling of a message for our own window.
            None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        }
    })
}

/// `None`: let Windows handle the message.
fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let point = || {
        (
            i32::from(lp.0 as u16 as i16),
            i32::from((lp.0 >> 16) as u16 as i16),
        )
    };
    match msg {
        WM_ERASEBKGND => return Some(LRESULT(1)),
        WM_PAINT => paint(hwnd),
        WM_LBUTTONDOWN => {
            with(|o| {
                o.anchor = Some(point());
                o.selection = None;
            });
            // SAFETY: our window; mouse-up arrives even outside it.
            unsafe { SetCapture(hwnd) };
        }
        WM_MOUSEMOVE => drag_to(hwnd, point()),
        WM_LBUTTONUP => {
            let rect = with(|o| o.anchor.take().map(|a| normalize_drag(a, point()))).flatten();
            // SAFETY: releases our own capture.
            let _ = unsafe { ReleaseCapture() };
            if let Some(rect) = rect {
                let dpi = with(|o| dpi_at(o.origin, point())).unwrap_or(96);
                finish(hwnd, (!is_tiny(rect, dpi)).then_some(rect));
            }
        }
        WM_KEYDOWN if wp.0 == usize::from(VK_ESCAPE.0) => finish(hwnd, None),
        WM_RBUTTONDOWN | WM_TIMER | WM_CLOSE | WM_CANCELMODE => finish(hwnd, None),
        WM_ACTIVATE => {
            let state = u32::from(wp.0 as u16);
            if state == WA_INACTIVE {
                if with(|o| o.activated) == Some(true) {
                    finish(hwnd, None);
                }
            } else if state == WA_CLICKACTIVE
                // SAFETY: no arguments. Only a real foreground counts: a local activation
                // (process in the background) would make the activation retry's input
                // detach look like the user leaving.
                || unsafe { GetForegroundWindow() } == hwnd
            {
                mark_activated();
            }
            return None;
        }
        // Content is 1:1 physical pixels: never resize.
        WM_DPICHANGED => {}
        // SAFETY: ends this thread's overlay message loop.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return None,
    }
    Some(LRESULT(0))
}

/// Runs `f` on this thread's overlay; `None` if there is none or it is in use (a message
/// sent while another one is being handled).
fn with<R>(f: impl FnOnce(&mut Overlay) -> R) -> Option<R> {
    OVERLAY.with(|o| o.try_borrow_mut().ok()?.as_mut().map(f))
}

/// DPI of the monitor under client point `point` of a window at `origin` (a drag on a
/// 150 % monitor needs 12 px, not 8, to count).
fn dpi_at(origin: (i32, i32), point: (i32, i32)) -> u32 {
    let at = POINT {
        x: origin.0 + point.0,
        y: origin.1 + point.1,
    };
    let (mut x, mut y) = (96, 96);
    // SAFETY: plain queries; on failure the 96 default stays.
    unsafe {
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x
}

fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: WM_PAINT of our window; EndPaint below balances BeginPaint.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    with(|o| o.canvas.paint(hdc, ps.rcPaint, o.selection));
    // SAFETY: as above.
    let _ = unsafe { EndPaint(hwnd, &ps) };
}

fn drag_to(hwnd: HWND, point: (i32, i32)) {
    let dirty = with(|o| {
        let new = normalize_drag(o.anchor?, point);
        let dirty = repaint_rect(o.selection, new, BORDER);
        o.selection = Some(new);
        Some(dirty)
    });
    if let Some(d) = dirty.flatten() {
        let rect = RECT {
            left: d.x,
            top: d.y,
            right: d.right(),
            bottom: d.bottom(),
        };
        // SAFETY: our window; `rect` lives across the call.
        let _ = unsafe { InvalidateRect(Some(hwnd), Some(&rect), false) };
    }
}

/// Records the outcome once (later events, e.g. losing focus while closing, change nothing)
/// and closes the window.
pub(super) fn finish(hwnd: HWND, result: Option<ScreenRect>) {
    let first = with(|o| {
        if o.done {
            return false;
        }
        o.done = true;
        o.result = result;
        true
    });
    if first == Some(true) {
        // SAFETY: our window, on its own thread.
        let _ = unsafe { DestroyWindow(hwnd) };
    }
}
