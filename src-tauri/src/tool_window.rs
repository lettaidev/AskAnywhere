//! Windows opened on demand (settings, history, onboarding): created when opened, destroyed
//! when closed (no idle cost), each with its own capability file. Opening one that exists
//! brings it to the front.

use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use askanywhere_platform::windows::webview_visibility;

pub struct ToolWindow {
    pub label: &'static str,
    /// Page in the UI bundle, e.g. `settings.html`.
    pub page: &'static str,
    pub size: (f64, f64),
    pub min_size: (f64, f64),
}

/// Shows `spec`'s window, creating it at `page#fragment` if needed. `None` if it could not be
/// created. Never call on the main thread (sync commands, window or tray events): building a
/// webview there deadlocks on Windows.
pub fn open<R: Runtime>(
    app: &AppHandle<R>,
    spec: &ToolWindow,
    fragment: Option<&str>,
) -> Option<WebviewWindow<R>> {
    if let Some(window) = app.get_webview_window(spec.label) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Some(window);
    }
    let page = match fragment {
        Some(fragment) => format!("{}#{fragment}", spec.page),
        None => spec.page.to_owned(),
    };
    let built = WebviewWindowBuilder::new(app, spec.label, WebviewUrl::App(page.into()))
        .title("AskAnywhere")
        .inner_size(spec.size.0, spec.size.1)
        .min_inner_size(spec.min_size.0, spec.min_size.1)
        .center()
        .build();
    match built {
        Ok(window) => {
            disable_browser_shortcuts(&window);
            let _ = window.set_focus();
            tracing::info!(window = spec.label, "window opened");
            Some(window)
        }
        Err(e) => {
            tracing::warn!(window = spec.label, error = %e, "window not created");
            None
        }
    }
}

/// Browser shortcuts (reload, print, find, zoom) off, as in the popup.
pub fn disable_browser_shortcuts<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.with_webview(|webview| {
        askanywhere_platform::ffi_guard!((), {
            if let Err(e) = webview_visibility::disable_browser_shortcuts(&webview.controller()) {
                tracing::warn!(error = %e, "browser shortcuts still on");
            }
        })
    });
}

/// Runs `open_fn` off the main thread (tray and window events arrive on it).
pub fn spawn_open<R: Runtime>(app: &AppHandle<R>, open_fn: fn(&AppHandle<R>)) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { open_fn(&app) });
}
