//! Built-in rules per executable name (matched case-insensitively). Users override them per
//! field (`AppRuleOverride`); apps not listed get [`AppRule::UNKNOWN`].
//!
//! Shells (`cmd.exe`, `powershell.exe`, `pwsh.exe`) are not listed: their console windows
//! are recognized by window class, and other windows such shells own are GUI tools.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::app_rule_schema::{AppRule, CaptureStrategy, NewlineKey, PasteFormat, RiskClass};

pub struct AppPreset {
    pub exe: &'static str,
    pub rule: AppRule,
    /// Commands shown first in the popup for this app.
    pub pinned: &'static [&'static str],
}

const TERMINAL: AppRule = AppRule {
    risk_class: RiskClass::Terminal,
    newline_key: NewlineKey::ShiftEnter,
    // UI Automation first; the clipboard path uses Ctrl+Shift+C for terminals.
    capture_strategy: CaptureStrategy::Auto,
    paste_format: PasteFormat::Plain,
    blocked: false,
};

const CHAT: AppRule = AppRule {
    risk_class: RiskClass::Chat,
    newline_key: NewlineKey::ShiftEnter,
    capture_strategy: CaptureStrategy::ClipboardOnly,
    paste_format: PasteFormat::Plain,
    blocked: false,
};

/// Document editors where Enter starts a new paragraph.
const EDITOR: AppRule = AppRule {
    newline_key: NewlineKey::Enter,
    ..AppRule::UNKNOWN
};

/// Office editors take sanitized HTML well (bold, lists, headings).
const RICH_EDITOR: AppRule = AppRule {
    paste_format: PasteFormat::Rich,
    ..EDITOR
};

/// Electron/WebView editors: Enter is a new line, but UI Automation must not be touched.
const WEB_EDITOR: AppRule = AppRule {
    capture_strategy: CaptureStrategy::ClipboardOnly,
    ..EDITOR
};

/// Browsers can host any web chat app, so they keep the Shift+Enter default.
const BROWSER: AppRule = AppRule {
    capture_strategy: CaptureStrategy::ClipboardOnly,
    ..AppRule::UNKNOWN
};

const BLOCKED: AppRule = AppRule {
    blocked: true,
    ..AppRule::UNKNOWN
};

const fn preset(exe: &'static str, rule: AppRule) -> AppPreset {
    AppPreset {
        exe,
        rule,
        pinned: &[],
    }
}

const EMAIL: &[&str] = &["rewrite"];
const CODE: &[&str] = &["explain"];

pub const PRESETS: &[AppPreset] = &[
    preset("WindowsTerminal.exe", TERMINAL),
    preset("conhost.exe", TERMINAL),
    preset("OpenConsole.exe", TERMINAL),
    preset("wezterm-gui.exe", TERMINAL),
    preset("alacritty.exe", TERMINAL),
    preset("Zalo.exe", CHAT),
    preset("Telegram.exe", CHAT),
    preset(
        "EXCEL.EXE",
        AppRule {
            newline_key: NewlineKey::AltEnter,
            ..AppRule::UNKNOWN
        },
    ),
    preset("WINWORD.EXE", RICH_EDITOR),
    AppPreset {
        exe: "OUTLOOK.EXE",
        rule: RICH_EDITOR,
        pinned: EMAIL,
    },
    AppPreset {
        exe: "olk.exe",
        rule: AppRule {
            paste_format: PasteFormat::Rich,
            ..WEB_EDITOR
        },
        pinned: EMAIL,
    },
    preset("Notepad.exe", EDITOR),
    AppPreset {
        exe: "Code.exe",
        rule: WEB_EDITOR,
        pinned: CODE,
    },
    preset("chrome.exe", BROWSER),
    preset("msedge.exe", BROWSER),
    preset("KeePass.exe", BLOCKED),
    preset("KeePassXC.exe", BLOCKED),
    preset("1Password.exe", BLOCKED),
    preset("Bitwarden.exe", BLOCKED),
    preset("Dashlane.exe", BLOCKED),
    preset("LastPass.exe", BLOCKED),
];

static BY_NAME: LazyLock<HashMap<String, &'static AppPreset>> = LazyLock::new(|| {
    PRESETS
        .iter()
        .map(|preset| (preset.exe.to_ascii_lowercase(), preset))
        .collect()
});

/// Spreadsheets: when it is unknown whether a cell is being edited, pasting is treated as
/// going into a selected cell (line breaks and tabs would fill the neighbouring cells).
const SPREADSHEETS: &[&str] = &["EXCEL.EXE"];

pub fn is_spreadsheet(exe: &str) -> bool {
    SPREADSHEETS
        .iter()
        .any(|s| s.eq_ignore_ascii_case(exe.trim()))
}

/// Preset for `exe` (any case).
pub fn find(exe: &str) -> Option<&'static AppPreset> {
    BY_NAME.get(&exe.to_ascii_lowercase()).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_commands_are_shipped_commands() {
        for preset in PRESETS {
            for id in preset.pinned {
                assert!(
                    crate::builtin_commands::find(id).is_some(),
                    "{} pins unknown command {id}",
                    preset.exe
                );
            }
        }
    }
}
