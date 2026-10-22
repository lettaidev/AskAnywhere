//! OpenAI-compatible `/chat/completions` streaming (OpenAI, Ollama, LM Studio, OpenRouter,
//! Groq, …). Dropping the returned stream cancels the HTTP request.

use std::collections::VecDeque;
use std::time::Duration;

use futures_util::stream::{self, BoxStream, StreamExt};
use reqwest::Url;
use secrecy::{ExposeSecret, SecretString};
use tokio::time::{Instant, timeout_at};

use super::http_client_policy::{UrlError, check_base_url};
use super::openai_stream_chunk::parse_chunk;
use super::provider_error::ProviderError;
use super::sse_stream_parser::SseParser;
use super::{ChatRequest, Role};
use crate::SensitiveText;

/// Longest error body read for its message, and how long we wait for it.
const MAX_ERROR_BODY: usize = 64 * 1024;
const ERROR_BODY_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    /// From sending the request until the first stream event (text, or reasoning progress).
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

pub struct OpenAiCompatible {
    client: reqwest::Client,
    chat_url: Url,
    model: String,
    api_key: Option<SecretString>,
    timeouts: Timeouts,
}

impl OpenAiCompatible {
    /// `api_key` must be the key saved for this `base_url`'s origin (see `origin`).
    pub fn new(
        client: reqwest::Client,
        base_url: &str,
        model: String,
        api_key: Option<SecretString>,
        timeouts: Timeouts,
    ) -> Result<Self, UrlError> {
        let base = check_base_url(base_url)?;
        let chat_url = Url::parse(&format!(
            "{}/chat/completions",
            base.as_str().trim_end_matches('/')
        ))
        .map_err(|_| UrlError::Invalid)?;
        Ok(Self {
            client,
            chat_url,
            model,
            api_key,
            timeouts,
        })
    }

    pub fn stream(
        &self,
        request: &ChatRequest,
    ) -> BoxStream<'static, Result<SensitiveText, ProviderError>> {
        let deadline = Instant::now() + self.timeouts.first_token;
        let mut http = self
            .client
            .post(self.chat_url.clone())
            .json(&body(&self.model, request));
        if let Some(key) = &self.api_key {
            http = http.bearer_auth(key.expose_secret());
        }
        let idle = self.timeouts.idle;
        let start = async move {
            let response = match timeout_at(deadline, http.send()).await {
                Err(_) => return Err(ProviderError::Timeout),
                Ok(Err(e)) => return Err(ProviderError::from_reqwest(&e)),
                Ok(Ok(response)) => response,
            };
            let status = response.status();
            if !status.is_success() {
                let body = read_error_body(response).await;
                return Err(ProviderError::http(status.as_u16(), &body));
            }
            Ok(Answer {
                body: response.bytes_stream().boxed(),
                parser: SseParser::default(),
                events: VecDeque::new(),
                deadline,
                idle,
                received_event: false,
                finished: false,
            })
        };
        stream::once(start)
            .flat_map(|started| match started {
                Ok(answer) => stream::unfold(Some(answer), next_piece).left_stream(),
                Err(e) => stream::iter([Err(e)]).right_stream(),
            })
            .boxed()
    }
}

fn body(model: &str, request: &ChatRequest) -> serde_json::Value {
    let mut messages = vec![serde_json::json!({"role": "system", "content": request.system})];
    messages.extend(request.messages.iter().map(|message| {
        let role = match message.role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        serde_json::json!({"role": role, "content": message.content.expose()})
    }));
    serde_json::json!({"model": model, "stream": true, "messages": messages})
}

/// The error body (for the provider's message), within a short time limit.
async fn read_error_body(response: reqwest::Response) -> Vec<u8> {
    let mut body = Vec::new();
    let mut chunks = response.bytes_stream();
    let deadline = Instant::now() + ERROR_BODY_WAIT;
    while let Ok(Some(Ok(chunk))) = timeout_at(deadline, chunks.next()).await {
        body.extend_from_slice(&chunk);
        if body.len() >= MAX_ERROR_BODY {
            break;
        }
    }
    body
}

struct Answer {
    body: BoxStream<'static, reqwest::Result<bytes::Bytes>>,
    parser: SseParser,
    /// Complete SSE payloads not handled yet.
    events: VecDeque<String>,
    /// First-token deadline (until the first event arrives).
    deadline: Instant,
    idle: Duration,
    /// Any event arrived (text, reasoning, role): the model is working.
    received_event: bool,
    /// A `finish_reason` arrived: the answer is complete even without `[DONE]`.
    finished: bool,
}

type Piece = Result<SensitiveText, ProviderError>;

/// Next piece of answer text. The stream ends after `[DONE]`, at the end of the body (an
/// error unless a finish reason arrived: the answer was cut off), or after the first error.
async fn next_piece(state: Option<Answer>) -> Option<(Piece, Option<Answer>)> {
    let mut answer = state?;
    loop {
        while let Some(data) = answer.events.pop_front() {
            if data == "[DONE]" {
                return None;
            }
            answer.received_event = true;
            match parse_chunk(&data) {
                Ok(chunk) => {
                    answer.finished |= chunk.finished;
                    if let Some(text) = chunk.text {
                        return Some((Ok(text), Some(answer)));
                    }
                }
                Err(e) => return Some((Err(e), None)),
            }
        }
        let wait_until = if answer.received_event {
            Instant::now() + answer.idle
        } else {
            answer.deadline
        };
        let chunk = match timeout_at(wait_until, answer.body.next()).await {
            Err(_) => return Some((Err(ProviderError::Timeout), None)),
            Ok(None) if answer.finished => return None,
            Ok(None) => return Some((Err(ProviderError::Stream), None)),
            Ok(Some(Err(e))) => return Some((Err(ProviderError::from_reqwest(&e)), None)),
            Ok(Some(Ok(chunk))) => chunk,
        };
        match answer.parser.push(&chunk) {
            Ok(events) => answer.events.extend(events),
            Err(e) => return Some((Err(e), None)),
        }
    }
}

#[cfg(test)]
#[path = "openai_compatible_provider_tests.rs"]
mod tests;
