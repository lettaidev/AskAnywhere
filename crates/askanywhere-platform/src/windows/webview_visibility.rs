//! WebView2 settings for the popup: resource hints for its hidden/shown states, and the
//! browser shortcuts turned off.
//!
//! Hidden: controller `IsVisible = false` (stops rendering/compositing, so idle CPU is ~0)
//! and memory target LOW. Shown: the reverse. (`TrySuspend` is deliberately not used: MS docs
//! advise against mixing it with the memory target level.)

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    ICoreWebView2_19, ICoreWebView2Controller, ICoreWebView2Settings3,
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

/// Turns off the browser's own keyboard shortcuts (reload, print, find, zoom…) and zoom
/// gestures; the page still receives every key. Needs WebView2 runtime ≥ 1.0.864.
pub fn disable_browser_shortcuts(
    controller: &ICoreWebView2Controller,
) -> windows::core::Result<()> {
    // SAFETY: COM calls on a live controller handed out by wry on the UI thread.
    unsafe {
        let settings: ICoreWebView2Settings3 = controller.CoreWebView2()?.Settings()?.cast()?;
        settings.SetAreBrowserAcceleratorKeysEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)
    }
}
