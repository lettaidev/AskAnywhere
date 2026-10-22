//! The single AI provider: building it for a request (settings + the API key saved for the
//! base URL's origin) and the temporary setup form shown by the popup when no provider is
//! set up (replaced by the settings window's provider form later). The popup can save a
//! key but never read one back.

use askanywhere_core::providers::http_client_policy::{
    UrlError, check_base_url, is_loopback, origin,
};
use askanywhere_core::providers::{OpenAiCompatible, Provider, Timeouts, api_key_name};
use askanywhere_core::settings::ProviderSettings;
use askanywhere_platform::windows::credential_store;
use secrecy::SecretString;
use serde::Serialize;

use crate::app_state::AppServices;
use crate::session_view::SessionError;

const PROVIDER_ID: &str = "default";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    configured: bool,
    base_url: Option<String>,
    model: Option<String>,
    has_key: bool,
    /// Settings file unusable: nothing can be saved until it is reset.
    read_only: bool,
}

pub fn status(services: &AppServices) -> ProviderStatus {
    let settings = services.settings();
    let provider = settings.and_then(|s| s.get().provider.clone());
    let has_key = provider
        .as_ref()
        .and_then(|p| key_name(&p.base_url).ok())
        .is_some_and(|name| matches!(credential_store::load(&name), Ok(Some(_))));
    ProviderStatus {
        configured: provider.is_some(),
        base_url: provider.as_ref().map(|p| p.base_url.clone()),
        model: provider.map(|p| p.model),
        has_key,
        read_only: settings.is_none_or(|s| s.read_only().is_some()),
    }
}

/// The provider for a request.
pub fn provider(services: &AppServices) -> Result<Provider, SessionError> {
    let settings = services.settings().ok_or(SessionError::app("noProvider"))?;
    let config = settings
        .get()
        .provider
        .clone()
        .ok_or(SessionError::app("noProvider"))?;
    let url = check_base_url(&config.base_url).map_err(|_| SessionError::app("invalidUrl"))?;
    let name = api_key_name(PROVIDER_ID, &origin(&url));
    let api_key = credential_store::load(&name).map_err(|e| {
        tracing::warn!(kind = ?e.kind(), "API key could not be read");
        SessionError::app("keyUnavailable")
    })?;
    let http = services
        .http(is_loopback(&url))
        .ok_or(SessionError::app("connect"))?
        .clone();
    let provider = OpenAiCompatible::new(
        http,
        &config.base_url,
        config.model,
        api_key,
        Timeouts::default(),
    )
    .map_err(|_| SessionError::app("invalidUrl"))?;
    Ok(Provider::OpenAiCompatible(provider))
}

/// Saves base URL + model, and the key if one was typed (an empty key keeps the saved one).
/// Errors are codes the popup translates.
pub fn save(
    services: &AppServices,
    base_url: &str,
    model: &str,
    api_key: Option<SecretString>,
) -> Result<(), &'static str> {
    let settings = services.settings().ok_or("settingsUnavailable")?;
    if settings.read_only().is_some() {
        return Err("readOnly");
    }
    let url = check_base_url(base_url).map_err(|e| match e {
        UrlError::InsecureRemote => "insecureUrl",
        UrlError::HasCredentials => "credentialsInUrl",
        UrlError::Invalid | UrlError::UnsupportedScheme => "invalidUrl",
    })?;
    let model = model.trim();
    if model.is_empty() {
        return Err("modelMissing");
    }
    if let Some(key) = api_key {
        credential_store::save(&api_key_name(PROVIDER_ID, &origin(&url)), &key).map_err(|e| {
            tracing::warn!(kind = ?e.kind(), "API key not saved");
            "keyNotSaved"
        })?;
    }
    let provider = ProviderSettings {
        id: PROVIDER_ID.to_owned(),
        base_url: url.as_str().trim_end_matches('/').to_owned(),
        model: model.to_owned(),
    };
    settings
        .update(|s| s.provider = Some(provider))
        .map_err(|e| {
            tracing::warn!(error = %e, "provider settings not saved");
            "notSaved"
        })?;
    tracing::info!(scheme = url.scheme(), "provider saved");
    Ok(())
}

/// The user confirmed replacing an unusable settings file with defaults (the last good
/// version stays in `settings.json.bak`).
pub fn reset_settings(services: &AppServices) -> Result<(), &'static str> {
    let settings = services.settings().ok_or("settingsUnavailable")?;
    settings.reset().map_err(|e| {
        tracing::warn!(error = %e, "settings reset failed");
        "notSaved"
    })?;
    tracing::info!("settings reset to defaults");
    Ok(())
}

fn key_name(base_url: &str) -> Result<String, UrlError> {
    Ok(api_key_name(
        PROVIDER_ID,
        &origin(&check_base_url(base_url)?),
    ))
}
