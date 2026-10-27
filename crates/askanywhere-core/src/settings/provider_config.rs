//! One configured AI provider, entered by hand. The same shape for every server, cloud or
//! local: the API format decides the protocol, the endpoint URL (complete, used as typed)
//! where it goes. The API key is never here: it lives in the OS credential store, bound to
//! this provider's id and endpoint-URL origin.

use std::fmt::Write;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::providers::http_client_policy::{UrlError, check_endpoint_url};
use crate::providers::{ApiFormat, Timeouts};

pub const MAX_NAME_CHARS: usize = 60;
const MAX_MODEL_CHARS: usize = 200;
/// Most models one provider lists.
pub const MAX_MODELS: usize = 50;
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
    /// The complete URL requests are sent to, path (and any query) included, e.g.
    /// `https://api.example.com/v1/chat/completions`. The API format never changes it.
    pub endpoint_url: String,
    /// The default model: used unless a command or the popup picks another one of `models`.
    pub model: String,
    /// Every model the user set up for this provider, `model` among them (files of earlier
    /// builds have none: [`ProviderConfig::fill_models`] adds `model`).
    #[serde(default)]
    pub models: Vec<String>,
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
    /// `None`: the provider's default model. Else one of the provider's `models`.
    #[serde(default)]
    pub model: Option<String>,
}

/// The model picked in the popup for its requests (overrides every other choice).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelPick {
    pub provider_id: String,
    pub model: String,
}

/// A saved [`ModelPick`] in `settings.json`: snake_case keys like the rest of the file (the
/// popup sends and receives camelCase).
pub(crate) mod stored_pick {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::ModelPick;

    #[derive(Serialize, Deserialize)]
    struct Stored {
        provider_id: String,
        model: String,
    }

    pub fn serialize<S: Serializer>(pick: &Option<ModelPick>, out: S) -> Result<S::Ok, S::Error> {
        let stored = pick.as_ref().map(|p| Stored {
            provider_id: p.provider_id.clone(),
            model: p.model.clone(),
        });
        stored.serialize(out)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<Option<ModelPick>, D::Error> {
        let stored = Option::<Stored>::deserialize(input)?;
        Ok(stored.map(|s| ModelPick {
            provider_id: s.provider_id,
            model: s.model,
        }))
    }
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
        endpoint_url: String,
        model: String,
    ) -> Self {
        Self {
            id,
            name,
            api_format,
            endpoint_url,
            models: vec![model.clone()],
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

    /// The provider offers `model` (its default or one of its list).
    pub fn has_model(&self, model: &str) -> bool {
        self.model == model || self.models.iter().any(|m| m == model)
    }

    /// Makes `models` hold the default model (first when missing), each name once, none
    /// empty. Untrimmed or overlong names are left to [`ProviderConfig::normalized`].
    pub fn fill_models(&mut self) {
        let mut models = Vec::with_capacity(self.models.len() + 1);
        if !self.models.contains(&self.model) {
            models.push(self.model.clone());
        }
        for model in self.models.drain(..) {
            if !model.is_empty() && !models.contains(&model) {
                models.push(model);
            }
        }
        self.models = models;
    }

    /// Lists `model` (trimmed) when it passes the checks and fits; returns the listed name.
    pub fn list_model(&mut self, model: &str) -> Option<String> {
        let model = model.trim();
        if model.is_empty() || model.chars().count() > MAX_MODEL_CHARS {
            return None;
        }
        if !self.has_model(model) {
            if self.models.len() >= MAX_MODELS {
                return None;
            }
            self.models.push(model.to_owned());
        }
        Some(model.to_owned())
    }

    /// Trims the text fields and checks every field. The endpoint URL keeps its path, query
    /// and trailing `/`; only URL parsing normalizes it (host case, default port, `/` for an
    /// empty path, percent-encoding).
    /// Errors are codes the UI translates.
    pub fn normalized(mut self) -> Result<Self, &'static str> {
        self.name = self.name.trim().to_owned();
        self.model = self.model.trim().to_owned();
        for model in &mut self.models {
            *model = model.trim().to_owned();
        }
        if self.name.is_empty() {
            return Err("nameMissing");
        }
        if self.name.chars().count() > MAX_NAME_CHARS {
            return Err("nameTooLong");
        }
        if self.model.is_empty() {
            return Err("modelMissing");
        }
        self.fill_models();
        if self
            .models
            .iter()
            .any(|m| m.chars().count() > MAX_MODEL_CHARS)
        {
            return Err("modelTooLong");
        }
        if self.models.len() > MAX_MODELS {
            return Err("tooManyModels");
        }
        let url = check_endpoint_url(&self.endpoint_url).map_err(|e| match e {
            UrlError::InsecureRemote => "insecureUrl",
            UrlError::HasCredentials => "credentialsInUrl",
            UrlError::Invalid | UrlError::UnsupportedScheme => "invalidUrl",
        })?;
        self.endpoint_url = url.into();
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

    fn config(endpoint_url: &str) -> ProviderConfig {
        ProviderConfig::new(
            "p1".into(),
            "  DeepSeek ".into(),
            ApiFormat::AnthropicMessages,
            endpoint_url.into(),
            " deepseek-flash ".into(),
        )
    }

    #[test]
    fn normalizes_and_validates() {
        let ok = config("https://api.deepseek.com/anthropic/v1/messages/")
            .normalized()
            .unwrap();
        assert_eq!(ok.name, "DeepSeek");
        assert_eq!(ok.model, "deepseek-flash");
        assert_eq!(
            ok.endpoint_url,
            "https://api.deepseek.com/anthropic/v1/messages/"
        );
        let azure = config(" https://x.example.com/chat/completions?api-version=1 ")
            .normalized()
            .unwrap();
        assert_eq!(
            azure.endpoint_url,
            "https://x.example.com/chat/completions?api-version=1"
        );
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
    fn model_list_holds_the_default_once_each() {
        let listed = ProviderConfig {
            model: " pro ".into(),
            models: vec![
                " flash".into(),
                "pro".into(),
                String::new(),
                "flash ".into(),
            ],
            ..config("https://x.com")
        }
        .normalized()
        .unwrap();
        assert_eq!(listed.model, "pro");
        assert_eq!(listed.models, ["flash", "pro"]);
        assert!(listed.has_model("flash") && !listed.has_model("other"));

        let unlisted = ProviderConfig {
            models: vec!["flash".into()],
            ..config("https://x.com")
        }
        .normalized()
        .unwrap();
        assert_eq!(unlisted.models, ["deepseek-flash", "flash"]);

        let long = ProviderConfig {
            models: vec!["x".repeat(201)],
            ..config("https://x.com")
        };
        assert_eq!(long.normalized(), Err("modelTooLong"));
        let many = ProviderConfig {
            models: (0..MAX_MODELS).map(|i| format!("m{i}")).collect(),
            ..config("https://x.com")
        };
        assert_eq!(many.normalized(), Err("tooManyModels"));
    }

    #[test]
    fn optional_fields_default_when_missing() {
        let json = r#"{"id":"a","name":"Ollama","api_format":"openai","endpoint_url":"http://localhost:11434/v1/chat/completions","model":"llama3.2"}"#;
        let config: ProviderConfig = serde_json::from_str(json).unwrap();
        assert!(config.streaming);
        assert_eq!(config.first_token_timeout_secs, 30);
        assert_eq!(config.max_tokens, 4096);
        assert_eq!(config.api_format, ApiFormat::OpenAiChat);
        // Files of builds before model lists: the default model alone.
        let mut config = config;
        assert!(config.models.is_empty());
        config.fill_models();
        assert_eq!(config.models, ["llama3.2"]);
    }

    #[test]
    fn ids_are_random_hex() {
        let (a, b) = (new_provider_id(), new_provider_id());
        assert_eq!(a.len(), 16);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
