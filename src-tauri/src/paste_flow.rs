//! Replace / Insert below: paste the result into the target app.
//!
//! Main thread (command): claim the session, hand the work to a worker. Worker: target
//! identity + clipboard snapshot while the popup is still visible (on failure the popup stays
//! and shows why), then hide the popup on the main thread (which hands the foreground back to
//! the target) and paste.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use askanywhere_platform::paste::{NewlineKey, PasteMode, PasteOutcome, PastePayload};
use askanywhere_platform::target_window::TargetWindow;
use askanywhere_platform::windows::clipboard_paste;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::capture_session::CaptureState;
use crate::dummy_transform;
use crate::hotkey_manager::HotkeyManager;
use crate::popup_frame_timing::elapsed_ms;
use crate::popup_window::{self, POPUP_LABEL};

const HIDE_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ApplyMode {
    Replace,
    InsertBelow,
}

/// Payload of the `popup-apply-failed` event.
#[derive(Clone, Serialize)]
struct ApplyFailed {
    seq: u64,
    outcome: &'static str,
}

/// Starts pasting the current result (main thread). Errors are shown by the popup.
pub fn apply<R: Runtime>(app: &AppHandle<R>, mode: ApplyMode) -> Result<(), String> {
    let Some((seq, target, text)) = app.state::<CaptureState>().selection() else {
        return Err("nothing to paste".into());
    };
    if target.is_terminal {
        return Err("terminals are Copy-only".into());
    }
    let Some(token) = app.state::<HotkeyManager>().begin_work() else {
        return Err("busy".into());
    };
    let mode = match mode {
        ApplyMode::Replace => PasteMode::Replace,
        ApplyMode::InsertBelow => PasteMode::InsertBelow {
            newline: newline_key(&target.exe_name),
        },
    };
    let payload = dummy_transform::transform(&text);
    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("paste".into())
        .spawn(move || {
            let run = || run(&worker_app, seq, &target, &payload, mode);
            if catch_unwind(AssertUnwindSafe(run)).is_err() {
                tracing::error!("paste worker panicked");
            }
            worker_app.state::<HotkeyManager>().end_work(token);
        });
    if spawned.is_err() {
        app.state::<HotkeyManager>().end_work(token);
        return Err("paste could not start".into());
    }
    Ok(())
}

fn run<R: Runtime>(
    app: &AppHandle<R>,
    seq: u64,
    target: &TargetWindow,
    payload: &PastePayload,
    mode: PasteMode,
) {
    let started = Instant::now();
    let snapshot = match clipboard_paste::prepare(target) {
        Ok(snapshot) => snapshot,
        Err(outcome) => {
            tracing::info!(seq, outcome = outcome_name(outcome), "paste not started");
            let failed = ApplyFailed {
                seq,
                outcome: outcome_name(outcome),
            };
            if let Err(e) = app.emit_to(POPUP_LABEL, "popup-apply-failed", failed) {
                tracing::warn!(error = %e, "popup-apply-failed emit failed");
            }
            return;
        }
    };
    match hide_popup(app, seq) {
        Some(true) => {}
        Some(false) => {
            tracing::info!(seq, "popup closed before paste started; paste cancelled");
            return;
        }
        None => {
            tracing::warn!(seq, "popup did not hide in time; paste cancelled");
            return;
        }
    }
    let outcome = clipboard_paste::paste(target, payload, mode, &snapshot);
    let insert_below = matches!(mode, PasteMode::InsertBelow { .. });
    let paste_ms = elapsed_ms(started);
    let outcome = outcome_name(outcome);
    tracing::info!(seq, outcome, insert_below, paste_ms, "paste finished");
}

/// Hides popup session `seq` on the main thread and waits for it. `Some(false)` if the
/// user closed it meanwhile (Esc, hotkey, close button): the paste must not run then.
/// `None` if the main thread did not answer in time.
fn hide_popup<R: Runtime>(app: &AppHandle<R>, seq: u64) -> Option<bool> {
    let (done_tx, done_rx) = mpsc::channel();
    let main_app = app.clone();
    let posted = app.run_on_main_thread(move || {
        let hidden = askanywhere_platform::ffi_guard!(false, {
            let open = main_app.state::<CaptureState>().current_seq() == Some(seq);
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

/// Key that starts a new line: Enter commits the cell in Excel and sends the message in
/// chat apps.
fn newline_key(exe: &str) -> NewlineKey {
    const CHAT_APPS: [&str; 2] = ["Zalo.exe", "Telegram.exe"];
    if exe.eq_ignore_ascii_case("EXCEL.EXE") {
        NewlineKey::AltEnter
    } else if CHAT_APPS.iter().any(|app| app.eq_ignore_ascii_case(exe)) {
        NewlineKey::ShiftEnter
    } else {
        NewlineKey::Enter
    }
}

fn outcome_name(outcome: PasteOutcome) -> &'static str {
    match outcome {
        PasteOutcome::Pasted => "pasted",
        PasteOutcome::TargetChanged => "targetChanged",
        PasteOutcome::TargetUnavailable => "targetUnavailable",
        PasteOutcome::ClipboardBusy => "clipboardBusy",
        PasteOutcome::RefusedUnsafe => "refusedUnsafe",
    }
}

#[cfg(test)]
mod tests {
    use askanywhere_platform::paste::NewlineKey;

    use super::newline_key;

    #[test]
    fn newline_key_avoids_send_and_commit_keys() {
        assert_eq!(newline_key("excel.exe"), NewlineKey::AltEnter);
        assert_eq!(newline_key("ZALO.EXE"), NewlineKey::ShiftEnter);
        assert_eq!(newline_key("Telegram.exe"), NewlineKey::ShiftEnter);
        assert_eq!(newline_key("WINWORD.EXE"), NewlineKey::Enter);
    }
}
