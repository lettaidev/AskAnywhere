//! Selection capture: what to read from the target app and what came back.

use askanywhere_core::SensitiveText;
pub use askanywhere_core::app_rules::CaptureStrategy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureMethod {
    Uia,
    Clipboard,
}

/// Why nothing was (or may be) read from the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedReason {
    /// No foreground app window (desktop, our own popup, a vanished window).
    NoTarget,
    /// The app is on the built-in blocklist (password managers).
    Blocked,
    /// The app runs with higher privileges than AskAnywhere; Windows blocks input and
    /// UI Automation into it.
    Elevated,
    PasswordField,
    /// The clipboard could not be saved safely (owner hung, too large, too slow), so
    /// sending Ctrl+C could lose the user's clipboard.
    ClipboardUnsafe,
    /// Reading needs Ctrl+C, but Windows clipboard history or cloud sync would keep the copy
    /// and the user has not agreed to that yet. Nothing was sent.
    ClipboardConsent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureResult {
    Selected {
        text: SensitiveText,
        method: CaptureMethod,
    },
    Empty,
    Unsupported(UnsupportedReason),
}

/// A capture and what pasting needs to know about the focused control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    pub result: CaptureResult,
    /// Focus is on a grid cell that is not being edited (Excel "Ready" mode): a pasted line
    /// break or tab would spill into the neighbouring cells. `None`: UI Automation did not
    /// answer (not tried, cool-down, error), so it is unknown.
    pub grid_cell: Option<bool>,
}

impl From<CaptureResult> for Captured {
    fn from(result: CaptureResult) -> Self {
        Self {
            result,
            grid_cell: None,
        }
    }
}
