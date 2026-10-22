//! Picks the rule for the app the popup was opened from.

use super::app_rule_schema::{AppRule, RiskClass};
use super::builtin_app_presets::PRESETS;

/// Rule for `exe_name`. `terminal_window` is the platform's window-class detection (Windows
/// Terminal, classic console): such windows are terminals whatever process owns them.
pub fn resolve(exe_name: &str, terminal_window: bool) -> AppRule {
    let preset = PRESETS
        .iter()
        .find(|(exe, _)| exe.eq_ignore_ascii_case(exe_name))
        .map_or(AppRule::UNKNOWN, |(_, rule)| *rule);
    if terminal_window && !preset.blocked {
        AppRule {
            risk_class: RiskClass::Terminal,
            ..preset
        }
    } else {
        preset
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_rules::{CaptureStrategy, NewlineKey};

    #[test]
    fn unknown_apps_use_shift_enter_and_auto_capture() {
        assert_eq!(resolve("SomeChat.exe", false), AppRule::UNKNOWN);
        assert_eq!(resolve("", false).newline_key, NewlineKey::ShiftEnter);
    }

    #[test]
    fn presets_match_case_insensitively() {
        assert_eq!(
            resolve("excel.exe", false).newline_key,
            NewlineKey::AltEnter
        );
        assert_eq!(resolve("ZALO.EXE", false).risk_class, RiskClass::Chat);
        assert_eq!(resolve("winword.exe", false).newline_key, NewlineKey::Enter);
        assert_eq!(
            resolve("code.exe", false).capture_strategy,
            CaptureStrategy::ClipboardOnly
        );
        assert_eq!(
            resolve("chrome.exe", false).newline_key,
            NewlineKey::ShiftEnter
        );
    }

    #[test]
    fn terminals_are_copy_only() {
        for exe in ["WindowsTerminal.exe", "wezterm-gui.exe", "alacritty.exe"] {
            assert!(resolve(exe, false).copy_only(), "{exe}");
        }
        // Detected by window class, e.g. a console hosted by an unlisted shell.
        assert!(resolve("nu.exe", true).copy_only());
        assert!(!resolve("Notepad.exe", false).copy_only());
        // A GUI window owned by a shell (e.g. a PowerShell WinForms tool) is not a terminal.
        assert!(!resolve("powershell.exe", false).copy_only());
    }

    #[test]
    fn password_managers_are_blocked() {
        for exe in [
            "keepassxc.exe",
            "1Password.exe",
            "Bitwarden.exe",
            "LastPass.exe",
        ] {
            assert!(resolve(exe, false).blocked, "{exe}");
        }
        assert!(!resolve("Notepad.exe", false).blocked);
    }
}
