//! Replace / Insert below / Copy of the session's answer.
//!
//! Main thread (command): claim the answer (session → applying) and the busy token, hand the
//! work to a worker. Worker, paste: target identity + clipboard snapshot while the popup is
//! still visible (on failure the popup returns to the result and says why), then hide the
//! popup on the main thread (handing the foreground back to the target) and paste; if the
//! answer did not reach the target after all, the popup comes back with it (`paste_retry`). Copy:
//! write the clipboard, then hide (or stay with a notice if Replace was downgraded).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use askanywhere_platform::paste::{PasteMode, PasteOutcome, PastePayload};
use askanywhere_platform::target_window::TargetWindow;
use askanywhere_platform::windows::clipboard_paste;
use tauri::{AppHandle, Manager, Runtime};

use crate::hotkey_manager::HotkeyManager;
use crate::ipc::session_events;
use crate::popup_frame_timing::elapsed_ms;
use crate::session_store::{ApplyAction, ApplyKind, ApplyPlan, SessionResult, SessionStore};
use crate::{onboarding_window, paste_retry, popup_window};

const HIDE_WAIT: Duration = Duration::from_secs(2);

/// Starts applying session `id`'s answer (main thread). Errors are shown by the popup.
pub fn apply<R: Runtime>(
    app: &AppHandle<R>,
    id: u64,
    action: ApplyAction,
) -> Result<(), &'static str> {
    let store = app.state::<SessionStore>();
    let Some(token) = app.state::<HotkeyManager>().begin_work() else {
        return Err("busy");
    };
    let plan = match store.begin_apply(id, action) {
        Ok(plan) => plan,
        Err(e) => {
            app.state::<HotkeyManager>().end_work(token);
            return Err(e);
        }
    };
    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("paste".into())
        .spawn(move || {
            let run = || run(&worker_app, id, plan);
            if catch_unwind(AssertUnwindSafe(run)).is_err() {
                tracing::error!("paste worker panicked");
                worker_app.state::<SessionStore>().apply_refused(id);
            }
            worker_app.state::<HotkeyManager>().end_work(token);
        });
    if spawned.is_err() {
        store.apply_refused(id);
        app.state::<HotkeyManager>().end_work(token);
        return Err("pasteNotStarted");
    }
    Ok(())
}

fn run<R: Runtime>(app: &AppHandle<R>, id: u64, plan: ApplyPlan) {
    match (plan.kind, plan.target) {
        (ApplyKind::Paste(mode), Some(target)) => {
            let payload = PastePayload {
                plain: plan.text,
                html: plan.html,
            };
            paste(app, id, target, payload, mode, plan.result)
        }
        (ApplyKind::Paste(_), None) => refused(app, id, "targetUnavailable"),
        (ApplyKind::Copy, _) => {
            if !clipboard_paste::copy(&plan.text) {
                refused(app, id, "copyFailed");
            } else if plan.downgraded {
                tracing::info!(session = id, "replace downgraded to copy");
                refused(app, id, "copiedInstead");
            } else {
                tracing::info!(session = id, "answer copied");
                onboarding_window::try_it_done(app);
                hide_popup(app, id);
            }
        }
    }
}

fn paste<R: Runtime>(
    app: &AppHandle<R>,
    id: u64,
    target: TargetWindow,
    payload: PastePayload,
    mode: PasteMode,
    result: SessionResult,
) {
    let started = Instant::now();
    let snapshot = match clipboard_paste::prepare(&target) {
        Ok(snapshot) => snapshot,
        Err(outcome) => {
            tracing::info!(
                session = id,
                outcome = outcome_name(outcome),
                "paste not started"
            );
            return refused(app, id, outcome_name(outcome));
        }
    };
    match hide_popup(app, id) {
        Some(true) => {}
        Some(false) => {
            tracing::info!(
                session = id,
                "popup closed before paste started; paste cancelled"
            );
            return;
        }
        None => {
            tracing::warn!(session = id, "popup did not hide in time; paste cancelled");
            return;
        }
    }
    let pasted = clipboard_paste::paste(&target, &payload, mode, &snapshot);
    let outcome = outcome_name(pasted);
    let insert_below = matches!(mode, PasteMode::InsertBelow { .. });
    let rich = payload.html.is_some();
    let paste_ms = elapsed_ms(started);
    tracing::info!(
        session = id,
        outcome,
        insert_below,
        rich,
        paste_ms,
        "paste finished"
    );
    if pasted.offer_again() {
        paste_retry::show_again(app, target, result, outcome);
    } else if matches!(pasted, PasteOutcome::Pasted) {
        onboarding_window::try_it_done(app);
    }
}

/// Nothing changed: back to the result, with a notice.
fn refused<R: Runtime>(app: &AppHandle<R>, id: u64, outcome: &'static str) {
    app.state::<SessionStore>().apply_refused(id);
    session_events::apply_notice(app, id, outcome);
}

/// Hides session `id`'s popup on the main thread and waits for it. `Some(false)` if the
/// session is gone meanwhile (the paste must not run then); `None` if the main thread did
/// not answer in time.
fn hide_popup<R: Runtime>(app: &AppHandle<R>, id: u64) -> Option<bool> {
    let (done_tx, done_rx) = mpsc::channel();
    let main_app = app.clone();
    let posted = app.run_on_main_thread(move || {
        let hidden = askanywhere_platform::ffi_guard!(false, {
            let open = main_app.state::<SessionStore>().current_id() == Some(id);
            if open {
                popup_window::hide(&main_app);
            }
            open
        });
        let _ = done_tx.send(hidden);
    });
    posted.ok()?;
    done_rx.recv_timeout(HIDE_WAIT).ok()
}

fn outcome_name(outcome: PasteOutcome) -> &'static str {
    match outcome {
        PasteOutcome::Pasted => "pasted",
        PasteOutcome::TargetChanged => "targetChanged",
        PasteOutcome::FocusMovedAfterSend => "focusMovedAfterSend",
        PasteOutcome::LineBreakOnly => "lineBreakOnly",
        PasteOutcome::TargetUnavailable => "targetUnavailable",
        PasteOutcome::ClipboardBusy => "clipboardBusy",
        PasteOutcome::RefusedUnsafe => "refusedUnsafe",
    }
}
