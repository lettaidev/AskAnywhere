//! Decides how a selection is captured: safety checks, then UI Automation (unless the app
//! is skip-listed), then the clipboard. Per-app knowledge lives in `builtin_skip_lists`,
//! never in the clipboard code.

use crate::capture::{CaptureMethod, CaptureResult, CaptureStrategy, UnsupportedReason};
use crate::target_window::TargetWindow;
use crate::windows::builtin_skip_lists::{is_blocked, skips_uia};
use crate::windows::clipboard_capture;
use crate::windows::uia_capture::UiaSelection;
use crate::windows::uia_worker_pool::UiaWorkerPool;

#[derive(Default)]
pub struct CaptureOrchestrator {
    uia: UiaWorkerPool,
}

impl CaptureOrchestrator {
    /// Starts the UI Automation worker in the background, so the first capture does not
    /// pay for creating it.
    pub fn warm_up(&self) {
        self.uia.warm_up();
    }

    /// Captures the selection in `target`. Blocks for up to ~3.5 s in the worst case (UIA
    /// deadline + clipboard waits), usually far less; never call it on the UI thread.
    pub fn capture(&self, target: &TargetWindow, strategy: CaptureStrategy) -> CaptureResult {
        let unsupported = CaptureResult::Unsupported;
        if is_blocked(&target.exe_name) {
            return unsupported(UnsupportedReason::Blocked);
        }
        if target.elevated {
            return unsupported(UnsupportedReason::Elevated);
        }
        if target.password_edit {
            return unsupported(UnsupportedReason::PasswordField);
        }

        let try_uia = matches!(strategy, CaptureStrategy::Auto | CaptureStrategy::UiaOnly)
            && !skips_uia(&target.exe_name);
        if try_uia {
            match self.uia.read_selection(target) {
                Some(UiaSelection::Selected(text)) => {
                    return CaptureResult::Selected {
                        text,
                        method: CaptureMethod::Uia,
                    };
                }
                Some(UiaSelection::PasswordField) => {
                    return unsupported(UnsupportedReason::PasswordField);
                }
                Some(UiaSelection::Empty | UiaSelection::NotAvailable) | None => {}
            }
        }
        // Terminals copy with Ctrl+Shift+C: Ctrl+C there would interrupt the running program.
        let ctrl_shift = target.is_terminal || strategy == CaptureStrategy::ClipboardCtrlShiftC;
        match strategy {
            CaptureStrategy::UiaOnly => CaptureResult::Empty,
            _ => clipboard_capture::capture(target, ctrl_shift),
        }
    }
}
