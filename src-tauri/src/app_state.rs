//! Long-lived services: the settings store and the HTTP clients. Managed from the start but
//! filled in `setup` (the app data path is known only then), so users check availability.

use std::path::PathBuf;
use std::sync::OnceLock;

use askanywhere_core::providers::http_client_policy::{self, HttpClient};
use askanywhere_core::settings::SettingsStore;
use askanywhere_platform::windows::durable_file_replace;

#[derive(Default)]
pub struct AppServices {
    settings: OnceLock<SettingsStore>,
    /// Remote providers (system proxy applies).
    http: OnceLock<HttpClient>,
    /// Providers on this machine (never through a proxy).
    http_loopback: OnceLock<HttpClient>,
}

impl AppServices {
    pub fn init(&self, settings_path: PathBuf) {
        let _ = self.settings.set(SettingsStore::open(
            settings_path,
            durable_file_replace::replace,
        ));
        for (client, loopback) in [(&self.http, false), (&self.http_loopback, true)] {
            match http_client_policy::build_client(loopback) {
                Ok(built) => {
                    let _ = client.set(built);
                }
                // TLS setup failing is not expected; requests then report "connect".
                Err(e) => {
                    tracing::error!(error = %e.without_url(), loopback, "HTTP client unavailable")
                }
            }
        }
    }

    pub fn settings(&self) -> Option<&SettingsStore> {
        self.settings.get()
    }

    /// The client for a provider on this machine (`loopback`) or elsewhere.
    pub fn http(&self, loopback: bool) -> Option<&HttpClient> {
        if loopback {
            self.http_loopback.get()
        } else {
            self.http.get()
        }
    }

    /// Whether the AI may be told the app name (default on while settings are unknown).
    pub fn share_app_name(&self) -> bool {
        self.settings().is_none_or(|s| s.get().share_app_name)
    }

    pub fn close_on_blur(&self) -> bool {
        self.settings().is_some_and(|s| s.get().close_on_blur)
    }
}
