//! Selection capture: what to read from the target app and what came back.

use askanywhere_core::SensitiveText;

/// How the selection is read. `Auto` tries UI Automation first and falls back to the
/// clipboard (Ctrl+C); built-in rules may refine it per app (e.g. terminals copy with
/// Ctrl+Shift+C, because Ctrl+C there would interrupt the running program).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureStrategy {
    Auto,
    UiaOnly,
    ClipboardOnly,
    ClipboardCtrlShiftC,
}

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
