//! The settings window: created when opened, destroyed when closed (no idle cost). Tabs
//! General / AI / Commands / Advanced. Its own capability file grants it the provider,
//! preference, hotkey, command-list and export/import commands; it never sees session text.

use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

use askanywhere_platform::windows::webview_visibility;

pub const SETTINGS_LABEL: &str = "settings";

/// Shows the settings window, creating it if needed. Never call on the main thread (sync
/// commands, window events): building a webview there deadlocks on Windows.
pub fn open<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let built =
        WebviewWindowBuilder::new(app, SETTINGS_LABEL, WebviewUrl::App("settings.html".into()))
            .title("AskAnywhere")
            .inner_size(640.0, 680.0)
            .min_inner_size(480.0, 480.0)
            .center()
            .build();
    match built {
        Ok(window) => {
            // Browser shortcuts (reload, print, find, zoom) off, as in the popup.
            let _ = window.with_webview(|webview| {
                askanywhere_platform::ffi_guard!((), {
                    if let Err(e) =
                        webview_visibility::disable_browser_shortcuts(&webview.controller())
                    {
                        tracing::warn!(error = %e, "settings browser shortcuts still on");
                    }
                })
            });
            let _ = window.set_focus();
            tracing::info!("settings window opened");
        }
        Err(e) => tracing::warn!(error = %e, "settings window not created"),
    }
}
