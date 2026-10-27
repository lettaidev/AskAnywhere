//! Building the AI provider for a request: settings (the command's own provider, else the
//! default one) plus the API key saved for that provider's endpoint-URL origin. Also the short
//! status the popup shows when nothing is set up. Changing providers lives in
//! `provider_admin` (settings window only).

use askanywhere_core::providers::http_client_policy::{
    UrlError, check_endpoint_url, is_loopback, origin,
};
use askanywhere_core::providers::{Provider, ProviderSpec, api_key_name};
use askanywhere_core::settings::{ModelPick, ProviderConfig};
use askanywhere_platform::windows::credential_store;
use secrecy::SecretString;
use serde::Serialize;
use std::io;

use crate::app_state::AppServices;
use crate::session_view::SessionError;

/// What the popup needs to know (no URLs, no key).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    configured: bool,
    /// The default provider and its default model (what "Auto" uses for a typed prompt).
    name: Option<String>,
    model: Option<String>,
    /// Every model of every provider, in Settings order: the popup's model picker.
    choices: Vec<ModelChoice>,
    /// The model last picked in the popup, while it is still listed: new popups start on it.
    saved_pick: Option<ModelPick>,
    /// Settings file unusable: nothing can be saved until it is reset (settings window).
    read_only: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoice {
    provider_id: String,
    provider_name: String,
    model: String,
}

pub fn status(services: &AppServices) -> ProviderStatus {
    let settings = services.settings();
    let current = settings.map(|s| s.get());
    let provider = current
        .as_ref()
        .and_then(|s| s.resolve(None))
        .map(|(p, model)| (p.name.clone(), model.to_owned()));
    let choices = current
        .iter()
        .flat_map(|s| &s.providers)
        .flat_map(|p| {
            p.models.iter().map(|model| ModelChoice {
                provider_id: p.id.clone(),
                provider_name: p.name.clone(),
                model: model.clone(),
            })
        })
        .collect();
    ProviderStatus {
        configured: provider.is_some(),
        name: provider.as_ref().map(|(name, _)| name.clone()),
        model: provider.map(|(_, model)| model),
        choices,
        saved_pick: current.as_ref().and_then(|s| s.saved_pick().cloned()),
        read_only: settings.is_none_or(|s| s.read_only().is_some()),
    }
}

/// The provider for a request of `command` (`None`: typed prompt), from the current
/// settings: a change applies to the next request without restart. The popup's `pick`
/// wins over the command's and the default choice. Also returns the model's name.
pub fn provider(
    services: &AppServices,
    command: Option<&str>,
    pick: Option<&ModelPick>,
) -> Result<(Provider, String), SessionError> {
    let settings = services
        .settings()
        .ok_or(SessionError::app("noProvider"))?
        .get();
    let (config, model) = settings
        .resolve_with_pick(command, pick)
        .map_err(SessionError::app)?
        .ok_or(SessionError::app("noProvider"))?;
    let api_key = saved_key(&CREDENTIAL_MANAGER, config).map_err(|e| {
        tracing::warn!(kind = ?e.kind(), "API key could not be read");
        SessionError::app("keyUnavailable")
    })?;
    build(services, config, model, api_key)
        .map(|provider| (provider, model.to_owned()))
        .map_err(|_| SessionError::app("invalidUrl"))
}

/// A provider for `config` with `model` and `api_key` (also used by Test connection on
/// unsaved settings). `Err` also when the HTTP client is unavailable.
pub fn build(
    services: &AppServices,
    config: &ProviderConfig,
    model: &str,
    api_key: Option<SecretString>,
) -> Result<Provider, UrlError> {
    let url = check_endpoint_url(&config.endpoint_url)?;
    let http = services
        .http(is_loopback(&url))
        .ok_or(UrlError::Invalid)?
        .clone();
    let spec = ProviderSpec {
        format: config.api_format,
        endpoint_url: config.endpoint_url.clone(),
        model: model.to_owned(),
        api_key,
        streaming: config.streaming,
        timeouts: config.timeouts(),
        max_tokens: config.max_tokens,
    };
    Provider::new(http, spec)
}

/// Credential name of `config`'s key: its id and endpoint-URL origin.
pub fn key_name(config: &ProviderConfig) -> Result<String, UrlError> {
    Ok(api_key_name(
        &config.id,
        &origin(&check_endpoint_url(&config.endpoint_url)?),
    ))
}

/// Where API keys live: Windows Credential Manager in the app, a map in tests.
#[derive(Clone, Copy)]
pub struct KeyStore {
    pub load: fn(&str) -> io::Result<Option<SecretString>>,
    pub save: fn(&str, &SecretString) -> io::Result<()>,
    /// Not having the key is fine.
    pub delete: fn(&str) -> io::Result<()>,
}

pub const CREDENTIAL_MANAGER: KeyStore = KeyStore {
    load: credential_store::load,
    save: credential_store::save,
    delete: credential_store::delete,
};

/// The key saved for `config` (none for an unusable URL: it is never sent anywhere).
pub fn saved_key(keys: &KeyStore, config: &ProviderConfig) -> io::Result<Option<SecretString>> {
    match key_name(config) {
        Ok(name) => (keys.load)(&name),
        Err(_) => Ok(None),
    }
}
