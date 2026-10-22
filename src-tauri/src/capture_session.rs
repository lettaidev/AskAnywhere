//! State of the open popup session: the target app, the captured selection and what the
//! popup shows. Kept only while the popup is open (`clear` runs on every hide).

use askanywhere_core::SensitiveText;
use askanywhere_platform::capture::{
    CaptureMethod, CaptureResult, CaptureStrategy, UnsupportedReason,
};
use askanywhere_platform::target_window::TargetWindow;
use askanywhere_platform::windows::capture_orchestrator::CaptureOrchestrator;
use parking_lot::Mutex;
use serde::Serialize;

use crate::dummy_transform;

#[derive(Default)]
pub struct CaptureState {
    orchestrator: CaptureOrchestrator,
    session: Mutex<Option<CaptureSession>>,
}

struct CaptureSession {
    seq: u64,
    target: Option<TargetWindow>,
    /// `None` while the capture runs.
    result: Option<CaptureResult>,
}

/// What the popup shows (returned by the `popup_capture_state` command).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureView {
    seq: u64,
    /// `none`, `capturing`, `selected`, `empty` or `unsupported`.
    status: &'static str,
    /// Capture method (`uia`/`clipboard`) or unsupported reason.
    detail: Option<&'static str>,
    selection: Option<String>,
    result: Option<String>,
    /// Replace / Insert below allowed (not in terminals, where results are Copy-only).
    paste_allowed: bool,
}

impl CaptureState {
    /// Prepares capture helpers in the background (UI Automation client).
    pub fn warm_up(&self) {
        self.orchestrator.warm_up();
    }

    /// Captures the selection in `target`; blocks, so only call it from a worker thread.
    pub fn capture(&self, target: &TargetWindow) -> CaptureResult {
        self.orchestrator.capture(target, CaptureStrategy::Auto)
    }

    /// A new popup session `seq` starts capturing from `target`.
    pub fn begin(&self, seq: u64, target: Option<TargetWindow>) {
        *self.session.lock() = Some(CaptureSession {
            seq,
            target,
            result: None,
        });
    }

    /// Stores the capture result of session `seq`. False if that session is gone.
    pub fn store_result(&self, seq: u64, result: CaptureResult) -> bool {
        match self.session.lock().as_mut() {
            Some(session) if session.seq == seq => {
                session.result = Some(result);
                true
            }
            _ => false,
        }
    }

    pub fn clear(&self) {
        *self.session.lock() = None;
    }

    /// Show sequence of the open session, if any.
    pub fn current_seq(&self) -> Option<u64> {
        self.session.lock().as_ref().map(|s| s.seq)
    }

    /// Show sequence, target and selected text, if the current session captured one.
    pub fn selection(&self) -> Option<(u64, TargetWindow, SensitiveText)> {
        let session = self.session.lock();
        let session = session.as_ref()?;
        match (&session.target, &session.result) {
            (Some(target), Some(CaptureResult::Selected { text, .. })) => {
                Some((session.seq, target.clone(), text.clone()))
            }
            _ => None,
        }
    }

    pub fn view(&self) -> CaptureView {
        let session = self.session.lock();
        let Some(session) = session.as_ref() else {
            return CaptureView {
                seq: 0,
                status: "none",
                detail: None,
                selection: None,
                result: None,
                paste_allowed: false,
            };
        };
        let (status, detail) = session
            .result
            .as_ref()
            .map_or(("capturing", None), describe);
        let text = match &session.result {
            Some(CaptureResult::Selected { text, .. }) => Some(text),
            _ => None,
        };
        CaptureView {
            seq: session.seq,
            status,
            detail,
            selection: text.map(|t| t.expose().to_owned()),
            result: text.map(|t| dummy_transform::transform(t).plain.into_exposed()),
            paste_allowed: session.target.as_ref().is_some_and(|t| !t.is_terminal),
        }
    }
}

/// Status and detail names shared by the view and the log (no user text).
pub fn describe(result: &CaptureResult) -> (&'static str, Option<&'static str>) {
    match result {
        CaptureResult::Selected { method, .. } => (
            "selected",
            Some(match method {
                CaptureMethod::Uia => "uia",
                CaptureMethod::Clipboard => "clipboard",
            }),
        ),
        CaptureResult::Empty => ("empty", None),
        CaptureResult::Unsupported(reason) => (
            "unsupported",
            Some(match reason {
                UnsupportedReason::NoTarget => "noTarget",
                UnsupportedReason::Blocked => "blocked",
                UnsupportedReason::Elevated => "elevated",
                UnsupportedReason::PasswordField => "passwordField",
                UnsupportedReason::ClipboardUnsafe => "clipboardUnsafe",
            }),
        ),
    }
}
