//! Selection capture: what to read from the target app and what came back (text, or a
//! screen area the user selected).

use std::sync::Arc;

pub use askanywhere_core::app_rules::CaptureStrategy;
use askanywhere_core::{SensitiveImage, SensitiveText};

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
    /// The screen could not be grabbed or the area not encoded (no screen-area image).
    ScreenUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureResult {
    Selected {
        text: SensitiveText,
        method: CaptureMethod,
    },
    Empty,
    /// A screen area the user selected instead of text.
    ScreenArea(ScreenImage),
    Unsupported(UnsupportedReason),
}

/// A selected screen area: the image sent to the provider and the popup's preview. Shared, so
/// sessions, requests and retries hold it without copying the bytes. `Debug` shows sizes only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenImage {
    pub upload: Arc<SensitiveImage>,
    pub thumbnail: Arc<SensitiveImage>,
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
