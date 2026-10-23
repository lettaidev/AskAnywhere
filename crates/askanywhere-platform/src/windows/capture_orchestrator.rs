//! Decides how a selection is captured: safety checks, then UI Automation (unless the app's
//! rule says clipboard only), then the clipboard if the user allows it. Per-app knowledge
//! comes in as the `CaptureStrategy` from the app rules, never from the clipboard code.

use crate::capture::{CaptureMethod, CaptureResult, CaptureStrategy, Captured, UnsupportedReason};
use crate::target_window::TargetWindow;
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

    /// Captures the selection in `target`. `clipboard_allowed: false` stops before Ctrl+C
    /// (the user has not agreed to clipboard history keeping the copy). Blocks for up to
    /// ~3.5 s in the worst case (UIA deadline + clipboard waits), usually far less; never call
    /// it on the UI thread.
    pub fn capture(
        &self,
        target: &TargetWindow,
        strategy: CaptureStrategy,
        clipboard_allowed: bool,
    ) -> Captured {
        let mut grid_cell = None;
        let result = self.read(target, strategy, clipboard_allowed, &mut grid_cell);
        Captured { result, grid_cell }
    }

    fn read(
        &self,
        target: &TargetWindow,
        strategy: CaptureStrategy,
        clipboard_allowed: bool,
        grid_cell: &mut Option<bool>,
    ) -> CaptureResult {
        let unsupported = CaptureResult::Unsupported;
        if target.elevated {
            return unsupported(UnsupportedReason::Elevated);
        }
        if target.password_edit {
            return unsupported(UnsupportedReason::PasswordField);
        }

        let try_uia = matches!(strategy, CaptureStrategy::Auto | CaptureStrategy::UiaOnly);
        if try_uia && let Some(read) = self.uia.read_selection(target) {
            *grid_cell = read.grid_cell;
            match read.selection {
                UiaSelection::Selected(text) => {
                    return CaptureResult::Selected {
                        text,
                        method: CaptureMethod::Uia,
                    };
                }
                UiaSelection::PasswordField => {
                    return unsupported(UnsupportedReason::PasswordField);
                }
                UiaSelection::Empty | UiaSelection::NotAvailable => {}
            }
        }
        if strategy == CaptureStrategy::UiaOnly {
            return CaptureResult::Empty;
        }
        if !clipboard_allowed {
            return unsupported(UnsupportedReason::ClipboardConsent);
        }
        // Terminals copy with Ctrl+Shift+C: Ctrl+C there would interrupt the running program.
        let ctrl_shift = target.is_terminal || strategy == CaptureStrategy::ClipboardCtrlShiftC;
        clipboard_capture::capture(target, ctrl_shift)
    }
}
