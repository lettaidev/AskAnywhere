//! Frame setup for the undecorated popup.
//!
//! tao keeps `WS_CAPTION` on an undecorated window and hides it in `WM_NCCALCSIZE`, so the
//! frame from creation still has a caption until Windows recalculates it. Windows 11 rounds
//! the corners on request; Windows 10 has no such attribute and keeps square corners.
//!
//! Must run on the thread that owns the window (Tauri's main thread).

use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
};

use crate::platform_types::WindowHandle;
use crate::windows::target_window_info::hwnd;

/// Asks for rounded corners (best effort) and makes Windows drop the hidden caption now.
pub fn prepare(window: WindowHandle) -> windows::core::Result<()> {
    let h = hwnd(window);
    let preference = DWMWCP_ROUND;
    // SAFETY: plain Win32 calls on a window handle owned by this thread; the attribute value
    // points at a live local of the size passed.
    unsafe {
        // Fails on Windows 10 (unknown attribute): the corners just stay square.
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const preference).cast(),
            size_of_val(&preference) as u32,
        );
        SetWindowPos(
            h,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
}
