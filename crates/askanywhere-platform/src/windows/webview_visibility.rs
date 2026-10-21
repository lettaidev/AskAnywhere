//! WebView2 resource hints for the popup's hidden/shown states.
//!
//! Hidden: controller `IsVisible = false` (stops rendering/compositing, so idle CPU is ~0)
//! and memory target LOW. Shown: the reverse. (`TrySuspend` is deliberately not used: MS docs
//! advise against mixing it with the memory target level.)

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    ICoreWebView2_19, ICoreWebView2Controller,
};
use windows::core::Interface;

/// Applies the hidden/shown hints. The memory level needs WebView2 runtime ≥ 1.0.2210
/// (`ICoreWebView2_19`); on older runtimes only the visibility part is applied and the
/// error is returned for logging.
pub fn set_webview_hidden(
    controller: &ICoreWebView2Controller,
    hidden: bool,
) -> windows::core::Result<()> {
    let level = if hidden {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    // SAFETY: COM calls on a live controller handed out by wry on the UI thread.
    unsafe {
        controller.SetIsVisible(!hidden)?;
        let webview: ICoreWebView2_19 = controller.CoreWebView2()?.cast()?;
        webview.SetMemoryUsageTargetLevel(level)
    }
}
