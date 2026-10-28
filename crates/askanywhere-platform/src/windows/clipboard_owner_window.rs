//! Our clipboard owner: a message-only window on its own thread.
//!
//! All our clipboard writes (paste payload, restores) are owned by this window. That gives:
//! - delayed rendering: payload bytes are handed over on `WM_RENDERFORMAT`, i.e. when an app
//!   actually pastes, and we see whether the reader is the target app (not a clipboard
//!   manager reading early), which decides when restoring is safe;
//! - `WM_DESTROYCLIPBOARD`: someone else took the clipboard, so we must not restore over it.

use std::sync::OnceLock;
use std::time::Duration;

use parking_lot::{Condvar, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    EmptyClipboard, GetOpenClipboardWindow, IsClipboardFormatAvailable, SetClipboardData,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, WM_DESTROYCLIPBOARD, WM_RENDERALLFORMATS, WM_RENDERFORMAT,
};

use crate::target_window::TargetWindow;
use crate::windows::clipboard_access as access;
use crate::windows::clipboard_snapshot::{self, ClipboardSnapshot};
use crate::windows::message_only_window;
use crate::windows::target_window_info::{belongs_to_target, window_pid};

struct OwnerState {
    /// Formats offered for delayed rendering, with their bytes.
    pending: Vec<(u32, Vec<u8>)>,
    /// App whose read of the payload we wait for.
    target: Option<TargetWindow>,
    target_read: bool,
    /// We still own what we last offered (no `WM_DESTROYCLIPBOARD` since).
    owned: bool,
}

static STATE: Mutex<OwnerState> = Mutex::new(OwnerState {
    pending: Vec::new(),
    target: None,
    target_read: false,
    owned: false,
});
static CHANGED: Condvar = Condvar::new();

/// How an offered paste payload was consumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadRead {
    ByTarget,
    /// Someone else replaced the clipboard.
    Lost,
    TimedOut,
}

pub struct ClipboardOwner {
    hwnd: isize,
}

/// The process-wide owner window, started on first use. `None` if it could not be created.
pub fn get() -> Option<&'static ClipboardOwner> {
    static OWNER: OnceLock<Option<ClipboardOwner>> = OnceLock::new();
    OWNER.get_or_init(start).as_ref()
}

impl ClipboardOwner {
    pub fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut core::ffi::c_void)
    }

    /// Replaces the clipboard with `formats` for delayed rendering, tagged as excluded from
    /// clipboard history/cloud. `target` is the app whose read we wait for.
    pub fn offer(&self, formats: Vec<(u32, Vec<u8>)>, target: &TargetWindow) -> bool {
        let Some(_open) = access::open(Some(self.hwnd())) else {
            return false;
        };
        // EmptyClipboard sends WM_DESTROYCLIPBOARD to the previous owner (maybe us), so our
        // state is set only afterwards.
        // SAFETY: the clipboard is open on this thread with our window as owner.
        if unsafe { EmptyClipboard() }.is_err() {
            return false;
        }
        let ids: Vec<u32> = formats.iter().map(|(id, _)| *id).collect();
        *STATE.lock() = OwnerState {
            pending: formats,
            target: Some(target.clone()),
            target_read: false,
            owned: true,
        };
        // SAFETY: as above; a null handle requests delayed rendering. Its return value is
        // null on success too, so availability is checked instead.
        let offered = ids.iter().all(|&id| unsafe {
            let _ = SetClipboardData(id, None);
            IsClipboardFormatAvailable(id).is_ok()
        });
        access::write_exclusion_tags();
        offered
    }

    /// Waits until the target app reads the offered payload, someone replaces the
    /// clipboard, or `ceiling` passes.
    pub fn wait_for_target_read(&self, ceiling: Duration) -> PayloadRead {
        let mut state = STATE.lock();
        CHANGED.wait_while_for(&mut state, |s| s.owned && !s.target_read, ceiling);
        if state.target_read {
            PayloadRead::ByTarget
        } else if !state.owned {
            PayloadRead::Lost
        } else {
            PayloadRead::TimedOut
        }
    }

    /// We still hold the clipboard we last wrote (nobody copied anything since).
    pub fn still_owner(&self) -> bool {
        STATE.lock().owned && access::owner_window() == self.hwnd()
    }

    /// Restores `snapshot` if `still_ours` holds once the clipboard is open (see
    /// [`clipboard_snapshot::restore`]).
    pub fn restore(&self, snapshot: &ClipboardSnapshot, still_ours: impl FnOnce() -> bool) -> bool {
        clipboard_snapshot::restore(snapshot, self.hwnd(), still_ours)
    }

    /// [`Self::restore`], unless a capture or paste saved the clipboard since `takes` (see
    /// [`clipboard_snapshot::restore_unless_taken_since`]).
    pub fn restore_unless_taken_since(
        &self,
        takes: u64,
        snapshot: &ClipboardSnapshot,
        still_ours: impl FnOnce() -> bool,
    ) -> bool {
        clipboard_snapshot::restore_unless_taken_since(takes, snapshot, self.hwnd(), still_ours)
    }

    /// Restores `snapshot` over our own offered payload, unless someone copied since.
    pub fn restore_over_payload(&self, snapshot: &ClipboardSnapshot) -> bool {
        let hwnd = self.hwnd();
        self.restore(snapshot, || {
            STATE.lock().owned && access::owner_window() == hwnd
        })
    }
}

fn start() -> Option<ClipboardOwner> {
    let hwnd = message_only_window::spawn(
        "clipboard-owner",
        "AskAnywhereClipboardOwner",
        Some(wndproc),
    )?;
    Some(ClipboardOwner {
        hwnd: hwnd.0 as isize,
    })
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_RENDERFORMAT => crate::ffi_guard!((), { render(wparam.0 as u32) }),
        WM_RENDERALLFORMATS => crate::ffi_guard!((), { render_all(hwnd) }),
        WM_DESTROYCLIPBOARD => crate::ffi_guard!((), { lost() }),
        // SAFETY: default handling with the unchanged arguments.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

/// An app asked for one delayed format. The clipboard is already open by that app.
fn render(format: u32) {
    // SAFETY: plain query; null when the reader opened the clipboard without a window.
    let reader = unsafe { GetOpenClipboardWindow() }.unwrap_or_default();
    let reader_pid = if reader.is_invalid() {
        0
    } else {
        window_pid(reader)
    };
    let target = STATE.lock().target.clone();
    let by_target = target.is_some_and(|t| belongs_to_target(reader_pid, &t));
    // Exe names only (no titles or content): shows which clipboard tools interfere.
    let reader_exe = crate::windows::process_info::open(reader_pid).and_then(|p| p.exe_name());
    tracing::info!(format, by_target, ?reader_exe, "paste payload read");

    let mut state = STATE.lock();
    if let Some((_, bytes)) = state.pending.iter().find(|(id, _)| *id == format)
        && let Err(e) = access::write_format(format, bytes)
    {
        tracing::warn!(error = %e, "delayed clipboard format not rendered");
    }
    if by_target {
        state.target_read = true;
        CHANGED.notify_all();
    }
}

/// Our window is going away while still owning delayed formats: render them all now.
fn render_all(hwnd: HWND) {
    let Some(_open) = access::open(Some(hwnd)) else {
        return;
    };
    if access::owner_window() != hwnd {
        return;
    }
    for (format, bytes) in &STATE.lock().pending {
        let _ = access::write_format(*format, bytes);
    }
}

fn lost() {
    let mut state = STATE.lock();
    state.owned = false;
    state.pending.clear();
    CHANGED.notify_all();
}
