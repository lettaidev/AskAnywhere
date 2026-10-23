//! Windows implementation of the platform layer.

pub mod app_display_name;
pub mod browser_launcher;
pub mod capture_key_guard;
pub mod capture_orchestrator;
pub mod caret_locator;
pub mod clipboard_access;
pub mod clipboard_capture;

pub mod clipboard_html_format;
pub mod clipboard_owner_window;
pub mod clipboard_paste;
pub mod clipboard_snapshot;
pub mod credential_store;
pub mod dll_hardening;
pub mod dpapi;
pub mod durable_file_replace;
pub mod error_reporting;
pub mod foreground_watch;
pub mod foreground_window;
pub mod frameless_window;
pub mod keyboard_input;
pub mod message_only_window;
pub mod process_info;
pub mod running_apps;
pub mod target_window_info;
pub mod ui_language;
pub mod uia_capture;
pub mod uia_worker_pool;
pub mod webview_process_watch;
pub mod webview_visibility;

use std::time::{Duration, Instant};

/// WebView2 controller type, re-exported so the app shell can pass it through without
/// depending on `webview2-com` itself.
pub use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;

/// Polls `done` every 5 ms until it returns true (→ true) or `timeout` passes (→ false).
pub(crate) fn wait_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if done() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
