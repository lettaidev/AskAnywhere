//! AI providers: one [`Provider`] for every server, speaking one of two API formats
//! ([`ApiFormat`]). Protocol details live in `openai_chat_protocol` and
//! `anthropic_messages_protocol`; sending, streaming, timeouts and cancelling in
//! `stream_driver`, shared by both.

mod anthropic_messages_protocol;
pub mod http_client_policy;
mod openai_chat_protocol;
pub mod provider_error;
pub mod sse_stream_parser;
mod stream_driver;

use std::sync::Arc;
use std::time::Duration;

use futures_util::stream::BoxStream;
use reqwest::Url;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

pub use provider_error::{HttpErrorClass, ProviderError};

use crate::{SensitiveImage, SensitiveText};
use http_client_policy::{HttpClient, UrlError, check_base_url};
use stream_driver::Exchange;

/// How long model listing (Test connection) may take.
const LIST_TIMEOUT: Duration = Duration::from_secs(15);
/// Test connection's fallback request when the server lists no models.
const PING_TEXT: &str = "Reply with: OK";
const PING_MAX_TOKENS: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: Role,
    pub content: SensitiveText,
    /// A picture sent with the text (a screen area; only on the first user turn). Shared,
    /// so follow-ups and regenerate clone the request without copying the bytes.
    pub image: Option<Arc<SensitiveImage>>,
}

impl ChatMessage {
    /// A turn of text only.
    pub fn text(role: Role, content: SensitiveText) -> Self {
        Self {
            role,
            content,
            image: None,
        }
    }
}

/// One request: the system prompt and the conversation so far (ending with a user turn).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRequest {
    /// Built from fixed rules and the command, never from user text.
    pub system: String,
    pub messages: Vec<ChatMessage>,
}

/// The wire format a server speaks. Changing only the URL never switches formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApiFormat {
    /// OpenAI Chat Completions (`{base}/chat/completions`; base includes the version, e.g.
    /// `https://api.openai.com/v1`). Also Ollama, LM Studio, OpenRouter, DeepSeek, Gemini.
    #[serde(rename = "openai")]
    OpenAiChat,
    /// Anthropic Messages (`{base}/v1/messages`; base without the version, e.g.
    /// `https://api.anthropic.com`, `https://api.deepseek.com/anthropic`).
    #[serde(rename = "anthropic")]
    AnthropicMessages,
}

#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    /// From sending the request until the first stream event (text, or reasoning progress).
    /// Without streaming: the whole reply gets `first_token + idle`.
    pub first_token: Duration,
    /// Between two pieces of the answer.
    pub idle: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            first_token: Duration::from_secs(30),
            idle: Duration::from_secs(60),
        }
    }
}

/// What the stream yields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEvent {
    /// The model is reasoning before its answer (sent once, before any text).
    Thinking,
    Text(SensitiveText),
}

/// Everything needed to talk to one server.
pub struct ProviderSpec {
    pub format: ApiFormat,
    pub base_url: String,
    pub model: String,
    /// Must be the key saved for this base URL's origin (see [`api_key_name`]).
    pub api_key: Option<SecretString>,
    pub streaming: bool,
    pub timeouts: Timeouts,
    /// Output limit (Anthropic format requires one; reasoning counts against it).
    pub max_tokens: u32,
}

/// Result of Test connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionCheck {
    /// Model names, or `None` when the server does not list models and a small request
    /// proved the connection instead.
    pub models: Option<Vec<String>>,
}

pub struct Provider {
    client: HttpClient,
    format: ApiFormat,
    base: Url,
    model: String,
    api_key: Option<SecretString>,
    streaming: bool,
    timeouts: Timeouts,
    max_tokens: u32,
}

impl Provider {
    pub fn new(client: HttpClient, spec: ProviderSpec) -> Result<Self, UrlError> {
        Ok(Self {
            client,
            format: spec.format,
            base: check_base_url(&spec.base_url)?,
            model: spec.model,
            api_key: spec.api_key,
            streaming: spec.streaming,
            timeouts: spec.timeouts,
            max_tokens: spec.max_tokens,
        })
    }

    /// Streams the answer. Dropping the stream cancels the request.
    pub fn stream(
        &self,
        request: &ChatRequest,
    ) -> BoxStream<'static, Result<StreamEvent, ProviderError>> {
        let http = self.chat(request, self.streaming, self.max_tokens);
        let exchange = self.exchange();
        if self.streaming {
            stream_driver::stream(http, self.timeouts, exchange.parse_event)
        } else {
            stream_driver::reply(http, self.timeouts, exchange.parse_reply)
        }
    }

    /// Model names the server offers, sorted.
    pub async fn list_models(&self) -> Result<Vec<String>, ProviderError> {
        let url = self.exchange().models_url;
        let http = self.authorized(self.client.get(url(&self.base)));
        let body = stream_driver::fetch(http, Instant::now() + LIST_TIMEOUT).await?;
        let mut models = parse_model_list(&body)?;
        models.sort();
        Ok(models)
    }

    /// Lists models; servers without a model list (404/405) get one small request instead.
    pub async fn test_connection(&self) -> Result<ConnectionCheck, ProviderError> {
        match self.list_models().await {
            Ok(models) => Ok(ConnectionCheck {
                models: Some(models),
            }),
            Err(ProviderError::Http {
                status: 404 | 405, ..
            }) => {
                let ping = ChatRequest {
                    system: String::new(),
                    messages: vec![ChatMessage::text(Role::User, SensitiveText::new(PING_TEXT))],
                };
                let http = self.chat(&ping, false, PING_MAX_TOKENS);
                let deadline = Instant::now() + self.timeouts.first_token + self.timeouts.idle;
                let reply = stream_driver::fetch(http, deadline).await?;
                // Must be a reply in this API format (not, say, a captive-portal page).
                (self.exchange().parse_reply)(&reply)?;
                Ok(ConnectionCheck { models: None })
            }
            Err(e) => Err(e),
        }
    }

    fn exchange(&self) -> Exchange {
        match self.format {
            ApiFormat::OpenAiChat => openai_chat_protocol::EXCHANGE,
            ApiFormat::AnthropicMessages => anthropic_messages_protocol::EXCHANGE,
        }
    }

    fn chat(
        &self,
        request: &ChatRequest,
        stream: bool,
        max_tokens: u32,
    ) -> reqwest::RequestBuilder {
        let exchange = self.exchange();
        let body = (exchange.body)(&self.model, request, stream, max_tokens);
        self.authorized(
            self.client
                .post((exchange.chat_url)(&self.base))
                .json(&body),
        )
    }

    /// Auth headers are added only here, at send time, and only for the saved origin.
    fn authorized(&self, http: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        (self.exchange().authorize)(http, self.api_key.as_ref())
    }
}

/// `{"data":[{"id":..}]}` (OpenAI, Anthropic, Ollama, LM Studio, OpenRouter, DeepSeek).
fn parse_model_list(body: &[u8]) -> Result<Vec<String>, ProviderError> {
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| ProviderError::BadResponse)?;
    let models = value
        .get("data")
        .and_then(serde_json::Value::as_array)
        .ok_or(ProviderError::BadResponse)?;
    Ok(models
        .iter()
        .filter_map(|model| model.get("id")?.as_str().map(str::to_owned))
        .collect())
}

/// `{base}/{path}` without doubled slashes.
fn join(base: &Url, path: &str) -> Url {
    let mut url = base.clone();
    let joined = format!("{}/{path}", base.path().trim_end_matches('/'));
    url.set_path(&joined);
    url
}

/// Start of every API key's credential-store name (uninstall removes them all by it).
pub const API_KEY_PREFIX: &str = "AskAnywhere/api-key/";

/// Credential-store name of the API key for provider `id` at `origin`
/// (`http_client_policy::origin`). Binding the key to the origin means a changed base URL
/// never receives the old key.
pub fn api_key_name(id: &str, origin: &str) -> String {
    format!("{API_KEY_PREFIX}{id}/{origin}")
}

#[cfg(test)]
#[path = "provider_stream_tests.rs"]
mod tests;
