//! Per-app behavior: how risky pasting is, how to start a new line, how to read the selection,
//! how to paste, and the user's changes to it.

use serde::{Deserialize, Serialize};

/// How dangerous pasting into the app is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RiskClass {
    /// Enter or a multi-line paste runs commands: results are Copy-only.
    Terminal,
    /// Enter sends the message: new lines use Shift+Enter, trailing newlines are dropped.
    Chat,
    Other,
}

/// Key that starts a new line in the target app (Enter sends the message in chat apps and
/// commits the cell in Excel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NewlineKey {
    Enter,
    ShiftEnter,
    AltEnter,
}

/// How the selection is read. `Auto` tries UI Automation first and falls back to the
/// clipboard (Ctrl+C, or Ctrl+Shift+C in terminals, where Ctrl+C would interrupt the running
/// program).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptureStrategy {
    Auto,
    UiaOnly,
    /// Skips UI Automation: querying it switches Chromium/Electron apps into accessibility
    /// mode (slower for the rest of the session) and VS Code into screen-reader mode.
    ClipboardOnly,
    ClipboardCtrlShiftC,
}

/// What a generated answer is pasted as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteFormat {
    /// Plain text (Markdown removed).
    Plain,
    /// Sanitized HTML (bold, lists, headings…) next to the plain text. Only for apps known to
    /// take it well: rich chat editors would keep formatting the user did not expect.
    Rich,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppRule {
    pub risk_class: RiskClass,
    pub newline_key: NewlineKey,
    pub capture_strategy: CaptureStrategy,
    pub paste_format: PasteFormat,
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
        paste_format: PasteFormat::Plain,
        blocked: false,
    };

    pub fn copy_only(&self) -> bool {
        self.risk_class == RiskClass::Terminal
    }
}

/// The user's changes to one app's rule (`None`: as the preset, or the unknown-app default).
/// Stored in `Settings.app_rules` under the lowercase exe name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppRuleOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk_class: Option<RiskClass>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newline_key: Option<NewlineKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_strategy: Option<CaptureStrategy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paste_format: Option<PasteFormat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked: Option<bool>,
    /// Commands shown first in the popup for this app (ids).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_commands: Option<Vec<String>>,
}

impl AppRuleOverride {
    /// Changes nothing.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Replacing the app's rule `current` (the user's own changes on `preset`, or `preset`)
    /// with these changes on `preset` would loosen a safety rule: unblock a blocked app or
    /// make a terminal something else. Imported files may not do that.
    pub fn relaxes(&self, current: AppRule, preset: AppRule) -> bool {
        let new = self.apply(preset);
        let unblocks = current.blocked && !new.blocked;
        let unterminals =
            current.risk_class == RiskClass::Terminal && new.risk_class != RiskClass::Terminal;
        unblocks || unterminals
    }

    /// `base` with these changes.
    pub fn apply(&self, base: AppRule) -> AppRule {
        AppRule {
            risk_class: self.risk_class.unwrap_or(base.risk_class),
            newline_key: self.newline_key.unwrap_or(base.newline_key),
            capture_strategy: self.capture_strategy.unwrap_or(base.capture_strategy),
            paste_format: self.paste_format.unwrap_or(base.paste_format),
            blocked: self.blocked.unwrap_or(base.blocked),
        }
    }
}
