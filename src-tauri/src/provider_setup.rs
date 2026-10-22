//! Building the AI provider for a request: settings (the command's own provider, else the
//! default one) plus the API key saved for that provider's base-URL origin. Also the short
//! status the popup shows when nothing is set up. Changing providers lives in
//! `provider_admin` (settings window only).

use askanywhere_core::providers::http_client_policy::{
    UrlError, check_base_url, is_loopback, origin,
};
use askanywhere_core::providers::{Provider, ProviderSpec, api_key_name};
use askanywhere_core::settings::ProviderConfig;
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
    name: Option<String>,
    model: Option<String>,
    /// Settings file unusable: nothing can be saved until it is reset (settings window).
    read_only: bool,
}

pub fn status(services: &AppServices) -> ProviderStatus {
    let settings = services.settings();
    let current = settings.map(|s| s.get());
    let provider = current
        .as_ref()
        .and_then(|s| s.resolve(None))
        .map(|(p, model)| (p.name.clone(), model.to_owned()));
    ProviderStatus {
        configured: provider.is_some(),
        name: provider.as_ref().map(|(name, _)| name.clone()),
        model: provider.map(|(_, model)| model),
        read_only: settings.is_none_or(|s| s.read_only().is_some()),
    }
}

/// The provider for a request of `command` (`None`: typed prompt), from the current
/// settings: a change applies to the next request without restart.
pub fn provider(services: &AppServices, command: Option<&str>) -> Result<Provider, SessionError> {
    let settings = services
        .settings()
        .ok_or(SessionError::app("noProvider"))?
        .get();
    let (config, model) = settings
        .resolve(command)
        .ok_or(SessionError::app("noProvider"))?;
    let api_key = saved_key(&CREDENTIAL_MANAGER, config).map_err(|e| {
        tracing::warn!(kind = ?e.kind(), "API key could not be read");
        SessionError::app("keyUnavailable")
    })?;
    build(services, config, model, api_key).map_err(|_| SessionError::app("invalidUrl"))
}

/// A provider for `config` with `model` and `api_key` (also used by Test connection on
/// unsaved settings). `Err` also when the HTTP client is unavailable.
pub fn build(
    services: &AppServices,
    config: &ProviderConfig,
    model: &str,
    api_key: Option<SecretString>,
) -> Result<Provider, UrlError> {
    let url = check_base_url(&config.base_url)?;
    let http = services
        .http(is_loopback(&url))
        .ok_or(UrlError::Invalid)?
        .clone();
    let spec = ProviderSpec {
        format: config.api_format,
        base_url: config.base_url.clone(),
        model: model.to_owned(),
        api_key,
        streaming: config.streaming,
        timeouts: config.timeouts(),
        max_tokens: config.max_tokens,
    };
    Provider::new(http, spec)
}

/// Credential name of `config`'s key: its id and base-URL origin.
pub fn key_name(config: &ProviderConfig) -> Result<String, UrlError> {
    Ok(api_key_name(
        &config.id,
        &origin(&check_base_url(&config.base_url)?),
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
