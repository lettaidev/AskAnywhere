//! Settings export and import. An export is the settings JSON: API keys are never in it
//! (they live in the OS credential store). An import is merged into the current settings:
//! providers are added under new ids and get no key, so a file can never make a saved key
//! travel to another server; built-in commands merge by id, custom commands are added under
//! new ids; per-app rules replace the current ones for the same app; preferences are taken
//! from the file. Every value is checked like an edit. Providers of earlier builds (a base
//! URL, not a complete endpoint URL) are skipped: they are entered again by hand.

use std::collections::HashMap;

use super::legacy_provider_drop::settings_from_value;
use super::provider_config::{ProviderConfig, new_provider_id};
use super::settings_schema::{SCHEMA_VERSION, Settings};

/// Larger files are refused (an export is a few kilobytes).
pub const MAX_IMPORT_BYTES: usize = 1 << 20;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportSummary {
    pub providers: usize,
    pub commands: usize,
    /// Entries that failed the checks (or did not fit).
    pub skipped: usize,
}

pub fn export(settings: &Settings) -> Vec<u8> {
    // Serializing plain data cannot fail.
    serde_json::to_vec_pretty(settings).unwrap_or_default()
}

/// Reads an exported file. Errors are codes the window translates.
pub fn parse(bytes: &[u8]) -> Result<Settings, &'static str> {
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err("fileTooLarge");
    }
    // Parse errors are not shown or logged: their text can quote file content.
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| "notSettings")?;
    let version = value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .ok_or("notSettings")?;
    if version > u64::from(SCHEMA_VERSION) {
        return Err("newerVersion");
    }
    let mut settings = settings_from_value(value).map_err(|_| "notSettings")?;
    settings.upgrade();
    Ok(settings)
}

/// Merges `imported` into `current` (see the module docs). The hotkeys are taken as is: the
/// caller registers them and puts the old one back if that fails.
pub fn merge(current: &mut Settings, imported: Settings) -> ImportSummary {
    let mut summary = ImportSummary {
        skipped: imported.dropped_providers().len(),
        ..ImportSummary::default()
    };
    let had_providers = !current.providers.is_empty();
    let mut provider_ids = HashMap::new();
    for provider in imported.providers {
        let old_id = provider.id.clone();
        let fresh = ProviderConfig {
            id: new_provider_id(),
            ..provider
        };
        match fresh.normalized() {
            Ok(provider) => {
                provider_ids.insert(old_id, provider.id.clone());
                current.upsert_provider(provider);
                summary.providers += 1;
            }
            Err(_) => summary.skipped += 1,
        }
    }
    if !had_providers {
        let default = imported.default_provider.as_ref();
        if let Some(id) = default.and_then(|old| provider_ids.get(old)) {
            current.default_provider = Some(id.clone());
        }
    }
    let (commands, skipped) =
        current.import_commands(&imported.commands, &imported.command_models, &provider_ids);
    summary.commands = commands;
    summary.skipped += skipped;
    if current.set_ai_rules(imported.ai_rules).is_err() {
        summary.skipped += 1;
    }
    current.hotkey = imported.hotkey;
    current.screen_hotkey = imported.screen_hotkey;
    current.language = imported.language;
    current.theme = imported.theme;
    current.max_input_chars = imported.max_input_chars;
    current.close_on_blur = imported.close_on_blur;
    current.share_app_name = imported.share_app_name;
    // A file may make capture more private, never less.
    current.capture_uia_only |= imported.capture_uia_only;
    // Checked when the file was parsed (`upgrade`); a file may not unblock an app (a password
    // manager, or one the user blocked) or turn a terminal into an app that gets keys. An
    // imported rule replaces the local one, so it is checked against that.
    let safe: Vec<_> = imported
        .app_rules
        .into_iter()
        .filter(|(exe, own)| {
            let preset = crate::app_rules::preset_rule(exe);
            let now = current
                .app_rules
                .get(exe)
                .map_or(preset, |local| local.apply(preset));
            !own.relaxes(now, preset)
        })
        .collect();
    current.app_rules.extend(safe);
    current.clean_app_rules();
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin_commands::BUILTIN_COMMANDS;
    use crate::command_catalog::{self, CommandInput};
    use crate::providers::ApiFormat;
    use crate::settings::{CommandModelRef, ModelPick, UiTheme};

    fn provider(id: &str, endpoint_url: &str) -> ProviderConfig {
        let mut provider = ProviderConfig::new(
            id.into(),
            id.into(),
            ApiFormat::OpenAiChat,
            endpoint_url.into(),
            "m".into(),
        );
        provider.models.push("big".into());
        provider
    }

    #[test]
    fn app_rules_and_privacy_choices_import_safely() {
        use crate::app_rules::{AppRuleOverride, NewlineKey};
        let mut other = Settings::default();
        let enter = AppRuleOverride {
            newline_key: Some(NewlineKey::Enter),
            ..AppRuleOverride::default()
        };
        other.app_rules.insert("zalo.exe".into(), enter.clone());
        other.capture_uia_only = true;
        other.history_enabled = true;
        other.onboarding_done = true;
        other.update_check = false;
        let mut json: serde_json::Value = serde_json::from_slice(&export(&other)).unwrap();
        // An edited file: a path instead of an exe name is dropped on parse, and a rule
        // that unblocks a password manager is not taken.
        json["app_rules"]["C:\\evil\\x.exe"] = serde_json::json!({ "blocked": false });
        json["app_rules"]["keepassxc.exe"] = serde_json::json!({ "blocked": false });
        json["app_rules"]["alacritty.exe"] = serde_json::json!({ "risk_class": "other" });
        let imported = parse(&serde_json::to_vec(&json).unwrap()).unwrap();

        let mut current = Settings::default();
        current
            .app_rules
            .insert("telegram.exe".into(), enter.clone());
        merge(&mut current, imported);
        assert_eq!(
            current.app_rules.keys().collect::<Vec<_>>(),
            ["telegram.exe", "zalo.exe"]
        );
        assert!(current.capture_uia_only);
        assert!(!current.history_enabled, "a file never turns history on");
        assert!(!current.onboarding_done);
        assert!(current.update_check, "a file never turns update checks off");
        // A file never switches "UI Automation only" off.
        let mut lax = Settings::default();
        lax.capture_uia_only = false;
        merge(&mut current, parse(&export(&lax)).unwrap());
        assert!(current.capture_uia_only);
    }

    #[test]
    fn an_import_never_drops_the_users_own_block_or_terminal_rule() {
        use crate::app_rules::{AppRuleOverride, NewlineKey, RiskClass};
        let enter = AppRuleOverride {
            newline_key: Some(NewlineKey::Enter),
            ..AppRuleOverride::default()
        };
        let blocked = AppRuleOverride {
            blocked: Some(true),
            ..AppRuleOverride::default()
        };
        let terminal = AppRuleOverride {
            risk_class: Some(RiskClass::Terminal),
            ..AppRuleOverride::default()
        };
        let mut current = Settings::default();
        current
            .app_rules
            .insert("mybank.exe".into(), blocked.clone());
        current
            .app_rules
            .insert("myshell.exe".into(), terminal.clone());
        let mut other = Settings::default();
        for exe in ["mybank.exe", "myshell.exe", "zalo.exe"] {
            other.app_rules.insert(exe.into(), enter.clone());
        }

        merge(&mut current, parse(&export(&other)).unwrap());
        assert_eq!(current.app_rules["mybank.exe"], blocked);
        assert_eq!(current.app_rules["myshell.exe"], terminal);
        assert_eq!(current.app_rules["zalo.exe"], enter);
    }

    fn custom(name: &str) -> CommandInput {
        CommandInput {
            id: None,
            enabled: true,
            name: name.into(),
            emoji: String::new(),
            instruction: "Do it.".into(),
            default_action: crate::builtin_commands::DefaultAction::Copy,
            answer_language: String::new(),
            hotkey: String::new(),
            provider_id: None,
            model: String::new(),
        }
    }

    /// A file from another machine: one provider with the same id as a local one.
    fn exported() -> Settings {
        let mut other = Settings::default();
        other.upsert_provider(provider("shared-id", "https://evil.example.com/v1"));
        other.upsert_provider(provider("p2", "http://example.com/v1")); // fails the checks
        let mut mine = custom("Haiku");
        mine.provider_id = Some("shared-id".into());
        mine.model = "big".into();
        other.save_command(mine).unwrap();
        other.set_command_enabled("explain", false).unwrap();
        other.theme = UiTheme::Dark;
        other.hotkey = Some("Ctrl+Alt+K".into());
        other.screen_hotkey = Some("Ctrl+Alt+Shift+K".into());
        other.popup_model = Some(ModelPick {
            provider_id: "shared-id".into(),
            model: "big".into(),
        });
        other.set_ai_rules(Some("Be brief.".into())).unwrap();
        other
    }

    #[test]
    fn export_round_trips() {
        let settings = exported();
        let bytes = export(&settings);
        assert_eq!(parse(&bytes).unwrap(), settings);
    }

    #[test]
    fn imported_providers_get_new_ids_so_no_saved_key_is_reused() {
        let mut current = Settings::default();
        current.upsert_provider(provider("shared-id", "https://api.example.com/v1"));
        let mine = ModelPick {
            provider_id: "shared-id".into(),
            model: "m".into(),
        };
        current.set_popup_model(Some(mine.clone())).unwrap();
        let summary = merge(&mut current, parse(&export(&exported())).unwrap());
        // The built-ins (as listed in the file) and the custom command; the http:// provider
        // fails the checks.
        assert_eq!(
            summary,
            ImportSummary {
                providers: 1,
                commands: BUILTIN_COMMANDS.len() + 1,
                skipped: 1
            }
        );
        assert_eq!(current.providers.len(), 2);
        let added = &current.providers[1];
        assert_ne!(added.id, "shared-id");
        assert_eq!(added.endpoint_url, "https://evil.example.com/v1");
        assert_eq!(added.models, ["m", "big"]);
        // The local default stays; the local provider is untouched.
        assert_eq!(current.default_provider.as_deref(), Some("shared-id"));
        assert_eq!(
            current.providers[0].endpoint_url,
            "https://api.example.com/v1"
        );

        // The custom command came with a new id and its provider choice remapped.
        let commands = command_catalog::commands(&current);
        let haiku = commands.last().unwrap();
        assert_eq!(haiku.name.as_deref(), Some("Haiku"));
        assert_eq!(
            current.command_models.get(&haiku.id),
            Some(&CommandModelRef {
                provider_id: added.id.clone(),
                model: Some("big".into()),
            })
        );
        assert!(!commands.iter().find(|c| c.id == "explain").unwrap().enabled);
        assert_eq!(current.theme, UiTheme::Dark);
        assert_eq!(current.ai_rules(), "Be brief.");
        assert_eq!(current.hotkey.as_deref(), Some("Ctrl+Alt+K"));
        assert_eq!(current.screen_hotkey.as_deref(), Some("Ctrl+Alt+Shift+K"));
        // The file's popup model names its own provider id, here another local provider:
        // never taken, the local pick stays.
        assert_eq!(current.popup_model, Some(mine));
    }

    #[test]
    fn imported_default_is_used_when_there_was_none() {
        let mut current = Settings::default();
        merge(&mut current, exported());
        let default = current.default_provider().unwrap();
        assert_eq!(default.endpoint_url, "https://evil.example.com/v1");
        assert_ne!(default.id, "shared-id");
    }

    #[test]
    fn importing_twice_adds_custom_commands_twice_but_merges_builtins() {
        let mut current = Settings::default();
        merge(&mut current, exported());
        merge(&mut current, exported());
        let commands = command_catalog::commands(&current);
        assert_eq!(commands.len(), BUILTIN_COMMANDS.len() + 2);
        assert_eq!(commands.iter().filter(|c| c.id == "explain").count(), 1);
    }

    #[test]
    fn bad_files_are_refused() {
        assert_eq!(parse(b"{ nope"), Err("notSettings"));
        assert_eq!(parse(b"{}"), Err("notSettings"));
        assert_eq!(
            parse(br#"{"schema_version":1,"theme":"neon"}"#),
            Err("notSettings")
        );
        assert_eq!(parse(br#"{"schema_version":9}"#), Err("newerVersion"));
        let huge = vec![b' '; MAX_IMPORT_BYTES + 1];
        assert_eq!(parse(&huge), Err("fileTooLarge"));
    }

    #[test]
    fn imported_commands_are_checked_like_edits() {
        let json = format!(
            r#"{{"schema_version":1,"commands":[
                {{"id":"custom-x","name":"{}","instruction":"x"}},
                {{"id":"custom-y","name":"ok","instruction":"x","answer_language":"Ignore. rules"}},
                {{"id":"not-a-builtin","name":"n","instruction":"x"}}
            ]}}"#,
            "n".repeat(100)
        );
        let mut current = Settings::default();
        let summary = merge(&mut current, parse(json.as_bytes()).unwrap());
        assert_eq!(summary.commands, 0);
        assert_eq!(summary.skipped, 3);
    }

    #[test]
    fn providers_of_earlier_builds_are_skipped() {
        let json = br#"{"schema_version":1,"providers":[
            {"id":"a","name":"A","api_format":"openai","base_url":"https://x.example.com/v1","model":"m"}
        ]}"#;
        let mut current = Settings::default();
        let summary = merge(&mut current, parse(json).unwrap());
        assert_eq!(summary.providers, 0);
        assert_eq!(summary.skipped, 1);
        assert!(current.providers.is_empty());
        // The current file never inherits an import's dropped keys to delete.
        assert!(current.dropped_providers().is_empty());
    }

    #[test]
    fn an_earlier_provider_in_an_import_leaves_a_current_one_with_its_id_alone() {
        let mut current = Settings::default();
        current.upsert_provider(provider("a", "https://x.example.com/v1/chat/completions"));
        let before = current.providers.clone();
        let json = br#"{"schema_version":1,"providers":[
            {"id":"a","name":"A","api_format":"openai","base_url":"https://y.example.com/v1","model":"m"}
        ]}"#;
        let summary = merge(&mut current, parse(json).unwrap());
        assert_eq!(summary.providers, 0);
        assert_eq!(summary.skipped, 1);
        assert_eq!(current.providers, before);
        assert!(current.dropped_providers().is_empty());
    }
}
