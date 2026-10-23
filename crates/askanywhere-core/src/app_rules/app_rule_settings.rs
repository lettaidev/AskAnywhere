//! Saving the user's per-app rule changes in `Settings.app_rules`. Errors are codes the
//! settings window translates.

use std::collections::HashSet;

use super::app_rule_resolver::{app_key, pinned_commands, preset_rule};
use super::app_rule_schema::{AppRule, AppRuleOverride};
use crate::command_catalog;
use crate::settings::Settings;

/// Most apps with own rules.
pub const MAX_APP_RULES: usize = 200;
/// Most commands pinned for one app (they get the popup's first rows).
pub const MAX_PINNED: usize = 9;
const MAX_EXE_CHARS: usize = 128;

/// Checks an exe file name ("Zalo.exe") and returns its key.
pub fn exe_key(exe: &str) -> Result<String, &'static str> {
    let key = app_key(exe);
    let valid_chars = key.chars().all(|c| {
        !c.is_control() && !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    });
    let named = key.len() > ".exe".len() && key.ends_with(".exe");
    if !valid_chars || !named || key.chars().count() > MAX_EXE_CHARS {
        return Err("invalidAppName");
    }
    Ok(key)
}

impl Settings {
    /// Stores the user's changes for `exe`; changes that change nothing remove its entry.
    pub fn set_app_rule(
        &mut self,
        exe: &str,
        mut rule: AppRuleOverride,
    ) -> Result<(), &'static str> {
        let key = exe_key(exe)?;
        if let Some(pinned) = &mut rule.pinned_commands {
            let known: HashSet<String> = command_catalog::commands(self)
                .into_iter()
                .map(|c| c.id)
                .collect();
            let mut seen = HashSet::new();
            pinned.retain(|id| seen.insert(id.clone()));
            if pinned.len() > MAX_PINNED {
                return Err("tooManyPinned");
            }
            if pinned.iter().any(|id| !known.contains(id)) {
                return Err("unknownCommand");
            }
        }
        if rule.is_empty() {
            self.app_rules.remove(&key);
            return Ok(());
        }
        if !self.app_rules.contains_key(&key) && self.app_rules.len() >= MAX_APP_RULES {
            return Err("tooManyAppRules");
        }
        self.app_rules.insert(key, rule);
        Ok(())
    }

    /// Saves the rule the editor shows for `exe`: only fields that differ from the built-in
    /// rule are stored, so later fixes to the preset still arrive for the others.
    pub fn save_app_rule(
        &mut self,
        exe: &str,
        rule: AppRule,
        pinned: Vec<String>,
    ) -> Result<(), &'static str> {
        let preset = preset_rule(exe);
        let preset_pinned = pinned_commands(exe, &Default::default());
        fn differs<T: PartialEq>(own: T, shipped: T) -> Option<T> {
            (own != shipped).then_some(own)
        }
        let own = AppRuleOverride {
            risk_class: differs(rule.risk_class, preset.risk_class),
            newline_key: differs(rule.newline_key, preset.newline_key),
            capture_strategy: differs(rule.capture_strategy, preset.capture_strategy),
            paste_format: differs(rule.paste_format, preset.paste_format),
            blocked: differs(rule.blocked, preset.blocked),
            pinned_commands: (pinned != preset_pinned).then_some(pinned),
        };
        self.set_app_rule(exe, own)
    }

    /// Back to the built-in rule (or the unknown-app default) for `exe`.
    pub fn reset_app_rule(&mut self, exe: &str) {
        self.app_rules.remove(&app_key(exe));
    }

    /// Drops entries an older or edited file may hold: bad names, empty changes, too many;
    /// pin lists lose repeats and are cut to [`MAX_PINNED`].
    pub(crate) fn clean_app_rules(&mut self) {
        let mut kept = 0;
        self.app_rules.retain(|key, rule| {
            if let Some(pinned) = &mut rule.pinned_commands {
                let mut seen = HashSet::new();
                pinned.retain(|id| seen.insert(id.clone()));
                pinned.truncate(MAX_PINNED);
            }
            let keep =
                exe_key(key).is_ok_and(|k| k == *key) && !rule.is_empty() && kept < MAX_APP_RULES;
            kept += usize::from(keep);
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_rules::{NewlineKey, resolve};

    fn pin(ids: &[&str]) -> AppRuleOverride {
        AppRuleOverride {
            pinned_commands: Some(ids.iter().map(|id| (*id).to_owned()).collect()),
            ..AppRuleOverride::default()
        }
    }

    #[test]
    fn rules_are_stored_by_lowercase_exe_and_empty_ones_removed() {
        let mut settings = Settings::default();
        let enter = AppRuleOverride {
            newline_key: Some(NewlineKey::Enter),
            ..AppRuleOverride::default()
        };
        settings.set_app_rule(" Zalo.EXE ", enter).unwrap();
        assert!(settings.app_rules.contains_key("zalo.exe"));
        assert_eq!(
            resolve("zalo.exe", false, &settings.app_rules).newline_key,
            NewlineKey::Enter
        );
        settings
            .set_app_rule("zalo.exe", AppRuleOverride::default())
            .unwrap();
        assert!(settings.app_rules.is_empty());
    }

    #[test]
    fn names_and_pins_are_checked() {
        let mut settings = Settings::default();
        for bad in [
            "",
            ".exe",
            "zalo",
            "C:\\apps\\zalo.exe",
            "a/b.exe",
            "x\n.exe",
        ] {
            assert_eq!(
                settings.set_app_rule(bad, pin(&["translate"])),
                Err("invalidAppName"),
                "{bad:?}"
            );
        }
        assert_eq!(
            settings.set_app_rule("zalo.exe", pin(&["no-such-command"])),
            Err("unknownCommand")
        );
        // The shipped five plus four custom commands: the most one app may pin.
        let custom: Vec<String> = (0..4)
            .map(|n| {
                settings
                    .save_command(crate::command_catalog::CommandInput {
                        id: None,
                        enabled: true,
                        name: format!("c{n}"),
                        emoji: String::new(),
                        instruction: "Do it.".into(),
                        default_action: crate::builtin_commands::DefaultAction::Copy,
                        answer_language: String::new(),
                        hotkey: String::new(),
                        provider_id: None,
                        model: String::new(),
                    })
                    .unwrap()
            })
            .collect();
        let mut nine: Vec<&str> = crate::builtin_commands::BUILTIN_COMMANDS
            .iter()
            .map(|c| c.id)
            .collect();
        nine.extend(custom.iter().map(String::as_str));
        assert_eq!(nine.len(), MAX_PINNED);
        settings.set_app_rule("zalo.exe", pin(&nine)).unwrap();
        // Repeats are dropped before counting.
        settings
            .set_app_rule("zalo.exe", pin(&["translate", "translate"]))
            .unwrap();
        assert_eq!(
            settings.app_rules["zalo.exe"].pinned_commands.as_deref(),
            Some(&["translate".to_owned()][..])
        );
        let mut too_many = nine.clone();
        too_many.push("custom-unknown");
        assert!(settings.set_app_rule("zalo.exe", pin(&too_many)).is_err());
    }

    #[test]
    fn rule_count_is_capped_and_reset_removes() {
        let mut settings = Settings::default();
        for i in 0..MAX_APP_RULES {
            settings
                .set_app_rule(&format!("app{i}.exe"), pin(&["translate"]))
                .unwrap();
        }
        assert_eq!(
            settings.set_app_rule("one-more.exe", pin(&["translate"])),
            Err("tooManyAppRules")
        );
        // Changing an existing one still works.
        settings
            .set_app_rule("app0.exe", pin(&["explain"]))
            .unwrap();
        settings.reset_app_rule("APP0.EXE");
        assert!(!settings.app_rules.contains_key("app0.exe"));
    }

    #[test]
    fn saved_rules_keep_only_the_differences_from_the_preset() {
        let mut settings = Settings::default();
        let mut outlook = preset_rule("OUTLOOK.EXE");
        settings
            .save_app_rule("OUTLOOK.EXE", outlook, vec!["rewrite".into()])
            .unwrap();
        assert!(
            settings.app_rules.is_empty(),
            "same as shipped: nothing stored"
        );
        outlook.blocked = true;
        settings
            .save_app_rule("OUTLOOK.EXE", outlook, vec!["rewrite".into()])
            .unwrap();
        assert_eq!(
            settings.app_rules["outlook.exe"],
            AppRuleOverride {
                blocked: Some(true),
                ..AppRuleOverride::default()
            }
        );
        // Unknown apps compare with the unknown-app default.
        settings
            .save_app_rule("new.exe", AppRule::UNKNOWN, vec!["explain".into()])
            .unwrap();
        assert_eq!(
            settings.app_rules["new.exe"].pinned_commands.as_deref(),
            Some(&["explain".to_owned()][..])
        );
        assert!(crate::app_rules::builtin_app_presets::find("new.exe").is_none());
    }

    #[test]
    fn stored_entries_are_cleaned() {
        let mut settings = Settings::default();
        settings
            .app_rules
            .insert("Zalo.exe".into(), pin(&["translate"]));
        settings
            .app_rules
            .insert("ok.exe".into(), pin(&["translate"]));
        settings
            .app_rules
            .insert("empty.exe".into(), AppRuleOverride::default());
        let many: Vec<String> = (0..12).map(|i| format!("c{}", i % 11)).collect();
        settings.app_rules.insert("pins.exe".into(), pin(&[]));
        settings
            .app_rules
            .get_mut("pins.exe")
            .unwrap()
            .pinned_commands = Some(many);
        settings.clean_app_rules();
        assert_eq!(
            settings.app_rules.keys().collect::<Vec<_>>(),
            ["ok.exe", "pins.exe"]
        );
        let pins = settings.app_rules["pins.exe"]
            .pinned_commands
            .as_ref()
            .unwrap();
        assert_eq!(pins.len(), MAX_PINNED);
        assert_eq!(pins[0], "c0");
    }
}
