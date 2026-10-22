//! Opens a web link in the user's default browser. Callers validate the URL (http/https
//! only); this module only hands it to the shell.

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

/// `url` must be an absolute `http://` or `https://` URL.
pub fn open_url(url: &str) -> bool {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return false;
    }
    let target = HSTRING::from(url);
    // SAFETY: all strings are NUL-terminated and outlive the call.
    let result = unsafe { ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL) };
    // Values above 32 mean success (documented HINSTANCE convention).
    result.0 as usize > 32
}
