//! The screen-area overlay: a topmost window over every monitor showing the frozen frame
//! dimmed; the user drags a rectangle. Runs on the calling thread (a fresh worker per
//! overlay) with its own message loop and returns once the window is gone.
//!
//! Ends with a region on mouse-up, or with nothing on Esc, right-click, a tiny drag, losing
//! the foreground (Alt+Tab, Win+L), [`RegionRequest::cancel`] or after two minutes.

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::time::Duration;

use windows::Win32::Foundation::{E_UNEXPECTED, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, IDC_CROSS, IsWindow,
    LoadCursorW, MSG, PM_REMOVE, PeekMessageW, PostMessageW, RegisterClassExW, SW_SHOW, SetTimer,
    ShowWindow, WM_CLOSE, WM_QUIT, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

use super::screen_grab::{PerMonitorDpi, ScreenFrame};
use super::screen_region_geometry::ScreenRect;
use super::screen_region_overlay_paint::OverlayCanvas;
use super::screen_region_overlay_wndproc as wndproc;
use crate::platform_types::{ActivationOutcome, WindowHandle};
use crate::windows::foreground_window;

const CLASS: windows::core::PCWSTR = w!("AskAnywhereScreenArea");
/// Safety net: an overlay nobody answers closes itself.
const TIMEOUT_MS: u32 = 120_000;
const TIMER_ID: usize = 1;
/// How long a new overlay waits for the previous one to close.
const OPEN_WAIT: Duration = Duration::from_millis(500);

/// One overlay at a time per process.
static OPEN: AtomicBool = AtomicBool::new(false);

/// One screen-area selection, owned by the session that asked for it. Cancelling (any
/// thread, at any time, even before the overlay exists) ends this overlay and no other.
#[derive(Default)]
pub struct RegionRequest {
    cancelled: AtomicBool,
    /// The overlay window while it is up, else 0.
    hwnd: AtomicIsize,
}

impl RegionRequest {
    pub fn cancel(&self) {
        self.cancelled.store(true, SeqCst);
        let hwnd = self.hwnd.load(SeqCst);
        if hwnd != 0 {
            // SAFETY: posting a message to the overlay window recorded while it is up.
            let _ =
                unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(SeqCst)
    }
}

#[derive(Debug)]
pub enum OverlayError {
    /// Another overlay is still open.
    Busy,
    Win32(windows::core::Error),
}

impl fmt::Display for OverlayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str("another screen overlay is open"),
            Self::Win32(e) => write!(f, "screen overlay not shown: {e}"),
        }
    }
}

/// Waits up to `timeout` for an open overlay (of any session) to close; true when none is.
pub fn wait_closed(timeout: Duration) -> bool {
    super::wait_until(timeout, || !OPEN.load(SeqCst))
}

/// Shows the overlay over `frame` and waits for the user. `Ok(Some)`: the chosen part of the
/// frame (its bounds are virtual-screen coordinates); `Ok(None)`: cancelled. The frame is
/// dropped as soon as the overlay holds its own copy.
pub fn select_region(
    frame: ScreenFrame,
    request: &RegionRequest,
) -> Result<Option<ScreenFrame>, OverlayError> {
    let free = || OPEN.compare_exchange(false, true, SeqCst, SeqCst).is_ok();
    if !super::wait_until(OPEN_WAIT, free) {
        return Err(OverlayError::Busy);
    }
    let _slot = ReleaseSlot;
    let _dpi = PerMonitorDpi::enter();
    let bounds = frame.bounds();
    let canvas = OverlayCanvas::new(&frame).map_err(OverlayError::Win32)?;
    drop(frame);
    wndproc::install(canvas, (bounds.x, bounds.y));
    let window = match create_window(bounds) {
        Ok(hwnd) => Window(hwnd),
        Err(e) => {
            wndproc::take();
            return Err(OverlayError::Win32(e));
        }
    };
    request.hwnd.store(window.0.0 as isize, SeqCst);
    if request.is_cancelled() {
        wndproc::finish(window.0, None);
    } else {
        show(window.0);
    }
    pump_messages();
    request.hwnd.store(0, SeqCst);
    let (region, canvas) = wndproc::take().ok_or(OverlayError::Win32(E_UNEXPECTED.into()))?;
    let region = region.map(|r| ScreenRect {
        x: r.x + bounds.x,
        y: r.y + bounds.y,
        ..r
    });
    Ok(region.and_then(|r| canvas.crop(r)))
}

/// Frees the one-overlay slot, whatever way `select_region` ends.
struct ReleaseSlot;

impl Drop for ReleaseSlot {
    fn drop(&mut self) {
        OPEN.store(false, SeqCst);
    }
}

/// The overlay window. Dropping it (normally already destroyed) destroys it on every path,
/// a panic included, so no topmost window is ever left over the screens; then clears this
/// thread's overlay state and the quit message its destruction may have queued.
struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: our window, on its own thread; destroying a destroyed one is skipped.
        unsafe {
            if IsWindow(Some(self.0)).as_bool() {
                let _ = DestroyWindow(self.0);
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, WM_QUIT, WM_QUIT, PM_REMOVE);
            }
        }
        wndproc::take();
    }
}

fn show(hwnd: HWND) {
    // SAFETY: our window, on this thread.
    let timer = unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        SetTimer(Some(hwnd), TIMER_ID, TIMEOUT_MS, None)
    };
    if timer == 0 {
        tracing::warn!("screen overlay: safety timer not set");
    }
    // A failed activation is fine: a click activates it, and right-click / the hotkey work
    // without focus.
    let outcome = foreground_window::activate_and_verify(WindowHandle::from_raw(hwnd.0 as isize));
    if outcome != ActivationOutcome::Failed {
        wndproc::mark_activated();
    }
}

fn create_window(bounds: ScreenRect) -> windows::core::Result<HWND> {
    static REGISTERED: AtomicBool = AtomicBool::new(false);
    // SAFETY: registers our class (wndproc is a plain `extern "system"` fn; retried until it
    // succeeds) and creates a popup of it owned by this thread.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        if !REGISTERED.load(SeqCst) {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc::wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            if RegisterClassExW(&class) == 0 {
                return Err(windows::core::Error::from_thread());
            }
            REGISTERED.store(true, SeqCst);
        }
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            w!("AskAnywhere screen area"),
            WS_POPUP,
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

fn pump_messages() {
    let mut msg = MSG::default();
    // SAFETY: message loop for this thread's windows; WM_QUIT (posted on WM_DESTROY) or an
    // error (-1) ends it. `Window`'s drop covers a window left by an error.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        // SAFETY: `msg` was just filled by GetMessageW on this thread.
        unsafe { DispatchMessageW(&msg) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::screen_grab::grab_virtual_screen;

    /// Run by hand: `cargo test -p askanywhere-platform -- --ignored --nocapture overlay`.
    /// Drag a region (printed), or press Esc / right-click (prints `None`).
    #[test]
    #[ignore = "interactive: needs a person at the desktop"]
    #[allow(clippy::print_stdout)] // the result is for the person running it
    fn overlay_returns_the_dragged_region() {
        let frame = grab_virtual_screen().unwrap();
        let bounds = frame.bounds();
        let part = select_region(frame, &RegionRequest::default()).unwrap();
        println!(
            "screen {bounds:?}, region {:?}",
            part.as_ref().map(ScreenFrame::bounds)
        );
    }

    #[test]
    fn a_request_cancelled_before_the_overlay_shows_nothing() {
        let request = RegionRequest::default();
        request.cancel();
        let frame = ScreenFrame::new((0, 0), 64, 64, vec![0; 64 * 64 * 4]).unwrap();
        assert!(select_region(frame, &request).unwrap().is_none());
    }
}
