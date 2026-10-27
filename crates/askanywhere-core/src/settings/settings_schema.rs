//! `settings.json` schema. New optional fields get serde defaults (no migration framework);
//! `schema_version` changes only for incompatible changes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::provider_config::{CommandModelRef, ModelPick, ProviderConfig};
use crate::app_rules::AppRuleOverrides;
use crate::builtin_commands::DEFAULT_RULES;
use crate::command_catalog::CommandEntry;
use crate::providers::ApiFormat;
use crate::text_limits::{DEFAULT_MAX_INPUT_CHARS, MAX_INPUT_CHARS_RANGE};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_RULES_CHARS: usize = 4_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    /// Configured AI providers (keys live in the OS credential store, never here).
    pub providers: Vec<ProviderConfig>,
    /// Id of the provider used unless a command names its own.
    pub default_provider: Option<String>,
    /// Per-command provider/model, by command id.
    pub command_models: BTreeMap<String, CommandModelRef>,
    /// The user's command list (see `command_catalog`); empty = the built-ins as shipped.
    pub commands: Vec<CommandEntry>,
    /// Rules sent before every command; `None`: the shipped ones.
    pub ai_rules: Option<String>,
    /// Main hotkey ("Ctrl+Alt+Space"); `None`: the default.
    pub hotkey: Option<String>,
    /// Screen-area hotkey ("Ctrl+Alt+S"); `None`: the default.
    pub screen_hotkey: Option<String>,
    /// The model last picked in the popup; every new popup starts on it (`None`: Auto). Not
    /// imported: provider ids change on import.
    #[serde(with = "super::provider_config::stored_pick")]
    pub popup_model: Option<ModelPick>,
    pub language: UiLanguage,
    pub theme: UiTheme,
    /// Longest selection sent to the AI, in characters (longer ones are cut).
    pub max_input_chars: u32,
    /// Close the popup when it loses focus before a request was started.
    pub close_on_blur: bool,
    /// Tell the AI which app the text comes from (friendly app name only, never window
    /// titles or URLs).
    pub share_app_name: bool,
    /// The user's per-app rule changes, by lowercase exe name.
    pub app_rules: AppRuleOverrides,
    /// Read selections through UI Automation only, never by sending Ctrl+C (more private:
    /// nothing reaches clipboard history; fewer apps work).
    pub capture_uia_only: bool,
    /// Keep an encrypted local history of answers (off by default). Not imported: it is this
    /// PC's choice, and a file must never start storing the user's text.
    pub history_enabled: bool,
    /// The first-run guide was finished or closed. Not imported.
    pub onboarding_done: bool,
    /// Look for a new version at start and once a day (fetches only the public update
    /// manifest). Not imported: this PC's choice.
    pub update_check: bool,
    /// The single OpenAI-compatible provider of earlier builds: read once, moved into
    /// `providers` by [`Settings::upgrade`], never written back.
    #[serde(skip_serializing)]
    provider: Option<LegacyProvider>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct LegacyProvider {
    id: String,
    base_url: String,
    model: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            providers: Vec::new(),
            default_provider: None,
            command_models: BTreeMap::new(),
            commands: Vec::new(),
            ai_rules: None,
            hotkey: None,
            screen_hotkey: None,
            popup_model: None,
            language: UiLanguage::System,
            theme: UiTheme::System,
            max_input_chars: DEFAULT_MAX_INPUT_CHARS,
            close_on_blur: false,
            share_app_name: true,
            app_rules: AppRuleOverrides::new(),
            capture_uia_only: false,
            history_enabled: false,
            onboarding_done: false,
            update_check: true,
            provider: None,
        }
    }
}

/// Interface language; `System` follows the Windows display language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    System,
    Vi,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiTheme {
    System,
    Light,
    Dark,
}

impl Settings {
    /// The rules to send (the user's, or the shipped ones).
    pub fn ai_rules(&self) -> &str {
        self.ai_rules.as_deref().unwrap_or(DEFAULT_RULES)
    }

    /// Sets the rules; text equal to the shipped rules (or `None`) means "as shipped".
    pub fn set_ai_rules(&mut self, rules: Option<String>) -> Result<(), &'static str> {
        let rules = rules.map(|r| r.trim().to_owned());
        if rules
            .as_ref()
            .is_some_and(|r| r.chars().count() > MAX_RULES_CHARS)
        {
            return Err("rulesTooLong");
        }
        self.ai_rules = rules.filter(|r| r != DEFAULT_RULES);
        Ok(())
    }

    /// Selection limit in characters, kept in range whatever the file says.
    pub fn max_input_chars(&self) -> usize {
        let chars = self
            .max_input_chars
            .clamp(*MAX_INPUT_CHARS_RANGE.start(), *MAX_INPUT_CHARS_RANGE.end());
        usize::try_from(chars).unwrap_or(usize::MAX)
    }

    /// Converts fields of earlier builds (same provider id, so its saved key is still found)
    /// and drops per-app rules that fail the checks.
    pub fn upgrade(&mut self) {
        self.clean_app_rules();
        self.upgrade_legacy_provider();
        self.fill_model_lists();
    }

    /// Every provider lists its default model, plus each model a command names for it (a
    /// free-text choice of builds before model lists stays valid and shows in Settings). A
    /// named model that fails the checks or does not fit means the provider's default.
    fn fill_model_lists(&mut self) {
        for provider in &mut self.providers {
            provider.fill_models();
        }
        for choice in self.command_models.values_mut() {
            let provider = self
                .providers
                .iter_mut()
                .find(|p| p.id == choice.provider_id);
            if let (Some(provider), Some(model)) = (provider, choice.model.take()) {
                choice.model = provider.list_model(&model);
            }
        }
    }

    fn upgrade_legacy_provider(&mut self) {
        let Some(old) = self.provider.take() else {
            return;
        };
        if self.providers.iter().any(|p| p.id == old.id) {
            return;
        }
        let name = reqwest::Url::parse(&old.base_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "AI".to_owned());
        self.default_provider.get_or_insert_with(|| old.id.clone());
        self.providers.push(ProviderConfig::new(
            old.id,
            name,
            ApiFormat::OpenAiChat,
            old.base_url,
            old.model,
        ));
    }

    pub fn provider(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.id == id)
    }

    /// The chosen default, or the first provider when none is chosen (or it was removed).
    pub fn default_provider(&self) -> Option<&ProviderConfig> {
        self.default_provider
            .as_deref()
            .and_then(|id| self.provider(id))
            .or_else(|| self.providers.first())
    }

    /// Provider and model for a request of `command` (`None`: a typed prompt). A command's
    /// own choice wins while its provider exists.
    pub fn resolve(&self, command: Option<&str>) -> Option<(&ProviderConfig, &str)> {
        let chosen = command
            .and_then(|id| self.command_models.get(id))
            .and_then(|choice| {
                let provider = self.provider(&choice.provider_id)?;
                Some((provider, choice.model.as_deref().unwrap_or(&provider.model)))
            });
        chosen.or_else(|| self.default_provider().map(|p| (p, p.model.as_str())))
    }

    /// Like [`Settings::resolve`], but the popup's `pick` wins over every other choice.
    /// `Err` when the pick's provider or model is gone (settings changed meanwhile).
    pub fn resolve_with_pick<'a>(
        &'a self,
        command: Option<&str>,
        pick: Option<&'a ModelPick>,
    ) -> Result<Option<(&'a ProviderConfig, &'a str)>, &'static str> {
        let Some(pick) = pick else {
            return Ok(self.resolve(command));
        };
        let provider = self.listing(pick).ok_or("modelUnavailable")?;
        Ok(Some((provider, pick.model.as_str())))
    }

    /// The provider of `pick` while it still lists the picked model.
    fn listing(&self, pick: &ModelPick) -> Option<&ProviderConfig> {
        self.provider(&pick.provider_id)
            .filter(|p| p.has_model(&pick.model))
    }

    /// The saved popup pick while its provider still lists its model.
    pub fn saved_pick(&self) -> Option<&ModelPick> {
        self.popup_model
            .as_ref()
            .filter(|pick| self.listing(pick).is_some())
    }

    /// Saves the popup's pick (`None`: Auto). Refused when no provider lists its model.
    pub fn set_popup_model(&mut self, pick: Option<ModelPick>) -> Result<(), &'static str> {
        if pick.as_ref().is_some_and(|p| self.listing(p).is_none()) {
            return Err("modelUnavailable");
        }
        self.popup_model = pick;
        Ok(())
    }

    /// Forgets the saved popup pick once its provider or model is gone, so it never comes
    /// back when a model of the same name is added later.
    fn drop_stale_pick(&mut self) {
        if self.saved_pick().is_none() {
            self.popup_model = None;
        }
    }

    /// Adds `config`, or replaces the provider with its id. The first provider becomes the
    /// default. Commands that named a model the provider no longer lists use its default.
    pub fn upsert_provider(&mut self, config: ProviderConfig) {
        if self.default_provider().is_none() {
            self.default_provider = Some(config.id.clone());
        }
        for choice in self.command_models.values_mut() {
            let dropped = choice.provider_id == config.id
                && choice
                    .model
                    .as_deref()
                    .is_some_and(|m| !config.has_model(m));
            if dropped {
                choice.model = None;
            }
        }
        match self.providers.iter_mut().find(|p| p.id == config.id) {
            Some(existing) => *existing = config,
            None => self.providers.push(config),
        }
        self.drop_stale_pick();
    }

    /// Removes provider `id` and every command choice that names it.
    pub fn remove_provider(&mut self, id: &str) -> Option<ProviderConfig> {
        let index = self.providers.iter().position(|p| p.id == id)?;
        let removed = self.providers.remove(index);
        self.command_models
            .retain(|_, choice| choice.provider_id != id);
        if self.default_provider.as_deref() == Some(id) {
            self.default_provider = self.providers.first().map(|p| p.id.clone());
        }
        self.drop_stale_pick();
        Some(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(id: &str, model: &str) -> ProviderConfig {
        ProviderConfig::new(
            id.into(),
            id.into(),
            ApiFormat::OpenAiChat,
            "https://api.example.com/v1".into(),
            model.into(),
        )
    }

    #[test]
    fn earlier_single_provider_becomes_the_default() {
        let json = r#"{"schema_version":1,"provider":{"id":"default","base_url":"https://api.deepseek.com","model":"deepseek-flash"},"close_on_blur":true}"#;
        let mut settings: Settings = serde_json::from_str(json).unwrap();
        settings.upgrade();
        let (provider, model) = settings.resolve(None).unwrap();
        assert_eq!(provider.id, "default");
        assert_eq!(provider.name, "api.deepseek.com");
        assert_eq!(provider.api_format, ApiFormat::OpenAiChat);
        assert_eq!(model, "deepseek-flash");
        assert!(settings.close_on_blur);
        // Files from before the screen-area hotkey load with the default one.
        assert!(settings.screen_hotkey.is_none());
        // ... and with no saved popup model (Auto).
        assert!(settings.popup_model.is_none());
        let saved = serde_json::to_value(&settings).unwrap();
        assert!(saved.get("provider").is_none());
    }

    #[test]
    fn commands_use_their_own_provider_while_it_exists() {
        let mut settings = Settings::default();
        assert!(settings.resolve(None).is_none());
        settings.upsert_provider(provider("a", "model-a"));
        settings.upsert_provider(provider("b", "model-b"));
        assert_eq!(settings.default_provider.as_deref(), Some("a"));
        settings.command_models.insert(
            "translate".into(),
            CommandModelRef {
                provider_id: "b".into(),
                model: Some("big".into()),
            },
        );
        settings.command_models.insert(
            "summarize".into(),
            CommandModelRef {
                provider_id: "b".into(),
                model: None,
            },
        );
        let pick =
            |s: &Settings, c: Option<&str>| s.resolve(c).map(|(p, m)| (p.id.clone(), m.to_owned()));
        assert_eq!(
            pick(&settings, Some("translate")),
            Some(("b".into(), "big".into()))
        );
        assert_eq!(
            pick(&settings, Some("summarize")),
            Some(("b".into(), "model-b".into()))
        );
        assert_eq!(
            pick(&settings, Some("rewrite")),
            Some(("a".into(), "model-a".into()))
        );
        assert_eq!(pick(&settings, None), Some(("a".into(), "model-a".into())));

        settings.remove_provider("b");
        assert!(settings.command_models.is_empty());
        assert_eq!(
            pick(&settings, Some("translate")),
            Some(("a".into(), "model-a".into()))
        );
        settings.remove_provider("a");
        assert_eq!(settings.default_provider, None);
        assert!(settings.resolve(None).is_none());
    }

    #[test]
    fn files_before_model_lists_keep_their_models() {
        let json = r#"{"schema_version":1,
            "providers":[{"id":"a","name":"A","api_format":"openai","base_url":"https://x.com/v1","model":"flash"}],
            "command_models":{"translate":{"provider_id":"a","model":"pro"},"explain":{"provider_id":"a"},
                "rewrite":{"provider_id":"a","model":" mini "},"summarize":{"provider_id":"a","model":"LONG"}}}"#;
        let json = json.replace("LONG", &"x".repeat(201));
        let mut settings: Settings = serde_json::from_str(&json).unwrap();
        settings.upgrade();
        assert_eq!(settings.providers[0].models, ["flash", "mini", "pro"]);
        assert_eq!(
            settings.command_models["rewrite"].model.as_deref(),
            Some("mini")
        );
        // Too long to list: the provider's default.
        assert_eq!(settings.command_models["summarize"].model, None);
        assert_eq!(settings.command_models["explain"].model, None);
        let (_, model) = settings.resolve(Some("translate")).unwrap();
        assert_eq!(model, "pro");
        // Older builds still find the default model.
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved["providers"][0]["model"], "flash");
    }

    #[test]
    fn the_popup_pick_wins_while_its_model_is_listed() {
        let mut settings = Settings::default();
        settings.upsert_provider(provider("a", "model-a"));
        let mut b = provider("b", "model-b");
        b.models.push("big".into());
        settings.upsert_provider(b);
        settings.command_models.insert(
            "translate".into(),
            CommandModelRef {
                provider_id: "a".into(),
                model: None,
            },
        );
        let pick = |provider: &str, model: &str| ModelPick {
            provider_id: provider.into(),
            model: model.into(),
        };
        let used = |s: &Settings, c: Option<&str>, p: Option<&ModelPick>| {
            s.resolve_with_pick(c, p)
                .map(|r| r.map(|(p, m)| (p.id.clone(), m.to_owned())))
        };
        assert_eq!(
            used(&settings, Some("translate"), Some(&pick("b", "big"))),
            Ok(Some(("b".into(), "big".into())))
        );
        assert_eq!(
            used(&settings, Some("translate"), None),
            Ok(Some(("a".into(), "model-a".into())))
        );
        assert_eq!(
            used(&settings, None, Some(&pick("b", "other"))),
            Err("modelUnavailable")
        );
        assert_eq!(
            used(&settings, None, Some(&pick("gone", "big"))),
            Err("modelUnavailable")
        );
    }

    #[test]
    fn the_saved_pick_is_dropped_with_its_model_or_provider() {
        let mut settings = Settings::default();
        let mut a = provider("a", "flash");
        a.models.push("pro".into());
        settings.upsert_provider(a.clone());
        settings.upsert_provider(provider("b", "model-b"));
        let pick = |provider: &str, model: &str| ModelPick {
            provider_id: provider.into(),
            model: model.into(),
        };
        assert_eq!(
            settings.set_popup_model(Some(pick("a", "big"))),
            Err("modelUnavailable")
        );
        assert_eq!(settings.popup_model, None);
        settings.set_popup_model(Some(pick("a", "pro"))).unwrap();
        assert_eq!(settings.saved_pick(), Some(&pick("a", "pro")));
        // Another provider changing keeps it; its own model going drops it for good.
        settings.upsert_provider(provider("b", "model-b2"));
        assert_eq!(settings.saved_pick(), Some(&pick("a", "pro")));
        settings.upsert_provider(provider("a", "flash"));
        assert_eq!(settings.popup_model, None);
        settings.upsert_provider(a);
        assert_eq!(settings.saved_pick(), None);

        settings.popup_model = Some(pick("b", "model-b2"));
        settings.remove_provider("a");
        assert!(settings.saved_pick().is_some());
        settings.remove_provider("b");
        assert_eq!(settings.popup_model, None);
        // Auto is always accepted.
        assert_eq!(settings.set_popup_model(None), Ok(()));

        // A file edited by hand: never used, though still stored.
        settings.popup_model = Some(pick("gone", "x"));
        assert_eq!(settings.saved_pick(), None);
    }

    #[test]
    fn the_saved_pick_is_stored_with_the_file_s_own_key_style() {
        let settings = Settings {
            popup_model: Some(ModelPick {
                provider_id: "a".into(),
                model: "pro".into(),
            }),
            ..Settings::default()
        };
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(
            json["popup_model"],
            serde_json::json!({"provider_id": "a", "model": "pro"})
        );
        let back: Settings = serde_json::from_value(json).unwrap();
        assert_eq!(back.popup_model, settings.popup_model);
    }

    #[test]
    fn removing_a_model_sends_its_commands_to_the_default() {
        let mut settings = Settings::default();
        let mut a = provider("a", "flash");
        a.models.push("pro".into());
        settings.upsert_provider(a);
        for (command, model) in [("translate", "pro"), ("explain", "flash")] {
            settings.command_models.insert(
                command.into(),
                CommandModelRef {
                    provider_id: "a".into(),
                    model: Some(model.into()),
                },
            );
        }
        settings.upsert_provider(provider("a", "flash"));
        assert_eq!(settings.command_models["translate"].model, None);
        assert_eq!(
            settings.command_models["explain"].model.as_deref(),
            Some("flash")
        );
        assert_eq!(settings.resolve(Some("translate")).unwrap().1, "flash");
    }

    #[test]
    fn upsert_replaces_by_id_and_missing_default_falls_back() {
        let mut settings = Settings::default();
        settings.upsert_provider(provider("a", "one"));
        settings.upsert_provider(provider("a", "two"));
        assert_eq!(settings.providers.len(), 1);
        assert_eq!(settings.resolve(None).unwrap().1, "two");
        settings.default_provider = Some("gone".into());
        assert_eq!(settings.default_provider().unwrap().id, "a");
    }
}
