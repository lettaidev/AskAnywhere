//! Picks the rule for the app the popup was opened from: the user's changes on top of the
//! built-in preset (or the unknown-app default).

use std::collections::BTreeMap;

use super::app_rule_schema::{AppRule, AppRuleOverride, RiskClass};
use super::builtin_app_presets;

/// The user's rule changes by lowercase exe name (`Settings.app_rules`).
pub type AppRuleOverrides = BTreeMap<String, AppRuleOverride>;

/// Key of `exe` in [`AppRuleOverrides`].
pub fn app_key(exe: &str) -> String {
    exe.trim().to_ascii_lowercase()
}

/// The built-in rule for `exe`, before the user's changes.
pub fn preset_rule(exe: &str) -> AppRule {
    builtin_app_presets::find(exe).map_or(AppRule::UNKNOWN, |preset| preset.rule)
}

/// Rule for `exe`. `terminal_window` is the platform's window-class detection (Windows
/// Terminal, classic console): such windows, and apps with a built-in terminal rule, are
/// terminals whatever process owns them or the user's rule says, because Enter there runs
/// commands and Ctrl+C interrupts the running program.
pub fn resolve(exe: &str, terminal_window: bool, overrides: &AppRuleOverrides) -> AppRule {
    let preset = preset_rule(exe);
    let rule = overrides
        .get(&app_key(exe))
        .map_or(preset, |own| own.apply(preset));
    let terminal = terminal_window || preset.risk_class == RiskClass::Terminal;
    if terminal && !rule.blocked {
        AppRule {
            risk_class: RiskClass::Terminal,
            ..rule
        }
    } else {
        rule
    }
}

/// Commands shown first in the popup for `exe` (ids; ones that no longer exist or are off
/// are skipped by the popup).
pub fn pinned_commands(exe: &str, overrides: &AppRuleOverrides) -> Vec<String> {
    let own = overrides
        .get(&app_key(exe))
        .and_then(|own| own.pinned_commands.clone());
    own.unwrap_or_else(|| {
        builtin_app_presets::find(exe)
            .map(|preset| preset.pinned.iter().map(|&id| id.to_owned()).collect())
            .unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_rules::{CaptureStrategy, NewlineKey, PasteFormat};

    fn none() -> AppRuleOverrides {
        AppRuleOverrides::new()
    }

    #[test]
    fn unknown_apps_use_shift_enter_and_auto_capture() {
        assert_eq!(resolve("SomeChat.exe", false, &none()), AppRule::UNKNOWN);
        assert_eq!(
            resolve("", false, &none()).newline_key,
            NewlineKey::ShiftEnter
        );
        assert!(pinned_commands("SomeChat.exe", &none()).is_empty());
    }

    #[test]
    fn presets_match_case_insensitively() {
        let rule = |exe| resolve(exe, false, &none());
        assert_eq!(rule("excel.exe").newline_key, NewlineKey::AltEnter);
        assert_eq!(rule("ZALO.EXE").risk_class, RiskClass::Chat);
        assert_eq!(rule("winword.exe").newline_key, NewlineKey::Enter);
        assert_eq!(
            rule("code.exe").capture_strategy,
            CaptureStrategy::ClipboardOnly
        );
        assert_eq!(rule("chrome.exe").newline_key, NewlineKey::ShiftEnter);
    }

    #[test]
    fn office_pastes_rich_and_email_pins_the_reply() {
        let rule = |exe| resolve(exe, false, &none()).paste_format;
        assert_eq!(rule("WINWORD.EXE"), PasteFormat::Rich);
        assert_eq!(rule("OUTLOOK.EXE"), PasteFormat::Rich);
        assert_eq!(rule("olk.exe"), PasteFormat::Rich);
        // Chat editors would keep formatting nobody asked for.
        assert_eq!(rule("Zalo.exe"), PasteFormat::Plain);
        assert_eq!(rule("chrome.exe"), PasteFormat::Plain);
        assert_eq!(pinned_commands("outlook.exe", &none()), ["draft-reply"]);
        assert_eq!(
            pinned_commands("Code.exe", &none()),
            ["explain", "fix-grammar"]
        );
    }

    #[test]
    fn terminals_are_copy_only() {
        for exe in ["WindowsTerminal.exe", "wezterm-gui.exe", "alacritty.exe"] {
            assert!(resolve(exe, false, &none()).copy_only(), "{exe}");
        }
        // Detected by window class, e.g. a console hosted by an unlisted shell.
        assert!(resolve("nu.exe", true, &none()).copy_only());
        assert!(!resolve("Notepad.exe", false, &none()).copy_only());
        // A GUI window owned by a shell (e.g. a PowerShell WinForms tool) is not a terminal.
        assert!(!resolve("powershell.exe", false, &none()).copy_only());
    }

    #[test]
    fn password_managers_are_blocked() {
        for exe in [
            "keepassxc.exe",
            "1Password.exe",
            "Bitwarden.exe",
            "LastPass.exe",
        ] {
            assert!(resolve(exe, false, &none()).blocked, "{exe}");
        }
        assert!(!resolve("Notepad.exe", false, &none()).blocked);
    }

    #[test]
    fn user_changes_win_field_by_field_over_the_preset() {
        let mut overrides = none();
        overrides.insert(
            "zalo.exe".into(),
            AppRuleOverride {
                newline_key: Some(NewlineKey::Enter),
                pinned_commands: Some(vec!["translate".into()]),
                ..AppRuleOverride::default()
            },
        );
        let zalo = resolve("Zalo.exe", false, &overrides);
        assert_eq!(zalo.newline_key, NewlineKey::Enter);
        // Fields the user left alone stay as the preset has them.
        assert_eq!(zalo.risk_class, RiskClass::Chat);
        assert_eq!(zalo.capture_strategy, CaptureStrategy::ClipboardOnly);
        assert_eq!(pinned_commands("ZALO.EXE", &overrides), ["translate"]);

        // An unknown app the user blocked; an emptied pin list hides the preset's pins.
        overrides.insert(
            "secret.exe".into(),
            AppRuleOverride {
                blocked: Some(true),
                ..AppRuleOverride::default()
            },
        );
        overrides.insert(
            "outlook.exe".into(),
            AppRuleOverride {
                pinned_commands: Some(Vec::new()),
                ..AppRuleOverride::default()
            },
        );
        assert!(resolve("Secret.exe", false, &overrides).blocked);
        assert!(pinned_commands("OUTLOOK.EXE", &overrides).is_empty());
    }

    #[test]
    fn console_windows_stay_terminals_whatever_the_user_rule_says() {
        let mut overrides = none();
        overrides.insert(
            "windowsterminal.exe".into(),
            AppRuleOverride {
                risk_class: Some(RiskClass::Other),
                ..AppRuleOverride::default()
            },
        );
        assert!(resolve("WindowsTerminal.exe", true, &overrides).copy_only());
        // Built-in terminals too, even outside a console window.
        overrides.insert(
            "wezterm-gui.exe".into(),
            AppRuleOverride {
                risk_class: Some(RiskClass::Other),
                ..AppRuleOverride::default()
            },
        );
        assert!(resolve("wezterm-gui.exe", false, &overrides).copy_only());
        // Other apps follow the user's choice.
        overrides.insert(
            "notepad.exe".into(),
            AppRuleOverride {
                risk_class: Some(RiskClass::Terminal),
                ..AppRuleOverride::default()
            },
        );
        assert!(resolve("Notepad.exe", false, &overrides).copy_only());
    }
}
