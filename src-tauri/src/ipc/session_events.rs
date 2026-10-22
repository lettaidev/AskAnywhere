//! Events to the popup about the open session. Each carries the session id (and the run),
//! so the popup drops events of a closed session or an older request. Sent to the popup
//! only: they carry user and AI text.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime};

use crate::popup_window::POPUP_LABEL;
use crate::session_view::{ErrorView, SessionError};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Chunk<'a> {
    session_id: u64,
    run: u64,
    text: &'a str,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Done {
    session_id: u64,
    run: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Failed {
    session_id: u64,
    run: u64,
    error: ErrorView,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ApplyNotice {
    session_id: u64,
    /// `copiedInstead`, `copyFailed`, or a paste outcome that left everything unchanged.
    outcome: &'static str,
}

pub fn chunk<R: Runtime>(app: &AppHandle<R>, session_id: u64, run: u64, text: &str) {
    emit(
        app,
        "session:chunk",
        Chunk {
            session_id,
            run,
            text,
        },
    );
}

/// The model is reasoning before its answer (shown until the first text).
pub fn thinking<R: Runtime>(app: &AppHandle<R>, session_id: u64, run: u64) {
    emit(app, "session:thinking", Done { session_id, run });
}

pub fn done<R: Runtime>(app: &AppHandle<R>, session_id: u64, run: u64) {
    emit(app, "session:done", Done { session_id, run });
}

pub fn failed<R: Runtime>(app: &AppHandle<R>, session_id: u64, run: u64, error: &SessionError) {
    let error = ErrorView::from(error);
    emit(
        app,
        "session:error",
        Failed {
            session_id,
            run,
            error,
        },
    );
}

pub fn apply_notice<R: Runtime>(app: &AppHandle<R>, session_id: u64, outcome: &'static str) {
    emit(
        app,
        "session:apply-notice",
        ApplyNotice {
            session_id,
            outcome,
        },
    );
}

fn emit<R: Runtime>(app: &AppHandle<R>, event: &str, payload: impl Serialize + Clone) {
    if let Err(e) = app.emit_to(POPUP_LABEL, event, payload) {
        tracing::warn!(event, error = %e, "popup event not sent");
    }
}
