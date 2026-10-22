//! Per-app behavior: how risky pasting is, how to start a new line, how to read the selection.

/// How dangerous pasting into the app is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskClass {
    /// Enter or a multi-line paste runs commands: results are Copy-only.
    Terminal,
    /// Enter sends the message: new lines use Shift+Enter, trailing newlines are dropped.
    Chat,
    Other,
}

/// Key that starts a new line in the target app (Enter sends the message in chat apps and
/// commits the cell in Excel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewlineKey {
    Enter,
    ShiftEnter,
    AltEnter,
}

/// How the selection is read. `Auto` tries UI Automation first and falls back to the
/// clipboard (Ctrl+C, or Ctrl+Shift+C in terminals, where Ctrl+C would interrupt the running
/// program).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureStrategy {
    Auto,
    UiaOnly,
    /// Skips UI Automation: querying it switches Chromium/Electron apps into accessibility
    /// mode (slower for the rest of the session) and VS Code into screen-reader mode.
    ClipboardOnly,
    ClipboardCtrlShiftC,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppRule {
    pub risk_class: RiskClass,
    pub newline_key: NewlineKey,
    pub capture_strategy: CaptureStrategy,
    /// Never read from or paste into this app (password managers).
    pub blocked: bool,
}

impl AppRule {
    /// Rule for apps without a preset: Shift+Enter, because Enter sends the message in many
    /// web chat apps.
    pub const UNKNOWN: Self = Self {
        risk_class: RiskClass::Other,
        newline_key: NewlineKey::ShiftEnter,
        capture_strategy: CaptureStrategy::Auto,
        blocked: false,
    };

    pub fn copy_only(&self) -> bool {
        self.risk_class == RiskClass::Terminal
    }
}
