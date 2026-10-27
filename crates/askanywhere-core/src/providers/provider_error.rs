//! Why a provider request failed. Variants carry no URLs or user text; the provider's own
//! error message (`detail`) is shown to the user but never logged.

use crate::SensitiveText;

use super::http_client_policy::UrlError;

/// Longest provider error message passed to the UI.
const MAX_DETAIL_CHARS: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderError {
    InvalidUrl(UrlError),
    /// No API key saved for a provider that needs one.
    MissingKey,
    /// DNS, refused connection, TLS failure, proxy failure.
    Connect,
    /// No answer within the first-token or idle timeout.
    Timeout,
    /// Non-success status (redirects included: they are never followed), or an error the
    /// server sent inside a successful stream (`status` 200).
    Http {
        status: u16,
        class: HttpErrorClass,
        detail: Option<SensitiveText>,
    },
    /// The connection broke mid-answer.
    Stream,
    /// The server sent something that is not the expected API format.
    BadResponse,
    /// The answer stopped at the output token limit (the part received is kept).
    CutOff,
    /// The provider refused or filtered the answer.
    ContentBlocked,
}

/// What an error status means for the user, from the status and the error body (servers
/// disagree on statuses: DeepSeek answers 400 for an unknown model, OpenAI 404).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpErrorClass {
    InvalidKey,
    /// Rate limit, quota or no balance left.
    Quota,
    ModelNotFound,
    ContextTooLong,
    BadRequest,
    /// The model cannot read images (a screen area was sent to a text-only model).
    ImageNotSupported,
    /// 404 without a model in the message: most likely a wrong endpoint URL.
    EndpointNotFound,
    Server,
    Other,
}

impl ProviderError {
    /// Stable name for logs and the UI's message lookup.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidUrl(_) => "invalidUrl",
            Self::MissingKey => "missingKey",
            Self::Connect => "connect",
            Self::Timeout => "timeout",
            Self::Http { class, .. } => class.code(),
            Self::Stream => "stream",
            Self::BadResponse => "badResponse",
            Self::CutOff => "cutOff",
            Self::ContentBlocked => "contentBlocked",
        }
    }

    pub(crate) fn from_reqwest(error: &reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else if error.is_connect() {
            Self::Connect
        } else {
            Self::Stream
        }
    }

    /// Builds `Http` from a status and the response body. Reads `{"error":{"message",
    /// "type", "code"}}` (OpenAI, Anthropic, DeepSeek), `{"error":"text"}` (Ollama) and short
    /// plain-text bodies.
    pub(crate) fn http(status: u16, body: &[u8]) -> Self {
        let json = serde_json::from_slice::<serde_json::Value>(body).ok();
        let error = json.as_ref().and_then(|value| value.get("error"));
        let message = match error {
            Some(error) => error.get("message").unwrap_or(error).as_str(),
            None if json.is_none() => std::str::from_utf8(body)
                .ok()
                .filter(|text| !text.trim_start().starts_with('<')),
            None => None,
        }
        .map(str::trim)
        .filter(|message| !message.is_empty());
        let kind = [
            error.and_then(|e| e.get("type")),
            error.and_then(|e| e.get("code")),
        ]
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .collect::<Vec<_>>()
        .join(" ");
        let class = classify(status, &kind, message.unwrap_or(""));
        let detail = message.map(|message| {
            SensitiveText::new(message.chars().take(MAX_DETAIL_CHARS).collect::<String>())
        });
        Self::Http {
            status,
            class,
            detail,
        }
    }
}

impl HttpErrorClass {
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidKey => "invalidKey",
            Self::Quota => "quota",
            Self::ModelNotFound => "modelNotFound",
            Self::ContextTooLong => "contextTooLong",
            Self::BadRequest => "badRequest",
            Self::ImageNotSupported => "imageNotSupported",
            Self::EndpointNotFound => "endpointNotFound",
            Self::Server => "server",
            Self::Other => "http",
        }
    }
}

/// `kind`: the error's `type`/`code` fields; `message`: its text.
fn classify(status: u16, kind: &str, message: &str) -> HttpErrorClass {
    let kind = kind.to_ascii_lowercase();
    let message = message.to_ascii_lowercase();
    let says = |words: &[&str]| {
        words
            .iter()
            .any(|w| kind.contains(w) || message.contains(w))
    };
    // Anthropic: `not_found_error` + "model: <name>"; DeepSeek: "supported API model names".
    let about_model = kind.contains("model_not_found")
        || (message.contains("model")
            && (kind.contains("not_found")
                || says(&[
                    "not found",
                    "not exist",
                    "model names",
                    "unknown model",
                    "invalid model",
                    "no such model",
                ])));
    // OpenAI/DeepSeek reject the `image_url` part; Groq wants string content. No bare
    // "multimodal": model names carry it (`phi-4-multimodal`), and a message naming the model
    // must not turn into an image error.
    let image = says(&[
        "image_url",
        "image input",
        "image content",
        "does not support image",
        "not support images",
        "not a multimodal",
        "not multimodal",
        "content must be a string",
    ]);
    let context = says(&[
        "context_length",
        "context length",
        "maximum context",
        "too many tokens",
        "prompt is too long",
    ]);
    match status {
        401 | 403 => HttpErrorClass::InvalidKey,
        402 | 429 => HttpErrorClass::Quota,
        _ if says(&[
            "insufficient_quota",
            "rate_limit",
            "quota",
            "insufficient balance",
        ]) =>
        {
            HttpErrorClass::Quota
        }
        _ if says(&[
            "authentication_error",
            "permission_error",
            "invalid_api_key",
        ]) =>
        {
            HttpErrorClass::InvalidKey
        }
        // After the model rule (a missing model's message repeats its name), before the 404
        // rule: OpenRouter answers 404 "No endpoints found that support image input".
        _ if about_model => HttpErrorClass::ModelNotFound,
        _ if image => HttpErrorClass::ImageNotSupported,
        _ if context => HttpErrorClass::ContextTooLong,
        404 => HttpErrorClass::EndpointNotFound,
        400 | 413 | 422 => HttpErrorClass::BadRequest,
        500..=599 => HttpErrorClass::Server,
        _ if says(&["overloaded", "server_error"]) => HttpErrorClass::Server,
        _ => HttpErrorClass::Other,
    }
}

#[cfg(test)]
#[path = "provider_error_tests.rs"]
mod tests;
