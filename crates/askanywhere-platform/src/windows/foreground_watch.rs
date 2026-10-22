//! Reports every window of another process that comes to the foreground (WinEvent hook), so
//! the app knows when the user went back to the target app while the popup was open.

use std::sync::OnceLock;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use crate::platform_types::WindowHandle;

type Callback = Box<dyn Fn(WindowHandle) + Send + Sync>;

static CALLBACK: OnceLock<Callback> = OnceLock::new();

/// Installs the hook once, for the process lifetime. Must run on a thread that pumps
/// messages (the app's main thread): `callback` runs there.
pub fn watch(callback: impl Fn(WindowHandle) + Send + Sync + 'static) -> bool {
    if CALLBACK.set(Box::new(callback)).is_err() {
        return false;
    }
    // SAFETY: `on_foreground` matches WINEVENTPROC and lives for the whole process.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    !hook.is_invalid()
}

unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    crate::ffi_guard!((), {
        if object == OBJID_WINDOW.0
            && !hwnd.is_invalid()
            && let Some(callback) = CALLBACK.get()
        {
            callback(WindowHandle::from_raw(hwnd.0 as isize));
        }
    })
}
