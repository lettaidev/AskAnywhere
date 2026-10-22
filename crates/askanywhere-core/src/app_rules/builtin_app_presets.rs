//! Built-in rules per executable name (matched case-insensitively). Users can override them
//! later; apps not listed get [`AppRule::UNKNOWN`].
//!
//! Shells (`cmd.exe`, `powershell.exe`, `pwsh.exe`) are not listed: their console windows
//! are recognized by window class, and other windows such shells own are GUI tools.

use super::app_rule_schema::{AppRule, CaptureStrategy, NewlineKey, RiskClass};

const TERMINAL: AppRule = AppRule {
    risk_class: RiskClass::Terminal,
    newline_key: NewlineKey::ShiftEnter,
    // UI Automation first; the clipboard path uses Ctrl+Shift+C for terminals.
    capture_strategy: CaptureStrategy::Auto,
    blocked: false,
};

const CHAT: AppRule = AppRule {
    risk_class: RiskClass::Chat,
    newline_key: NewlineKey::ShiftEnter,
    capture_strategy: CaptureStrategy::ClipboardOnly,
    blocked: false,
};

/// Document editors where Enter starts a new paragraph.
const EDITOR: AppRule = AppRule {
    newline_key: NewlineKey::Enter,
    ..AppRule::UNKNOWN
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

pub const PRESETS: &[(&str, AppRule)] = &[
    ("WindowsTerminal.exe", TERMINAL),
    ("conhost.exe", TERMINAL),
    ("OpenConsole.exe", TERMINAL),
    ("wezterm-gui.exe", TERMINAL),
    ("alacritty.exe", TERMINAL),
    ("Zalo.exe", CHAT),
    ("Telegram.exe", CHAT),
    (
        "EXCEL.EXE",
        AppRule {
            newline_key: NewlineKey::AltEnter,
            ..AppRule::UNKNOWN
        },
    ),
    ("WINWORD.EXE", EDITOR),
    ("OUTLOOK.EXE", EDITOR),
    ("Notepad.exe", EDITOR),
    ("olk.exe", WEB_EDITOR),
    ("Code.exe", WEB_EDITOR),
    ("chrome.exe", BROWSER),
    ("msedge.exe", BROWSER),
    ("KeePass.exe", BLOCKED),
    ("KeePassXC.exe", BLOCKED),
    ("1Password.exe", BLOCKED),
    ("Bitwarden.exe", BLOCKED),
    ("Dashlane.exe", BLOCKED),
    ("LastPass.exe", BLOCKED),
];
