//! Providers saved by builds before complete endpoint URLs (a `base_url` the app appended an
//! API path to, or the single `provider` of the earliest builds) are not converted: the user
//! enters each provider again by hand. Reading such a file drops them with every reference
//! to them, and keeps their API keys' credential names in [`Settings::dropped_providers`] so
//! the app can delete the keys of its own settings file (never of an imported one).

use serde_json::Value;

use super::settings_schema::{DroppedProvider, Settings};
use crate::providers::api_key_name;
use crate::providers::http_client_policy::{check_endpoint_url, origin};

/// First `schema_version` with endpoint URLs: providers of such files are never dropped (a
/// broken entry makes the whole file unreadable, as for any other damage).
const ENDPOINT_URL_SCHEMA: u64 = 2;

/// [`Settings`] from a parsed `settings.json` or export, without providers of earlier builds.
pub fn settings_from_value(mut value: Value) -> Result<Settings, serde_json::Error> {
    let mut dropped = Vec::new();
    let earlier = value
        .get("schema_version")
        .and_then(Value::as_u64)
        .is_none_or(|version| version < ENDPOINT_URL_SCHEMA);
    if let Some(object) = value.as_object_mut().filter(|_| earlier) {
        if let Some(old) = object.remove("provider").filter(|old| !old.is_null()) {
            dropped.push(old);
        }
        if let Some(Value::Array(providers)) = object.get_mut("providers") {
            let (old, current): (Vec<Value>, Vec<Value>) =
                providers.drain(..).partition(is_base_url_provider);
            *providers = current;
            dropped.extend(old);
        }
    }
    let mut settings: Settings = serde_json::from_value(value)?;
    for old in &dropped {
        let id = old.get("id").and_then(Value::as_str);
        // A provider still listed under the same id is not the dropped one: its references
        // and key stay.
        if id.is_some_and(|id| settings.provider(id).is_some()) {
            continue;
        }
        if let Some(id) = id {
            settings.forget_provider(id);
        }
        settings.add_dropped_provider(DroppedProvider {
            key_name: key_name(old),
        });
    }
    Ok(settings)
}

fn is_base_url_provider(entry: &Value) -> bool {
    entry.get("base_url").is_some() && entry.get("endpoint_url").is_none()
}

/// The credential name its key was saved under: its id and its base URL's origin.
fn key_name(old: &Value) -> Option<String> {
    let id = old.get("id")?.as_str()?;
    let url = check_endpoint_url(old.get("base_url")?.as_str()?).ok()?;
    Some(api_key_name(id, &origin(&url)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ModelPick;

    #[test]
    fn base_url_providers_are_dropped_with_their_references() {
        let json = serde_json::json!({
            "schema_version": 1,
            "providers": [
                {"id": "old", "name": "Old", "api_format": "anthropic",
                 "base_url": "https://api.example.com/anthropic", "model": "flash"},
                {"id": "bad", "name": "Bad", "api_format": "openai",
                 "base_url": "not a url", "model": "m"},
                {"id": "new", "name": "New", "api_format": "openai",
                 "endpoint_url": "http://localhost:11434/v1/chat/completions", "model": "llama"}
            ],
            "default_provider": "old",
            "command_models": {
                "translate": {"provider_id": "old", "model": "flash"},
                "explain": {"provider_id": "new"}
            },
            "popup_model": {"provider_id": "old", "model": "flash"},
            "close_on_blur": true
        });
        let settings = settings_from_value(json).unwrap();
        assert_eq!(settings.providers.len(), 1);
        assert_eq!(settings.providers[0].id, "new");
        assert_eq!(settings.default_provider.as_deref(), Some("new"));
        assert!(!settings.command_models.contains_key("translate"));
        assert!(settings.command_models.contains_key("explain"));
        assert_eq!(settings.popup_model, None);
        assert!(settings.close_on_blur);
        assert_eq!(
            settings.dropped_providers(),
            [
                DroppedProvider {
                    key_name: Some("AskAnywhere/api-key/old/https://api.example.com:443".into())
                },
                DroppedProvider { key_name: None },
            ]
        );
        // Never written back.
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved["providers"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn the_earliest_single_provider_is_dropped() {
        let json = serde_json::json!({
            "schema_version": 1,
            "provider": {"id": "default", "base_url": "http://localhost:1234/v1", "model": "m"},
        });
        let mut settings = settings_from_value(json).unwrap();
        assert!(settings.providers.is_empty());
        assert_eq!(
            settings.dropped_providers(),
            [DroppedProvider {
                key_name: Some("AskAnywhere/api-key/default/http://localhost:1234".into())
            }]
        );
        settings.clear_dropped_providers();
        assert!(settings.dropped_providers().is_empty());
    }

    #[test]
    fn a_listed_provider_with_the_same_id_keeps_its_key_and_references() {
        let json = serde_json::json!({
            "provider": {"id": "a", "base_url": "https://x.example.com", "model": "m"},
            "providers": [{"id": "a", "name": "A", "api_format": "openai",
                "endpoint_url": "https://x.example.com/v1/chat/completions", "model": "m"}],
            "popup_model": {"provider_id": "a", "model": "m"},
        });
        let settings = settings_from_value(json).unwrap();
        assert!(settings.dropped_providers().is_empty());
        assert_eq!(
            settings.popup_model,
            Some(ModelPick {
                provider_id: "a".into(),
                model: "m".into()
            })
        );
    }

    #[test]
    fn a_base_url_entry_in_a_current_file_is_damage_not_an_earlier_provider() {
        let json = serde_json::json!({
            "schema_version": 2,
            "providers": [{"id": "a", "name": "A", "api_format": "openai",
                "base_url": "https://x.example.com/v1", "model": "m"}]
        });
        assert!(settings_from_value(json).is_err());
    }

    #[test]
    fn other_broken_providers_still_fail_the_file() {
        let json = serde_json::json!({
            "providers": [{"id": "a", "name": "A", "api_format": "openai", "model": "m"}]
        });
        assert!(settings_from_value(json).is_err());
    }
}
