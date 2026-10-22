//! OpenAI Chat Completions format (OpenAI, Ollama, LM Studio, OpenRouter, DeepSeek, Groq,
//! Gemini's compatible endpoint, …). Sends no optional parameters (`temperature`,
//! `max_tokens`), so reasoning models need no special case.

use reqwest::{RequestBuilder, Url};
use secrecy::{ExposeSecret, SecretString};

use super::stream_driver::{Chunk, End, Exchange};
use super::{ChatRequest, ProviderError, Role, join};
use crate::SensitiveText;

pub(super) const EXCHANGE: Exchange = Exchange {
    chat_url,
    models_url,
    body,
    authorize,
    parse_event,
    parse_reply,
};

fn chat_url(base: &Url) -> Url {
    join(base, "chat/completions")
}

fn models_url(base: &Url) -> Url {
    join(base, "models")
}

fn body(model: &str, request: &ChatRequest, stream: bool, _max_tokens: u32) -> serde_json::Value {
    let mut messages = Vec::with_capacity(request.messages.len() + 1);
    if !request.system.is_empty() {
        messages.push(serde_json::json!({"role": "system", "content": request.system}));
    }
    messages.extend(request.messages.iter().map(|message| {
        let role = match message.role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        serde_json::json!({"role": role, "content": message.content.expose()})
    }));
    serde_json::json!({"model": model, "stream": stream, "messages": messages})
}

fn authorize(http: RequestBuilder, key: Option<&SecretString>) -> RequestBuilder {
    match key {
        Some(key) => http.bearer_auth(key.expose_secret()),
        None => http,
    }
}

/// One `data:` payload: `{"choices":[{"delta":{..},"finish_reason":..}]}` or `[DONE]`.
fn parse_event(data: &str) -> Result<Chunk, ProviderError> {
    if data == "[DONE]" {
        return Ok(Chunk {
            end: Some(End::Closed),
            ..Chunk::default()
        });
    }
    let value = parse_json(data.as_bytes())?;
    let delta = value.pointer("/choices/0/delta");
    Ok(Chunk {
        text: text_at(delta, "content"),
        // DeepSeek/Ollama/LM Studio: `reasoning_content`; OpenRouter: `reasoning`.
        thinking: text_at(delta, "reasoning_content").is_some()
            || text_at(delta, "reasoning").is_some(),
        end: finish(value.pointer("/choices/0/finish_reason")),
    })
}

/// `{"choices":[{"message":{"content":..},"finish_reason":..}]}`.
fn parse_reply(body: &[u8]) -> Result<Chunk, ProviderError> {
    let value = parse_json(body)?;
    let choice = value
        .pointer("/choices/0")
        .ok_or(ProviderError::BadResponse)?;
    Ok(Chunk {
        text: text_at(choice.get("message"), "content"),
        end: Some(finish(choice.get("finish_reason")).unwrap_or(End::Complete)),
        ..Chunk::default()
    })
}

/// JSON, or the error object some servers send with a 200 status.
fn parse_json(data: &[u8]) -> Result<serde_json::Value, ProviderError> {
    let value: serde_json::Value =
        serde_json::from_slice(data).map_err(|_| ProviderError::BadResponse)?;
    if value.get("error").is_some() {
        return Err(ProviderError::http(200, data));
    }
    Ok(value)
}

fn text_at(object: Option<&serde_json::Value>, field: &str) -> Option<SensitiveText> {
    object?
        .get(field)?
        .as_str()
        .filter(|text| !text.is_empty())
        .map(SensitiveText::new)
}

fn finish(reason: Option<&serde_json::Value>) -> Option<End> {
    match reason?.as_str()? {
        "length" => Some(End::CutOff),
        "content_filter" => Some(End::Blocked),
        _ => Some(End::Complete),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ChatMessage;

    #[test]
    fn reads_text_reasoning_and_finish_reason() {
        let chunk = parse_event(r#"{"choices":[{"delta":{"content":"hi"},"finish_reason":null}]}"#)
            .unwrap();
        assert_eq!(chunk.text.unwrap().expose(), "hi");
        assert_eq!(chunk.end, None);
        let end = parse_event(r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#).unwrap();
        assert!(end.text.is_none());
        assert_eq!(end.end, Some(End::Complete));
        let reasoning =
            parse_event(r#"{"choices":[{"delta":{"content":null,"reasoning_content":"hm"}}]}"#)
                .unwrap();
        assert!(reasoning.text.is_none() && reasoning.thinking);
        let cut = parse_event(r#"{"choices":[{"delta":{},"finish_reason":"length"}]}"#).unwrap();
        assert_eq!(cut.end, Some(End::CutOff));
        let filtered =
            parse_event(r#"{"choices":[{"delta":{},"finish_reason":"content_filter"}]}"#).unwrap();
        assert_eq!(filtered.end, Some(End::Blocked));
        assert_eq!(parse_event("[DONE]").unwrap().end, Some(End::Closed));
    }

    #[test]
    fn errors_and_garbage() {
        assert!(matches!(
            parse_event(r#"{"error":{"message":"overloaded"}}"#),
            Err(ProviderError::Http { status: 200, .. })
        ));
        assert!(matches!(
            parse_event("<html>"),
            Err(ProviderError::BadResponse)
        ));
        assert!(matches!(
            parse_reply(b"{}"),
            Err(ProviderError::BadResponse)
        ));
    }

    #[test]
    fn non_streamed_reply() {
        let reply = parse_reply(
            br#"{"choices":[{"message":{"role":"assistant","content":"Done."},"finish_reason":"stop"}]}"#,
        )
        .unwrap();
        assert_eq!(reply.text.unwrap().expose(), "Done.");
        assert_eq!(reply.end, Some(End::Complete));
    }

    #[test]
    fn body_has_system_then_turns_and_no_optional_params() {
        let request = ChatRequest {
            system: "rules".into(),
            messages: vec![ChatMessage {
                role: Role::User,
                content: SensitiveText::new("xin chào"),
            }],
        };
        let body = body("m", &request, false, 4096);
        assert_eq!(body["stream"], false);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "xin chào");
        assert!(body.get("max_tokens").is_none() && body.get("temperature").is_none());
        let no_system = ChatRequest {
            system: String::new(),
            ..request
        };
        assert_eq!(
            super::body("m", &no_system, true, 1)["messages"][0]["role"],
            "user"
        );
    }
}
