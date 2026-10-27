//! Hotkey text as settings store it and windows show it ("Ctrl+Alt+K"). Accepts what the
//! recorder sends (`KeyboardEvent.code` names, "Ctrl+Alt+KeyK") and what people type
//! ("ctrl + alt + k", "Win+Ctrl+F5"). A hotkey must hold Ctrl or Alt: bare keys and
//! Shift/Win-only combos would steal typing or clash with Windows shortcuts. A few combos
//! are refused because a global hotkey would take them from every app, including from our
//! own capture (Ctrl+C), paste (Ctrl+V) and popup keys (Alt+1..9, Ctrl+,).

use std::str::FromStr;

use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

/// Parses hotkey `text`. Errors are codes the window translates.
pub fn parse(text: &str) -> Result<Shortcut, &'static str> {
    let parts: Vec<String> = text
        .split('+')
        .map(|part| part.trim().to_ascii_uppercase())
        .map(|part| match part.as_str() {
            "WIN" | "WINDOWS" | "META" => "SUPER".to_owned(),
            _ => part,
        })
        .collect();
    if parts.iter().any(String::is_empty) {
        return Err("hotkeyInvalid");
    }
    let shortcut = Shortcut::from_str(&parts.join("+")).map_err(|_| "hotkeyInvalid")?;
    if !shortcut
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT)
    {
        return Err("hotkeyNeedsCtrlOrAlt");
    }
    if reserved(&shortcut) {
        return Err("hotkeyReserved");
    }
    Ok(shortcut)
}

/// Editing shortcuts every app needs, and the popup's own keys.
fn reserved(shortcut: &Shortcut) -> bool {
    let mods = shortcut.mods - Modifiers::SHIFT;
    let editing = matches!(
        shortcut.key,
        Code::KeyA | Code::KeyC | Code::KeyV | Code::KeyX | Code::KeyY | Code::KeyZ | Code::Insert
    );
    let popup_alt = matches!(
        shortcut.key,
        Code::Digit1
            | Code::Digit2
            | Code::Digit3
            | Code::Digit4
            | Code::Digit5
            | Code::Digit6
            | Code::Digit7
            | Code::Digit8
            | Code::Digit9
            | Code::F4
    );
    (mods == Modifiers::CONTROL && (editing || shortcut.key == Code::Comma))
        || (mods == Modifiers::ALT && popup_alt)
}

/// "Ctrl+Alt+Shift+Win+K".
pub fn format(shortcut: &Shortcut) -> String {
    let mut text = String::new();
    for (modifier, name) in [
        (Modifiers::CONTROL, "Ctrl+"),
        (Modifiers::ALT, "Alt+"),
        (Modifiers::SHIFT, "Shift+"),
        (Modifiers::SUPER, "Win+"),
    ] {
        if shortcut.mods.contains(modifier) {
            text.push_str(name);
        }
    }
    let key = shortcut.key.to_string();
    let short = ["Key", "Digit"]
        .iter()
        .find_map(|prefix| key.strip_prefix(prefix).filter(|rest| rest.len() == 1));
    text.push_str(short.unwrap_or(&key));
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkey_manager::{main_hotkey, screen_hotkey};

    #[test]
    fn recorder_and_typed_forms_parse_to_the_same_hotkey() {
        let recorded = parse("Ctrl+Alt+KeyK").unwrap();
        assert_eq!(parse(" ctrl + alt + k ").unwrap(), recorded);
        assert_eq!(format(&recorded), "Ctrl+Alt+K");
        assert_eq!(
            format(&parse("Win+Ctrl+Shift+F5").unwrap()),
            "Ctrl+Shift+Win+F5"
        );
        assert_eq!(format(&parse("Ctrl+Alt+Digit1").unwrap()), "Ctrl+Alt+1");
        assert_eq!(parse(&format(&main_hotkey())).unwrap(), main_hotkey());
        assert_eq!(format(&main_hotkey()), "Ctrl+Alt+Space");
        assert_eq!(parse(&format(&screen_hotkey())).unwrap(), screen_hotkey());
        assert_eq!(format(&screen_hotkey()), "Ctrl+Alt+S");
    }

    #[test]
    fn bare_keys_and_shift_or_win_only_combos_are_refused() {
        assert_eq!(parse("K"), Err("hotkeyNeedsCtrlOrAlt"));
        assert_eq!(parse("Shift+K"), Err("hotkeyNeedsCtrlOrAlt"));
        assert_eq!(parse("Win+K"), Err("hotkeyNeedsCtrlOrAlt"));
        assert_eq!(parse("Ctrl+"), Err("hotkeyInvalid"));
        assert_eq!(parse("Ctrl+Alt"), Err("hotkeyInvalid"));
        assert_eq!(parse("Ctrl+K+J"), Err("hotkeyInvalid"));
        assert_eq!(parse(""), Err("hotkeyInvalid"));
    }

    #[test]
    fn editing_and_popup_keys_are_reserved() {
        for taken in [
            "Ctrl+C",
            "Ctrl+Shift+C",
            "Ctrl+V",
            "Ctrl+Z",
            "Alt+1",
            "Alt+F4",
            "Ctrl+Comma",
        ] {
            assert_eq!(parse(taken), Err("hotkeyReserved"), "{taken}");
        }
        // With another modifier they are ordinary hotkeys.
        assert!(parse("Ctrl+Alt+C").is_ok());
        assert!(parse("Alt+Shift+K").is_ok());
        assert!(parse("Ctrl+Alt+1").is_ok());
    }
}
