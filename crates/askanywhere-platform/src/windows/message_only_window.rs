//! A hidden message-only window on its own thread, for receiving system messages (e.g.
//! clipboard ownership notifications) without any UI.

use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG, RegisterClassExW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSEXW, WNDPROC,
};
use windows::core::{HSTRING, PCWSTR};

const START_WAIT: Duration = Duration::from_secs(2);

/// Starts thread `name` with a message-only window of class `class` (registered once per
/// process) whose messages go to `wndproc`, then pumps its messages for the process
/// lifetime. Returns the window handle, or `None` if it could not be created.
pub fn spawn(name: &str, class: &'static str, wndproc: WNDPROC) -> Option<HWND> {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || match create(class, wndproc) {
            Ok(hwnd) => {
                let _ = tx.send(Some(hwnd.0 as isize));
                pump_messages();
            }
            Err(e) => {
                tracing::warn!(error = %e, class, "message-only window not created");
                let _ = tx.send(None);
            }
        });
    spawned.ok()?;
    let hwnd = rx.recv_timeout(START_WAIT).ok().flatten()?;
    Some(HWND(hwnd as *mut core::ffi::c_void))
}

fn create(class: &str, wndproc: WNDPROC) -> windows::core::Result<HWND> {
    let class = HSTRING::from(class);
    // SAFETY: registers a class for `wndproc` (a plain `extern "system"` fn) and creates a
    // message-only window of it, owned by this thread; `class` outlives both calls.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class_info = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: wndproc,
            hInstance: instance.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        if RegisterClassExW(&class_info) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
    }
}

fn pump_messages() {
    let mut msg = MSG::default();
    // SAFETY: standard message loop for windows owned by this thread; GetMessageW returns
    // -1 on error, which also ends the loop.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        // SAFETY: `msg` was just filled by GetMessageW on this thread.
        unsafe { DispatchMessageW(&msg) };
    }
}
