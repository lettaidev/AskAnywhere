//! Popup webview crash recovery. A dead page (renderer exited or hung) is reloaded; a lost
//! WebView2 browser process means a new popup window, built from the config once the old
//! one is destroyed. Captures are refused until the page has loaded again (`mark_ready`),
//! so the hotkey never opens a blank popup.

use std::sync::atomic::{AtomicBool, Ordering};

use askanywhere_platform::windows::webview_process_watch;
use tauri::{AppHandle, Manager, Runtime, WebviewWindowBuilder};

use crate::popup_window::{self, POPUP_LABEL};

/// The popup page is loaded and answering IPC.
static UI_READY: AtomicBool = AtomicBool::new(false);
/// The old popup window was destroyed for a rebuild; build the new one on `Destroyed`.
static REBUILD_PENDING: AtomicBool = AtomicBool::new(false);
/// The replacement popup is being built: the app has no window meanwhile.
static REBUILDING: AtomicBool = AtomicBool::new(false);

pub fn ui_ready() -> bool {
    UI_READY.load(Ordering::Acquire)
}

/// A popup rebuild is running: the app must not exit for having no window.
pub fn rebuilding() -> bool {
    REBUILDING.load(Ordering::Acquire)
}

/// The popup page finished loading (startup, reload or rebuild).
pub fn mark_ready() {
    if !UI_READY.swap(true, Ordering::AcqRel) {
        tracing::info!("popup page loaded");
    }
}

/// Watches the popup webview's processes (at startup and after each rebuild).
pub fn watch<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(POPUP_LABEL) else {
        return;
    };
    let watcher_app = app.clone();
    let result = window.with_webview(move |webview| {
        askanywhere_platform::ffi_guard!((), {
            let app = watcher_app.clone();
            let on_dead = move |browser_gone: bool| {
                UI_READY.store(false, Ordering::Release);
                let main_app = app.clone();
                // Leave the WebView2 event first; recover from the main loop.
                let posted = app.run_on_main_thread(move || {
                    askanywhere_platform::ffi_guard!((), { recover(&main_app, browser_gone) })
                });
                if let Err(e) = posted {
                    tracing::error!(error = %e, "popup recovery not scheduled");
                }
            };
            let controller = webview.controller();
            if let Err(e) = webview_process_watch::watch_process_failures(&controller, on_dead) {
                tracing::warn!(error = %e, "popup crash watch unavailable");
            }
        })
    });
    if let Err(e) = result {
        tracing::warn!(error = %e, "popup crash watch not installed");
    }
}

fn recover<R: Runtime>(app: &AppHandle<R>, browser_gone: bool) {
    // Ends the session (cancels its request) and gives the foreground back.
    popup_window::hide(app);
    let Some(window) = app.get_webview_window(POPUP_LABEL) else {
        return;
    };
    if !browser_gone {
        tracing::warn!("popup page reloading after renderer failure");
        if let Err(e) = window.reload() {
            tracing::error!(error = %e, "popup reload failed");
        }
        return;
    }
    tracing::warn!("popup window rebuilding after WebView2 browser failure");
    REBUILD_PENDING.store(true, Ordering::Release);
    if let Err(e) = window.destroy() {
        REBUILD_PENDING.store(false, Ordering::Release);
        tracing::error!(error = %e, "dead popup window not destroyed");
    }
}

/// The popup window was destroyed: build the replacement if a rebuild is pending. This runs
/// in a window event on the main thread, where building a webview deadlocks on Windows, so
/// the build runs on a worker.
pub fn on_destroyed<R: Runtime>(app: &AppHandle<R>) {
    if !REBUILD_PENDING.swap(false, Ordering::AcqRel) {
        return;
    }
    // Set before this window event returns: Tauri asks to exit right after it (no window).
    REBUILDING.store(true, Ordering::Release);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        rebuild(&app);
        REBUILDING.store(false, Ordering::Release);
    });
}

fn rebuild<R: Runtime>(app: &AppHandle<R>) {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == POPUP_LABEL)
        .cloned();
    let Some(config) = config else {
        tracing::error!("popup window config missing; popup not rebuilt");
        return;
    };
    if let Err(e) = WebviewWindowBuilder::from_config(app, &config).and_then(|b| b.build()) {
        tracing::error!(error = %e, "popup window not rebuilt");
        return;
    }
    // Frame and webview setup touch the window: back on the main thread that owns it.
    let main_app = app.clone();
    let posted = app.run_on_main_thread(move || {
        askanywhere_platform::ffi_guard!((), {
            popup_window::init(&main_app);
            watch(&main_app);
            tracing::info!("popup window rebuilt");
        })
    });
    if let Err(e) = posted {
        tracing::error!(error = %e, "rebuilt popup window not set up");
    }
}
