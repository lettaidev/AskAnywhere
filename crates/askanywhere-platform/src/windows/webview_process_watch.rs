//! Watches the popup's WebView2 processes. When the page's renderer or the browser process
//! exits or hangs, the popup is dead (blank, no IPC) and the app recovers it. Other failures
//! (GPU, utility processes) are recovered by WebView2 itself.

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE, ICoreWebView2Controller,
};
use webview2_com::ProcessFailedEventHandler;

const FATAL: [COREWEBVIEW2_PROCESS_FAILED_KIND; 3] = [
    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
];

/// Calls `on_dead(browser_gone)` (on the UI thread, inside the WebView2 event) when the page
/// became unusable: `browser_gone` means the whole WebView2 instance is lost (rebuild the
/// window), otherwise only the page's renderer (a reload recovers). Keep `on_dead` short:
/// post the actual recovery instead of doing it there.
pub fn watch_process_failures(
    controller: &ICoreWebView2Controller,
    on_dead: impl Fn(bool) + 'static,
) -> windows::core::Result<()> {
    let handler = ProcessFailedEventHandler::create(Box::new(move |_webview, args| {
        crate::ffi_guard!(Ok(()), {
            // Unknown kind (the query failed) counts as the browser process gone.
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
            if let Some(args) = args {
                // SAFETY: COM call on live event args, on the UI thread.
                let _ = unsafe { args.ProcessFailedKind(&mut kind) };
            }
            if FATAL.contains(&kind) {
                tracing::error!(kind = kind.0, "popup webview process failed");
                on_dead(kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED);
            }
            Ok(())
        })
    }));
    let mut token = 0i64;
    // SAFETY: COM calls on a live controller handed out by wry on the UI thread. The handler
    // stays registered for the webview's lifetime.
    unsafe {
        controller
            .CoreWebView2()?
            .add_ProcessFailed(&handler, &mut token)
    }
}
