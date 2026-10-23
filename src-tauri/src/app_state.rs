//! Long-lived services: the settings store, the history store and the HTTP clients. Managed
//! from the start but filled in `setup` (the app data paths are known only then), so users
//! check availability.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use askanywhere_core::history::HistoryStore;
use askanywhere_core::providers::http_client_policy::{self, HttpClient};
use askanywhere_core::settings::SettingsStore;
use askanywhere_platform::windows::durable_file_replace;

#[derive(Default)]
pub struct AppServices {
    settings: OnceLock<SettingsStore>,
    /// Encrypted answer history (used only while the setting is on).
    history: OnceLock<HistoryStore>,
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

    /// Opens the history store in the (non-roaming) local data folder `dir`.
    pub fn init_history(&self, dir: &Path) {
        let _ = self.history.set(crate::answer_history::open_store(dir));
    }

    pub fn history(&self) -> Option<&HistoryStore> {
        self.history.get()
    }

    /// The user keeps a history of answers.
    pub fn history_enabled(&self) -> bool {
        self.settings().is_some_and(|s| s.get().history_enabled)
    }

    /// The client for a provider on this machine (`loopback`) or elsewhere.
    pub fn http(&self, loopback: bool) -> Option<&HttpClient> {
        if loopback {
            self.http_loopback.get()
        } else {
            self.http.get()
        }
    }

    pub fn close_on_blur(&self) -> bool {
        self.settings().is_some_and(|s| s.get().close_on_blur)
    }

    /// What a new request needs from settings (shipped defaults while settings are unknown).
    pub fn request_options(&self) -> RequestOptions {
        let settings = self.settings().map(SettingsStore::get).unwrap_or_default();
        RequestOptions {
            share_app_name: settings.share_app_name,
            rules: settings.ai_rules().to_owned(),
        }
    }

    /// Longest selection kept, in characters.
    pub fn max_input_chars(&self) -> usize {
        self.settings()
            .map(SettingsStore::get)
            .unwrap_or_default()
            .max_input_chars()
    }
}

/// Settings a request is built with.
pub struct RequestOptions {
    /// Tell the AI the app name.
    pub share_app_name: bool,
    /// Rules before every command.
    pub rules: String,
}
