//! Hotkey → capture → popup ready.
//!
//! Main thread: remember the target (foreground window), arm the key guard, show the popup
//! without focus near the caret. Worker: capture the selection (UIA / clipboard; usually
//! well under 1 s, ~3.5 s worst case). Main thread again: store the result, focus the popup,
//! disarm the guard.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use askanywhere_core::app_rules::{self, AppRule};
use askanywhere_platform::capture::{CaptureResult, UnsupportedReason};
use askanywhere_platform::target_window::TargetWindow;
use askanywhere_platform::windows::{capture_key_guard, caret_locator, target_window_info};
use tauri::{AppHandle, Manager, Runtime};

use crate::app_state::AppServices;
use crate::hotkey_manager::{HotkeyManager, WorkToken};
use crate::popup_frame_timing::elapsed_ms;
use crate::session_store::SessionStore;
use crate::session_view::describe;
use crate::{popup_recovery, popup_window};

/// Main hotkey opened a session (main thread); `token` is this capture run.
pub fn start<R: Runtime>(app: &AppHandle<R>, token: WorkToken) {
    let hotkey_at = Instant::now();
    if !popup_recovery::ui_ready() {
        // Page still loading (startup) or being recovered after a crash: nothing is read.
        tracing::warn!("hotkey ignored: popup page not ready");
        app.state::<HotkeyManager>().end_work(token);
        app.state::<HotkeyManager>().end_session();
        return;
    }
    let target = target_window_info::foreground_target()
        .filter(|t| t.pid != std::process::id())
        .map(|mut t| {
            // Terminal rules (e.g. WezTerm, Alacritty) also copy with Ctrl+Shift+C and are
            // Copy-only, like windows detected as consoles.
            t.is_terminal = app_rule(&t).copy_only();
            t
        });
    let blocked = target.as_ref().is_some_and(|t| app_rule(t).blocked);
    let guarded = target.is_some() && !blocked && capture_key_guard::arm();
    let anchor = target.as_ref().and_then(caret_locator::caret_anchor);
    let previous = target.as_ref().map(|t| t.hwnd);
    let Some(seq) = popup_window::show_inactive(app, hotkey_at, previous, anchor) else {
        if guarded {
            capture_key_guard::disarm();
        }
        app.state::<HotkeyManager>().end_work(token);
        return;
    };
    let rule = target.as_ref().map_or(AppRule::UNKNOWN, app_rule);
    app.state::<SessionStore>().begin(seq, target.clone(), rule);
    let Some(target) = target else {
        let no_target = CaptureResult::Unsupported(UnsupportedReason::NoTarget);
        finish(app, seq, token, no_target, hotkey_at);
        return;
    };
    if blocked {
        // Password managers: nothing is read, no key is sent.
        let blocked = CaptureResult::Unsupported(UnsupportedReason::Blocked);
        finish(app, seq, token, blocked, hotkey_at);
        return;
    }

    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("capture".into())
        .spawn(move || {
            let started = Instant::now();
            let state = worker_app.state::<SessionStore>();
            let strategy = app_rule(&target).capture_strategy;
            let result = catch_unwind(AssertUnwindSafe(|| state.capture(&target, strategy)))
                .unwrap_or(CaptureResult::Empty);
            let main_app = worker_app.clone();
            let posted = worker_app.run_on_main_thread(move || {
                askanywhere_platform::ffi_guard!((), {
                    finish(&main_app, seq, token, result, started)
                })
            });
            if let Err(e) = posted {
                tracing::warn!(error = %e, "capture result not delivered");
            }
        });
    if spawned.is_err() {
        finish(app, seq, token, CaptureResult::Empty, hotkey_at);
    }
}

/// Built-in rule for the app `target` belongs to.
pub fn app_rule(target: &TargetWindow) -> AppRule {
    app_rules::resolve(&target.exe_name, target.is_terminal)
}

/// Capture done (main thread): store it, focus the popup, then let typing through again.
fn finish<R: Runtime>(
    app: &AppHandle<R>,
    seq: u64,
    token: WorkToken,
    result: CaptureResult,
    started: Instant,
) {
    let (status, detail) = describe(&result);
    let len = match &result {
        CaptureResult::Selected { text, .. } => text.len(),
        _ => 0,
    };
    let capture_ms = elapsed_ms(started);
    tracing::info!(seq, status, detail, len, capture_ms, "selection captured");
    let hotkeys = app.state::<HotkeyManager>();
    if !hotkeys.is_current(token) {
        // Declared stuck meanwhile: a newer run owns the popup and the key guard.
        tracing::warn!(seq, "late capture result dropped");
        return;
    }
    // Activate first: keys typed until then are swallowed instead of reaching the target.
    let max_chars = app.state::<AppServices>().max_input_chars();
    if app
        .state::<SessionStore>()
        .store_capture(seq, result, max_chars)
    {
        popup_window::activate(app, seq);
    }
    let swallowed = capture_key_guard::disarm();
    if swallowed > 0 {
        tracing::info!(swallowed, "keys typed during capture were dropped");
    }
    hotkeys.end_work(token);
}
