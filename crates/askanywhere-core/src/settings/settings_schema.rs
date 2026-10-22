//! `settings.json` schema. New optional fields get serde defaults (no migration framework);
//! `schema_version` changes only for incompatible changes.

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    /// The AI provider; `None` until the user sets one up. Its API key lives in the OS
    /// credential store, never here.
    pub provider: Option<ProviderSettings>,
    /// Close the popup when it loses focus before a request was started.
    pub close_on_blur: bool,
    /// Tell the AI which app the text comes from (friendly app name only, never window
    /// titles or URLs).
    pub share_app_name: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            provider: None,
            close_on_blur: false,
            share_app_name: true,
        }
    }
}

/// An OpenAI-compatible endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderSettings {
    /// Stable id; part of the credential name of the provider's API key.
    pub id: String,
    /// API root, e.g. `https://api.openai.com/v1` (requests go to `{base_url}/chat/completions`).
    pub base_url: String,
    pub model: String,
}
