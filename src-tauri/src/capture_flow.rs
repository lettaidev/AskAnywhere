//! Hotkey → capture → popup ready.
//!
//! Main thread: remember the target (foreground window), arm the key guard, show the popup
//! without focus near the caret. Worker: capture the selection (UIA / clipboard; usually
//! well under 1 s, ~3.5 s worst case). Main thread again: store the result, focus the popup,
//! disarm the guard, and start the command of a command hotkey.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

use askanywhere_core::app_rules::{self, AppRule};
use askanywhere_core::command_catalog;
use askanywhere_core::settings::{Settings, SettingsStore};
use askanywhere_platform::capture::{CaptureResult, CaptureStrategy, Captured, UnsupportedReason};
use askanywhere_platform::target_window::TargetWindow;
use askanywhere_platform::windows::{capture_key_guard, caret_locator, target_window_info};
use tauri::{AppHandle, Manager, Runtime};

use crate::app_state::AppServices;
use crate::hotkey_manager::{HotkeyManager, WorkToken};
use crate::popup_frame_timing::elapsed_ms;
use crate::session_store::{RunKind, SessionStore};
use crate::session_view::describe;
use crate::{answer_stream, popup_recovery, popup_window};

/// A hotkey opened a session (main thread); `token` is this capture run. `command`: the
/// command of a command hotkey, started once the selection is read.
pub fn start<R: Runtime>(app: &AppHandle<R>, token: WorkToken, command: Option<String>) {
    let hotkey_at = Instant::now();
    if !popup_recovery::ui_ready() {
        // Page still loading (startup) or being recovered after a crash: nothing is read.
        tracing::warn!("hotkey ignored: popup page not ready");
        app.state::<HotkeyManager>().end_work(token);
        app.state::<HotkeyManager>().end_session();
        return;
    }
    let settings = app
        .state::<AppServices>()
        .settings()
        .map(SettingsStore::get)
        .unwrap_or_default();
    let target = target_window_info::foreground_target()
        .filter(|t| t.pid != std::process::id())
        .map(|mut t| {
            // Terminal rules (e.g. WezTerm, Alacritty) also copy with Ctrl+Shift+C and are
            // Copy-only, like windows detected as consoles.
            t.is_terminal = app_rule(&t, &settings).copy_only();
            t
        });
    let rule = target
        .as_ref()
        .map_or(AppRule::UNKNOWN, |t| app_rule(t, &settings));
    let blocked = target.is_some() && rule.blocked;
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
    let pinned = target.as_ref().map_or_else(Vec::new, |t| {
        app_rules::pinned_commands(&t.exe_name, &settings.app_rules)
    });
    app.state::<SessionStore>()
        .begin(seq, target.clone(), rule, pinned);
    let Some(target) = target else {
        let no_target = CaptureResult::Unsupported(UnsupportedReason::NoTarget);
        finish(app, seq, token, no_target.into(), hotkey_at, None);
        return;
    };
    if blocked {
        // Blocked apps (password managers, the user's blocklist): nothing is read, no key
        // is sent, and a command hotkey does nothing either.
        let blocked = CaptureResult::Unsupported(UnsupportedReason::Blocked);
        finish(app, seq, token, blocked.into(), hotkey_at, None);
        return;
    }
    let strategy = if settings.capture_uia_only {
        CaptureStrategy::UiaOnly
    } else {
        rule.capture_strategy
    };

    let worker_app = app.clone();
    let worker_command = command.clone();
    let spawned = std::thread::Builder::new()
        .name("capture".into())
        .spawn(move || {
            let started = Instant::now();
            let state = worker_app.state::<SessionStore>();
            let read = || state.capture(&target, strategy);
            let captured = catch_unwind(AssertUnwindSafe(read))
                .unwrap_or_else(|_| CaptureResult::Empty.into());
            let main_app = worker_app.clone();
            let posted = worker_app.run_on_main_thread(move || {
                askanywhere_platform::ffi_guard!((), {
                    finish(&main_app, seq, token, captured, started, worker_command)
                })
            });
            if let Err(e) = posted {
                tracing::warn!(error = %e, "capture result not delivered");
            }
        });
    if spawned.is_err() {
        finish(
            app,
            seq,
            token,
            CaptureResult::Empty.into(),
            hotkey_at,
            None,
        );
    }
}

/// Shows the popup with only a notice for `reason` (e.g. a blocked app): nothing is read and
/// no key is sent. Ends work run `token`.
pub(crate) fn show_refusal<R: Runtime>(
    app: &AppHandle<R>,
    token: WorkToken,
    hotkey_at: Instant,
    target: Option<TargetWindow>,
    rule: AppRule,
    reason: UnsupportedReason,
) {
    let previous = target.as_ref().map(|t| t.hwnd);
    let Some(seq) = popup_window::show_inactive(app, hotkey_at, previous, None) else {
        app.state::<HotkeyManager>().end_work(token);
        return;
    };
    app.state::<SessionStore>()
        .begin(seq, target, rule, Vec::new());
    let refused = CaptureResult::Unsupported(reason);
    finish(app, seq, token, refused.into(), hotkey_at, None);
}

/// Rule for the app `target` belongs to: the built-in preset with the user's changes.
pub fn app_rule(target: &TargetWindow, settings: &Settings) -> AppRule {
    app_rules::resolve(&target.exe_name, target.is_terminal, &settings.app_rules)
}

/// Capture done (main thread): store it, focus the popup, then let typing through again.
fn finish<R: Runtime>(
    app: &AppHandle<R>,
    seq: u64,
    token: WorkToken,
    captured: Captured,
    started: Instant,
    command: Option<String>,
) {
    let (status, detail) = describe(&captured.result);
    let len = match &captured.result {
        CaptureResult::Selected { text, .. } => text.len(),
        _ => 0,
    };
    let grid_cell = match captured.grid_cell {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unknown",
    };
    let capture_ms = elapsed_ms(started);
    tracing::info!(
        seq,
        status,
        detail,
        len,
        grid_cell,
        capture_ms,
        "selection captured"
    );
    let hotkeys = app.state::<HotkeyManager>();
    if !hotkeys.is_current(token) {
        // Declared stuck meanwhile: a newer run owns the popup and the key guard.
        tracing::warn!(seq, "late capture result dropped");
        return;
    }
    // Activate first: keys typed until then are swallowed instead of reaching the target.
    let services = app.state::<AppServices>();
    let stored =
        app.state::<SessionStore>()
            .store_capture(seq, captured, services.max_input_chars());
    if stored {
        popup_window::activate(app, seq);
    }
    let swallowed = capture_key_guard::disarm();
    if swallowed > 0 {
        tracing::info!(swallowed, "keys typed during capture were dropped");
    }
    hotkeys.end_work(token);
    if let Some(id) = command.filter(|_| stored) {
        run_command(app, seq, &id);
    }
}

/// A command hotkey's command starts streaming at once; Enter is still needed to apply it.
/// A fresh popup starts on the saved popup model (shown in its header), like a pick;
/// none saved: the command's own or the default model.
fn run_command<R: Runtime>(app: &AppHandle<R>, seq: u64, id: &str) {
    let settings = app
        .state::<AppServices>()
        .settings()
        .map(SettingsStore::get)
        .unwrap_or_default();
    let Some(command) = command_catalog::find_enabled(&settings, id) else {
        return;
    };
    let pick = settings.saved_pick();
    if let Err(code) = answer_stream::start(app, seq, RunKind::Command(command), pick) {
        // e.g. nothing selected: the popup stays ready for a prompt.
        tracing::info!(seq, code, "command hotkey: command not started");
    }
}
