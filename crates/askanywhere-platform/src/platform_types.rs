//! Plain, `Send` platform types shared with the app shell.

/// Opaque native top-level window handle (an `HWND` on Windows).
///
/// Stored as an integer so it can cross threads and be kept in app state; it is only
/// dereferenced by platform code. Handles we did not create may be stale (`restore_foreground`
/// checks `IsWindow`; full target identity — hwnd + pid + start time — comes with capture).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowHandle(isize);

impl WindowHandle {
    pub fn from_raw(raw: isize) -> Self {
        Self(raw)
    }

    pub fn raw(self) -> isize {
        self.0
    }
}

/// Result of trying to give the popup keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationOutcome {
    /// `SetForegroundWindow` succeeded and was verified.
    Activated,
    /// Succeeded only on the retry with the foreground thread's input attached.
    ActivatedAfterRetry,
    /// Could not take the foreground; the popup must show its "click to focus" state.
    Failed,
}

impl ActivationOutcome {
    pub fn is_focused(self) -> bool {
        !matches!(self, Self::Failed)
    }
}
