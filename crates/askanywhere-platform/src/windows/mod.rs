//! Windows implementation of the platform layer.

pub mod dll_hardening;
pub mod foreground_window;
pub mod webview_visibility;

/// WebView2 controller type, re-exported so the app shell can pass it through without
/// depending on `webview2-com` itself.
pub use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;
