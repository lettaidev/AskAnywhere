//! Pasting a result back into the target app.

use askanywhere_core::SensitiveText;
pub use askanywhere_core::app_rules::NewlineKey;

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
    /// Foreground or focus moved away before the keys were sent; nothing was sent.
    TargetChanged,
    /// The keys were sent, but the target was no longer in front right after: the paste
    /// may or may not have landed.
    FocusMovedAfterSend,
    /// The target window or process is gone (or replaced); the clipboard was not touched.
    TargetUnavailable,
    /// The clipboard could not be saved or written; it was not touched.
    ClipboardBusy,
    /// Pasting was refused for safety (keys still held, elevated target).
    RefusedUnsafe,
}

impl PasteOutcome {
    /// No key reached the target, so offering the result again is safe.
    pub fn nothing_sent(self) -> bool {
        !matches!(self, Self::Pasted | Self::FocusMovedAfterSend)
    }
}
