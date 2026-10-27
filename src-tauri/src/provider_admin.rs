//! Adding, editing, removing and testing providers (settings window only). Keys are
//! write-only: the window learns `hasKey`, never a key. A key belongs to one provider id and
//! endpoint-URL origin: changing the origin or removing the provider deletes the old key.

use std::io;

use askanywhere_core::providers::{ApiFormat, Provider};
use askanywhere_core::settings::{ProviderConfig, new_provider_id};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};

use crate::app_state::AppServices;
use crate::provider_setup::{self, KeyStore, key_name, saved_key};

/// A provider as the form edits it (`id` absent for a new one).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInput {
    id: Option<String>,
    name: String,
    api_format: ApiFormat,
    endpoint_url: String,
    /// The default model, one of `models`.
    model: String,
    /// Every model of the provider (absent: the default alone).
    #[serde(default)]
    models: Vec<String>,
    streaming: bool,
    first_token_timeout_secs: u32,
    max_tokens: u32,
}

/// What happens to the saved key. No `Debug`: `Replace` holds the key.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum KeyInput {
    Keep,
    Replace {
        value: String,
    },
    /// For servers that need no key.
    Clear,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderView {
    id: String,
    name: String,
    api_format: ApiFormat,
    endpoint_url: String,
    model: String,
    models: Vec<String>,
    streaming: bool,
    first_token_timeout_secs: u32,
    max_tokens: u32,
    has_key: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersView {
    providers: Vec<ProviderView>,
    default_id: Option<String>,
    /// Settings file unusable: nothing can be saved until it is reset.
    read_only: bool,
}

pub fn list(services: &AppServices, keys: &KeyStore) -> ProvidersView {
    let Some(settings) = services.settings() else {
        return ProvidersView {
            providers: Vec::new(),
            default_id: None,
            read_only: true,
        };
    };
    let current = settings.get();
    let providers = current
        .providers
        .iter()
        .map(|p| ProviderView {
            id: p.id.clone(),
            name: p.name.clone(),
            api_format: p.api_format,
            endpoint_url: p.endpoint_url.clone(),
            model: p.model.clone(),
            models: p.models.clone(),
            streaming: p.streaming,
            first_token_timeout_secs: p.first_token_timeout_secs,
            max_tokens: p.max_tokens,
            has_key: matches!(saved_key(keys, p), Ok(Some(_))),
        })
        .collect();
    ProvidersView {
        providers,
        default_id: current.default_provider().map(|p| p.id.clone()),
        read_only: settings.read_only().is_some(),
    }
}

/// Saves `input` and applies `key`; returns the provider id. Errors are codes the window
/// translates.
pub fn upsert(
    services: &AppServices,
    keys: &KeyStore,
    input: ProviderInput,
    key: KeyInput,
) -> Result<String, &'static str> {
    let settings = services.settings().ok_or("settingsUnavailable")?;
    if settings.read_only().is_some() {
        return Err("readOnly");
    }
    let old = input
        .id
        .as_deref()
        .and_then(|id| settings.get().provider(id).cloned());
    let config = config_of(input, old.as_ref().map(|p| p.id.clone()))?;
    let name = key_name(&config).map_err(|_| "invalidUrl")?;
    if matches!(&key, KeyInput::Replace { value } if value.trim().is_empty()) {
        return Err("keyMissing");
    }
    let (id, format) = (config.id.clone(), config.api_format);
    // Settings first: a failed write must not leave a key behind for a provider that was
    // never saved.
    settings
        .update(|s| s.upsert_provider(config))
        .map_err(|e| {
            tracing::warn!(error = %e, "provider settings not saved");
            "notSaved"
        })?;
    // The key of the old origin must never travel to the new one: drop it.
    if let Some(old_name) = old.and_then(|p| key_name(&p).ok()).filter(|n| *n != name) {
        forget_key(keys, &old_name);
    }
    match key {
        KeyInput::Keep => {}
        KeyInput::Replace { value } => {
            let value = SecretString::from(value.trim().to_owned());
            (keys.save)(&name, &value).map_err(|e| key_error(&e))?;
        }
        KeyInput::Clear => (keys.delete)(&name).map_err(|e| key_error(&e))?,
    }
    tracing::info!(?format, "provider saved");
    Ok(id)
}

/// Removes provider `id` and its key.
pub fn delete(services: &AppServices, keys: &KeyStore, id: &str) -> Result<(), &'static str> {
    let settings = services.settings().ok_or("settingsUnavailable")?;
    if settings.read_only().is_some() {
        return Err("readOnly");
    }
    let mut removed = None;
    settings
        .update(|s| removed = s.remove_provider(id))
        .map_err(|e| {
            tracing::warn!(error = %e, "provider not removed");
            "notSaved"
        })?;
    if let Some(name) = removed.and_then(|p| key_name(&p).ok()) {
        forget_key(keys, &name);
    }
    tracing::info!("provider removed");
    Ok(())
}

pub fn set_default(services: &AppServices, id: &str) -> Result<(), &'static str> {
    let settings = services.settings().ok_or("settingsUnavailable")?;
    if settings.read_only().is_some() {
        return Err("readOnly");
    }
    if settings.get().provider(id).is_none() {
        return Err("unknownProvider");
    }
    settings
        .update(|s| s.default_provider = Some(id.to_owned()))
        .map(|_| ())
        .map_err(|_| "notSaved")
}

/// The provider Test connection sends its request with, from the form's (maybe unsaved)
/// values: checked like a save (a model is required).
pub fn connection_test(
    services: &AppServices,
    keys: &KeyStore,
    input: ProviderInput,
    key: KeyInput,
) -> Result<Provider, &'static str> {
    let existing = input.id.as_deref().and_then(|id| {
        services
            .settings()?
            .get()
            .provider(id)
            .map(|p| p.id.clone())
    });
    let saved = existing.is_some();
    let config = config_of(input, existing)?;
    let api_key = test_key(keys, &config, saved, key).map_err(|e| key_error(&e))?;
    provider_setup::build(services, &config, &config.model, api_key).map_err(|_| "invalidUrl")
}

/// The user confirmed replacing an unusable settings file with defaults (the last good
/// version stays in `settings.json.bak`). Keys of the providers it drops are removed.
pub fn reset_settings(services: &AppServices, keys: &KeyStore) -> Result<(), &'static str> {
    let settings = services.settings().ok_or("settingsUnavailable")?;
    let dropped: Vec<String> = settings
        .get()
        .providers
        .iter()
        .filter_map(|p| key_name(p).ok())
        .collect();
    settings.reset().map_err(|e| {
        tracing::warn!(error = %e, "settings reset failed");
        "notSaved"
    })?;
    for name in &dropped {
        forget_key(keys, name);
    }
    tracing::info!("settings reset to defaults");
    Ok(())
}

/// At start: deletes the keys of the providers of earlier builds that the settings file
/// held (dropped on reading, see `askanywhere_core::settings`), then rewrites the file
/// without them. Nothing happens while the file is read-only.
pub fn forget_dropped_providers(services: &AppServices, keys: &KeyStore) {
    let Some(settings) = services.settings() else {
        return;
    };
    let current = settings.get();
    let dropped = current.dropped_providers();
    if dropped.is_empty() || settings.read_only().is_some() {
        return;
    }
    for name in dropped.iter().filter_map(|p| p.key_name.as_deref()) {
        forget_key(keys, name);
    }
    match settings.update(|s| s.clear_dropped_providers()) {
        Ok(_) => tracing::info!(
            count = dropped.len(),
            "providers of an earlier build removed"
        ),
        Err(e) => tracing::warn!(error = %e, "settings without earlier providers not saved"),
    }
}

/// Key for a test: a typed key, none, or (`Keep`) the key saved for this same provider at
/// this same origin, so a changed URL never receives the old key.
fn test_key(
    keys: &KeyStore,
    config: &ProviderConfig,
    saved: bool,
    key: KeyInput,
) -> io::Result<Option<SecretString>> {
    match key {
        KeyInput::Replace { value } if !value.trim().is_empty() => {
            Ok(Some(SecretString::from(value.trim().to_owned())))
        }
        KeyInput::Replace { .. } | KeyInput::Clear => Ok(None),
        KeyInput::Keep if saved => saved_key(keys, config),
        KeyInput::Keep => Ok(None),
    }
}

/// Checked config; `id` is the existing provider's, or a fresh one (the window never picks
/// ids: they are part of credential names).
fn config_of(input: ProviderInput, id: Option<String>) -> Result<ProviderConfig, &'static str> {
    ProviderConfig {
        models: input.models,
        streaming: input.streaming,
        first_token_timeout_secs: input.first_token_timeout_secs,
        max_tokens: input.max_tokens,
        ..ProviderConfig::new(
            id.unwrap_or_else(new_provider_id),
            input.name,
            input.api_format,
            input.endpoint_url,
            input.model,
        )
    }
    .normalized()
}

fn key_error(error: &io::Error) -> &'static str {
    tracing::warn!(kind = ?error.kind(), "API key store failed");
    "keyNotSaved"
}

fn forget_key(keys: &KeyStore, name: &str) {
    if let Err(e) = (keys.delete)(name) {
        tracing::warn!(kind = ?e.kind(), "old API key not removed");
    }
}

#[cfg(test)]
#[path = "provider_admin_tests.rs"]
mod tests;
