//! Pasting a result back into the target app.

use askanywhere_core::SensitiveText;

/// Key that starts a new line in the target app ("Enter" sends the message in chat apps
/// and commits the cell in Excel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewlineKey {
    Enter,
    ShiftEnter,
    AltEnter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteMode {
    /// Paste over the selection (or at the caret when nothing is selected).
    Replace,
    /// Keep the selection: move to its end, start a new line, paste there.
    InsertBelow { newline: NewlineKey },
}

#[derive(Debug, Clone)]
pub struct PastePayload {
    pub plain: SensitiveText,
    /// HTML fragment offered as "HTML Format" next to the plain text.
    pub html: Option<SensitiveText>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteOutcome {
    Pasted,
    /// Foreground or focus moved away before or while pasting; nothing (more) was sent.
    TargetChanged,
    /// The target window or process is gone (or replaced); the clipboard was not touched.
    TargetUnavailable,
    /// The clipboard could not be saved or written; it was not touched.
    ClipboardBusy,
    /// Pasting was refused for safety (keys still held, elevated target).
    RefusedUnsafe,
}
