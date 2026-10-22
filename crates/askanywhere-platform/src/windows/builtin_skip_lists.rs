//! Built-in per-app capture rules, matched on the executable name or window class
//! (case-insensitive).

/// Apps whose UI Automation tree we must not touch: querying it switches Chromium/Electron
/// into accessibility mode (slower for the rest of the session) and VS Code into
/// screen-reader mode. They are read via the clipboard instead.
const SKIP_UIA: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "Code.exe",
    "Zalo.exe",
    "Telegram.exe",
    "olk.exe",
];

/// Password managers: never read from them.
const BLOCKED: &[&str] = &[
    "KeePass.exe",
    "KeePassXC.exe",
    "1Password.exe",
    "Bitwarden.exe",
];

/// Console windows (Windows Terminal, classic console). Ctrl+C there interrupts the running
/// program, so they copy with Ctrl+Shift+C; Enter or a multi-line paste runs commands.
const TERMINAL_CLASSES: &[&str] = &["CASCADIA_HOSTING_WINDOW_CLASS", "ConsoleWindowClass"];

fn listed(list: &[&str], name: &str) -> bool {
    list.iter().any(|entry| entry.eq_ignore_ascii_case(name))
}

pub fn skips_uia(exe: &str) -> bool {
    listed(SKIP_UIA, exe)
}

pub fn is_blocked(exe: &str) -> bool {
    listed(BLOCKED, exe)
}

pub fn is_terminal_class(window_class: &str) -> bool {
    listed(TERMINAL_CLASSES, window_class)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_match_case_insensitively() {
        assert!(skips_uia("CHROME.EXE"));
        assert!(skips_uia("code.exe"));
        assert!(!skips_uia("WINWORD.EXE"));
        assert!(is_blocked("keepass.exe"));
        assert!(!is_blocked(""));
        assert!(is_terminal_class("ConsoleWindowClass"));
        assert!(is_terminal_class("cascadia_hosting_window_class"));
        assert!(!is_terminal_class(
            "WindowsForms10.Window.8.app.0.141b42a_r9_ad1"
        ));
    }
}
