//! One configured AI provider. The same shape for every server, cloud or local: the API
//! format decides the protocol, the base URL where it goes. The API key is never here: it
//! lives in the OS credential store, bound to this provider's id and base-URL origin.

use std::fmt::Write;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::providers::http_client_policy::{UrlError, check_base_url};
use crate::providers::{ApiFormat, Timeouts};

pub const MAX_NAME_CHARS: usize = 60;
const MAX_MODEL_CHARS: usize = 200;
pub const FIRST_TOKEN_SECS: std::ops::RangeInclusive<u32> = 5..=600;
pub const MAX_TOKENS: std::ops::RangeInclusive<u32> = 16..=200_000;
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// Stable id; part of the credential name of the provider's API key.
    pub id: String,
    /// Shown to the user ("DeepSeek", "Ollama on this PC").
    pub name: String,
    pub api_format: ApiFormat,
    /// API root: `https://api.openai.com/v1` (OpenAI format, version included) or
    /// `https://api.anthropic.com` (Anthropic format, version not included).
    pub base_url: String,
    pub model: String,
    /// Stream answers as they are written (off: one reply at the end, for servers that do
    /// not stream well).
    #[serde(default = "streaming_default")]
    pub streaming: bool,
    /// Waiting time for the first sign of an answer (local models loading need more).
    #[serde(default = "first_token_default")]
    pub first_token_timeout_secs: u32,
    /// Output limit sent in the Anthropic format (reasoning counts against it).
    #[serde(default = "max_tokens_default")]
    pub max_tokens: u32,
}

/// A command's own provider (and model) instead of the default one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandModelRef {
    pub provider_id: String,
    /// `None`: the provider's own model.
    #[serde(default)]
    pub model: Option<String>,
}

fn streaming_default() -> bool {
    true
}

fn first_token_default() -> u32 {
    30
}

fn max_tokens_default() -> u32 {
    4096
}

impl ProviderConfig {
    /// Defaults for the optional fields.
    pub fn new(
        id: String,
        name: String,
        api_format: ApiFormat,
        base_url: String,
        model: String,
    ) -> Self {
        Self {
            id,
            name,
            api_format,
            base_url,
            model,
            streaming: streaming_default(),
            first_token_timeout_secs: first_token_default(),
            max_tokens: max_tokens_default(),
        }
    }

    pub fn timeouts(&self) -> Timeouts {
        Timeouts {
            first_token: Duration::from_secs(self.first_token_timeout_secs.into()),
            idle: IDLE_TIMEOUT,
        }
    }

    /// Trims the text fields (base URL without trailing `/`) and checks every field.
    /// Errors are codes the UI translates.
    pub fn normalized(mut self) -> Result<Self, &'static str> {
        self.name = self.name.trim().to_owned();
        self.model = self.model.trim().to_owned();
        if self.name.is_empty() {
            return Err("nameMissing");
        }
        if self.name.chars().count() > MAX_NAME_CHARS {
            return Err("nameTooLong");
        }
        if self.model.is_empty() || self.model.chars().count() > MAX_MODEL_CHARS {
            return Err("modelMissing");
        }
        let url = check_base_url(&self.base_url).map_err(|e| match e {
            UrlError::InsecureRemote => "insecureUrl",
            UrlError::HasCredentials => "credentialsInUrl",
            UrlError::Invalid | UrlError::UnsupportedScheme => "invalidUrl",
        })?;
        self.base_url = url.as_str().trim_end_matches('/').to_owned();
        if !FIRST_TOKEN_SECS.contains(&self.first_token_timeout_secs) {
            return Err("timeoutOutOfRange");
        }
        if !MAX_TOKENS.contains(&self.max_tokens) {
            return Err("maxTokensOutOfRange");
        }
        Ok(self)
    }
}

/// A fresh random provider id (16 hex characters).
pub fn new_provider_id() -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("OS random number generator unavailable");
    bytes
        .iter()
        .fold(String::with_capacity(16), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(base_url: &str) -> ProviderConfig {
        ProviderConfig::new(
            "p1".into(),
            "  DeepSeek ".into(),
            ApiFormat::AnthropicMessages,
            base_url.into(),
            " deepseek-flash ".into(),
        )
    }

    #[test]
    fn normalizes_and_validates() {
        let ok = config("https://api.deepseek.com/anthropic/")
            .normalized()
            .unwrap();
        assert_eq!(ok.name, "DeepSeek");
        assert_eq!(ok.model, "deepseek-flash");
        assert_eq!(ok.base_url, "https://api.deepseek.com/anthropic");
        assert!(config("http://localhost:11434/v1").normalized().is_ok());
        assert_eq!(
            config("http://example.com/v1").normalized(),
            Err("insecureUrl")
        );
        assert_eq!(
            config("https://u:p@example.com").normalized(),
            Err("credentialsInUrl")
        );
        assert_eq!(config("nope").normalized(), Err("invalidUrl"));
        let unnamed = ProviderConfig {
            name: " ".into(),
            ..config("https://x.com")
        };
        assert_eq!(unnamed.normalized(), Err("nameMissing"));
        let no_model = ProviderConfig {
            model: String::new(),
            ..config("https://x.com")
        };
        assert_eq!(no_model.normalized(), Err("modelMissing"));
        let tiny = ProviderConfig {
            max_tokens: 1,
            ..config("https://x.com")
        };
        assert_eq!(tiny.normalized(), Err("maxTokensOutOfRange"));
        let hasty = ProviderConfig {
            first_token_timeout_secs: 1,
            ..config("https://x.com")
        };
        assert_eq!(hasty.normalized(), Err("timeoutOutOfRange"));
    }

    #[test]
    fn optional_fields_default_when_missing() {
        let json = r#"{"id":"a","name":"Ollama","api_format":"openai","base_url":"http://localhost:11434/v1","model":"llama3.2"}"#;
        let config: ProviderConfig = serde_json::from_str(json).unwrap();
        assert!(config.streaming);
        assert_eq!(config.first_token_timeout_secs, 30);
        assert_eq!(config.max_tokens, 4096);
        assert_eq!(config.api_format, ApiFormat::OpenAiChat);
    }

    #[test]
    fn ids_are_random_hex() {
        let (a, b) = (new_provider_id(), new_provider_id());
        assert_eq!(a.len(), 16);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
