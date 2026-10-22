//! AI providers. One kind today (OpenAI-compatible); more join the [`Provider`] enum later.

pub mod http_client_policy;
pub mod openai_compatible_provider;
pub mod openai_stream_chunk;
pub mod provider_error;
pub mod sse_stream_parser;

use futures_util::stream::BoxStream;

pub use openai_compatible_provider::{OpenAiCompatible, Timeouts};
pub use provider_error::ProviderError;

use crate::SensitiveText;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: Role,
    pub content: SensitiveText,
}

/// One request: the system prompt and the conversation so far (ending with a user turn).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatRequest {
    /// Built from fixed rules and the command, never from user text.
    pub system: String,
    pub messages: Vec<ChatMessage>,
}

pub enum Provider {
    OpenAiCompatible(OpenAiCompatible),
}

impl Provider {
    /// Streams the answer as text pieces. Dropping the stream cancels the request.
    pub fn stream(
        &self,
        request: &ChatRequest,
    ) -> BoxStream<'static, Result<SensitiveText, ProviderError>> {
        match self {
            Self::OpenAiCompatible(provider) => provider.stream(request),
        }
    }
}

/// Credential-store name of the API key for provider `id` at `origin`
/// (`http_client_policy::origin`). Binding the key to the origin means a changed base URL
/// never receives the old key.
pub fn api_key_name(id: &str, origin: &str) -> String {
    format!("AskAnywhere/api-key/{id}/{origin}")
}
