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
    /// Non-success status (redirects included: they are never followed).
    Http {
        status: u16,
        detail: Option<SensitiveText>,
    },
    /// The connection broke mid-answer.
    Stream,
    /// The server sent something that is not an OpenAI-style event stream.
    BadResponse,
}

impl ProviderError {
    /// Stable name for logs and the UI's message lookup.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidUrl(_) => "invalidUrl",
            Self::MissingKey => "missingKey",
            Self::Connect => "connect",
            Self::Timeout => "timeout",
            Self::Http { .. } => "http",
            Self::Stream => "stream",
            Self::BadResponse => "badResponse",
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

    /// Builds `Http` from a status and the response body (`{"error":{"message":..}}`).
    pub(crate) fn http(status: u16, body: &[u8]) -> Self {
        let message = serde_json::from_slice::<serde_json::Value>(body)
            .ok()
            .and_then(|value| {
                let error = value.get("error")?;
                // Some servers send `{"error": "text"}` instead of an object.
                error
                    .get("message")
                    .unwrap_or(error)
                    .as_str()
                    .map(str::to_owned)
            });
        let detail = message
            .filter(|message| !message.trim().is_empty())
            .map(|message| {
                SensitiveText::new(message.chars().take(MAX_DETAIL_CHARS).collect::<String>())
            });
        Self::Http { status, detail }
    }
}

#[cfg(test)]
mod tests {
    use super::ProviderError;

    #[test]
    fn http_error_reads_openai_style_message() {
        let error = ProviderError::http(401, br#"{"error":{"message":"Bad key","type":"auth"}}"#);
        let ProviderError::Http { status, detail } = error else {
            panic!("not http");
        };
        assert_eq!(status, 401);
        assert_eq!(detail.unwrap().expose(), "Bad key");
        assert_eq!(
            ProviderError::http(500, b"<html>oops</html>"),
            ProviderError::Http {
                status: 500,
                detail: None
            }
        );
        let ProviderError::Http { detail, .. } =
            ProviderError::http(404, br#"{"error":"no model"}"#)
        else {
            panic!("not http");
        };
        assert_eq!(detail.unwrap().expose(), "no model");
    }
}
