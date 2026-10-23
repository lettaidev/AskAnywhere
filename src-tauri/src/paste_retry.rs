//! A paste that could not run after the popup hid (the answer did not reach the target: focus
//! moved, clipboard busy, only Insert below's line break went in, …) must not lose the answer. The popup comes back with it and says what
//! happened, unless the user opened a new popup meanwhile.

use std::time::Instant;

use askanywhere_platform::target_window::TargetWindow;
use tauri::{AppHandle, Manager, Runtime};

use crate::hotkey_manager::HotkeyManager;
use crate::ipc::session_events;
use crate::session_store::{SessionResult, SessionStore};
use crate::{popup_recovery, popup_window};

/// Shows `result` again in a fresh popup session (posted to the main thread).
pub fn show_again<R: Runtime>(
    app: &AppHandle<R>,
    target: TargetWindow,
    result: SessionResult,
    outcome: &'static str,
) {
    let main_app = app.clone();
    let posted = app.run_on_main_thread(move || {
        askanywhere_platform::ffi_guard!((), { show(&main_app, target, result, outcome) })
    });
    if let Err(e) = posted {
        tracing::warn!(error = %e, "failed paste result not shown again");
    }
}

fn show<R: Runtime>(
    app: &AppHandle<R>,
    target: TargetWindow,
    result: SessionResult,
    outcome: &'static str,
) {
    if !popup_recovery::ui_ready() || !app.state::<HotkeyManager>().reopen() {
        tracing::info!("popup busy; failed paste result not shown again");
        return;
    }
    let previous = Some(target.hwnd);
    let Some(id) = popup_window::show_inactive(app, Instant::now(), previous, None) else {
        return;
    };
    app.state::<SessionStore>()
        .restore_result(id, Some(target), result);
    popup_window::activate(app, id);
    session_events::apply_notice(app, id, outcome);
    tracing::info!(
        session = id,
        outcome,
        "result shown again after failed paste"
    );
}
