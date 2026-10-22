//! Anchor for placing the popup: the target's text caret, when the app uses the system
//! caret (Notepad, Win32 edits). Chromium/Electron/Office draw their own caret and report
//! none; the caller then falls back to the mouse cursor.

use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetGUIThreadInfo};

use crate::target_window::TargetWindow;
use crate::windows::target_window_info::window_thread;

/// Bottom-left corner of the caret in screen coordinates, if the target reports a caret.
pub fn caret_anchor(target: &TargetWindow) -> Option<(i32, i32)> {
    let thread = window_thread(target.hwnd)?;
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid, sized GUITHREADINFO.
    unsafe { GetGUIThreadInfo(thread, &mut info) }.ok()?;
    let caret = info.rcCaret;
    if info.hwndCaret.is_invalid() || caret.bottom <= caret.top {
        return None;
    }
    let mut point = POINT {
        x: caret.left,
        y: caret.bottom,
    };
    // SAFETY: `point` is a valid POINT; the handle may be stale, which makes the call fail.
    unsafe { ClientToScreen(info.hwndCaret, &mut point) }
        .as_bool()
        .then_some((point.x, point.y))
}
