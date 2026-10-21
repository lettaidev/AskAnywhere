//! Showing the popup without stealing focus, then taking focus with verification.
//!
//! Sequence: `show_without_activation` (popup visible while the target app keeps focus,
//! e.g. during capture) → `activate_and_verify` (clear `WS_EX_NOACTIVATE`, take the
//! foreground, verify; one retry with attached input). Never uses the Alt-key injection trick
//! (tao `set_focus`), which triggers Office KeyTips.
//!
//! All functions must run on the thread that owns the window (Tauri's main thread).

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowThreadProcessId, HWND_TOPMOST, IsHungAppWindow, IsWindow, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WS_EX_NOACTIVATE,
};

use crate::platform_types::{ActivationOutcome, WindowHandle};

fn hwnd(window: WindowHandle) -> HWND {
    HWND(window.raw() as *mut core::ffi::c_void)
}

/// Window that currently has the foreground, if any.
pub fn current_foreground() -> Option<WindowHandle> {
    // SAFETY: no arguments; returns a possibly-null handle.
    let fg = unsafe { GetForegroundWindow() };
    (!fg.is_invalid()).then(|| WindowHandle::from_raw(fg.0 as isize))
}

/// Moves `window` to `position` (physical px, synchronously, so it never appears at the old
/// spot) and shows it topmost without activating it; the previously focused app keeps focus.
pub fn show_without_activation(
    window: WindowHandle,
    position: Option<(i32, i32)>,
) -> windows::core::Result<()> {
    set_no_activate(window, true);
    let h = hwnd(window);
    let (x, y) = position.unwrap_or_default();
    let move_flag = if position.is_some() {
        SWP_NOACTIVATE
    } else {
        SWP_NOMOVE
    };
    // SAFETY: plain Win32 calls on a window handle owned by this thread.
    unsafe {
        SetWindowPos(
            h,
            Some(HWND_TOPMOST),
            x,
            y,
            0,
            0,
            move_flag | SWP_NOSIZE | SWP_NOACTIVATE,
        )?;
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

/// Makes `window` activatable again and tries to give it the foreground and keyboard focus.
/// `SetFocus` on the top-level window lets wry move focus into the WebView2 control.
pub fn activate_and_verify(window: WindowHandle) -> ActivationOutcome {
    set_no_activate(window, false);
    let h = hwnd(window);
    if try_set_foreground(h) {
        return ActivationOutcome::Activated;
    }

    // Retry once with our input queue attached to the foreground thread, which lifts the
    // foreground lock when the hotkey's foreground grant was lost (e.g. the user clicked).
    // SAFETY: plain Win32 calls; attachment is always undone below.
    unsafe {
        let me = GetCurrentThreadId();
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        // Never attach to a hung app's thread: our UI thread would share its stalled queue.
        let attachable = fg_thread != 0 && fg_thread != me && !IsHungAppWindow(fg).as_bool();
        let attached = attachable && AttachThreadInput(me, fg_thread, true).as_bool();
        let _ = BringWindowToTop(h);
        let ok = try_set_foreground(h);
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        if ok {
            ActivationOutcome::ActivatedAfterRetry
        } else {
            ActivationOutcome::Failed
        }
    }
}

/// Hides `window` (no animation, no activation side effects of its own).
pub fn hide(window: WindowHandle) {
    // SAFETY: plain Win32 call on a window handle owned by this thread.
    unsafe {
        let _ = ShowWindow(hwnd(window), SW_HIDE);
    }
}

/// Gives the foreground back to `previous` if it still exists. Returns whether it succeeded.
pub fn restore_foreground(previous: WindowHandle) -> bool {
    let h = hwnd(previous);
    // SAFETY: IsWindow validates the possibly-stale handle before it is used.
    unsafe { IsWindow(Some(h)).as_bool() && SetForegroundWindow(h).as_bool() }
}

fn try_set_foreground(h: HWND) -> bool {
    // SAFETY: plain Win32 calls on a window handle owned by this thread.
    unsafe {
        let _ = SetForegroundWindow(h);
        let ok = GetForegroundWindow() == h;
        if ok {
            let _ = SetFocus(Some(h));
        }
        ok
    }
}

fn set_no_activate(window: WindowHandle, enabled: bool) {
    let h = hwnd(window);
    // SAFETY: read-modify-write of this window's extended style.
    unsafe {
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let flag = WS_EX_NOACTIVATE.0 as isize;
        let next = if enabled { style | flag } else { style & !flag };
        if next != style {
            SetWindowLongPtrW(h, GWL_EXSTYLE, next);
        }
    }
}
