//! Quit (tray): no new work starts, the popup closes, and a running capture or paste — its
//! clipboard restore included — gets up to [`WAIT`] to finish before the process exits, so
//! quitting never leaves the user's clipboard holding our paste.

use std::time::{Duration, Instant};

use askanywhere_core::session_state_table::SessionEvent;
use tauri::{AppHandle, Manager, Runtime};

use crate::hotkey_manager::HotkeyManager;
use crate::popup_window;
use crate::session_store::SessionStore;

const WAIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(50);

/// Starts quitting (returns at once; safe on the main thread).
pub fn quit<R: Runtime>(app: &AppHandle<R>) {
    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("quit".into())
        .spawn(move || quit_when_idle(&worker_app));
    if spawned.is_err() {
        app.exit(0);
    }
}

fn quit_when_idle<R: Runtime>(app: &AppHandle<R>) {
    tracing::info!("quit requested");
    if !stop_work(app) {
        tracing::warn!("capture or paste still running; quitting anyway");
    }
    app.exit(0);
}

/// Pauses the hotkeys (they stay paused), closes the popup and waits up to [`WAIT`] for a
/// running capture or paste; true once nothing runs. Quit and update install use it. Call
/// from a worker thread.
pub fn stop_work<R: Runtime>(app: &AppHandle<R>) -> bool {
    let hotkeys = app.state::<HotkeyManager>();
    // Registration waits for the main thread, which is free here (worker).
    hotkeys.set_paused(app, true);
    let main = app.clone();
    let closed = app.run_on_main_thread(move || {
        askanywhere_platform::ffi_guard!((), {
            if let Some(id) = main.state::<SessionStore>().current_id() {
                popup_window::close_session(&main, id, SessionEvent::Close);
            }
        })
    });
    if let Err(e) = closed {
        tracing::warn!(error = %e, "popup not closed before quitting");
    }
    let deadline = Instant::now() + WAIT;
    while hotkeys.is_busy() && Instant::now() < deadline {
        std::thread::sleep(POLL);
    }
    !hotkeys.is_busy()
}
