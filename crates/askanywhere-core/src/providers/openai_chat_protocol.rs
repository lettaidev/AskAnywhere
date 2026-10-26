//! OpenAI Chat Completions format (OpenAI, Ollama, LM Studio, OpenRouter, DeepSeek, Groq,
//! Gemini's compatible endpoint, …). Sends no optional parameters (`temperature`,
//! `max_tokens`), so reasoning models need no special case.

use reqwest::{RequestBuilder, Url};
use secrecy::{ExposeSecret, SecretString};

use super::stream_driver::{Chunk, End, Exchange};
use super::{ChatMessage, ChatRequest, ProviderError, Role, join};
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
        serde_json::json!({"role": role, "content": content(message)})
    }));
    serde_json::json!({"model": model, "stream": stream, "messages": messages})
}

/// A text turn is a plain string (as always); a turn with an image is a part list. The JSON
/// body and reqwest's serialized copy hold the base64 unzeroed (neither offers zeroizing);
/// both are freed after the request, and neither is ever logged.
fn content(message: &ChatMessage) -> serde_json::Value {
    let text = message.content.expose();
    match &message.image {
        None => text.into(),
        Some(image) => serde_json::json!([
            {"type": "text", "text": text},
            {"type": "image_url", "image_url": {"url": image.data_url().as_str()}},
        ]),
    }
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
            messages: vec![ChatMessage::text(
                Role::User,
                SensitiveText::new("xin chào"),
            )],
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

    #[test]
    fn text_only_body_is_unchanged_byte_for_byte() {
        let turn = |role, text: &str| ChatMessage::text(role, SensitiveText::new(text));
        let request = ChatRequest {
            system: "rules".into(),
            messages: vec![
                turn(Role::User, "q1"),
                turn(Role::Assistant, "a1"),
                turn(Role::User, "q2"),
            ],
        };
        assert_eq!(
            serde_json::to_string(&body("m", &request, true, 4096)).unwrap(),
            r#"{"messages":[{"content":"rules","role":"system"},{"content":"q1","role":"user"},{"content":"a1","role":"assistant"},{"content":"q2","role":"user"}],"model":"m","stream":true}"#
        );
    }

    #[test]
    fn image_turn_is_a_text_and_image_url_part_list() {
        use crate::sensitive_image::{ImageMediaType, SensitiveImage};
        let image = SensitiveImage::new(ImageMediaType::Png, 1, 1, vec![1, 2, 3]);
        let mut first = ChatMessage::text(Role::User, SensitiveText::new("what is it?"));
        first.image = Some(std::sync::Arc::new(image));
        let request = ChatRequest {
            system: "rules".into(),
            messages: vec![
                first,
                ChatMessage::text(Role::Assistant, SensitiveText::new("a cat")),
                ChatMessage::text(Role::User, SensitiveText::new("sure?")),
            ],
        };
        let body = body("m", &request, true, 1);
        assert_eq!(
            body["messages"][1]["content"],
            serde_json::json!([
                {"type": "text", "text": "what is it?"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AQID"}},
            ])
        );
        assert_eq!(body["messages"][2]["content"], "a cat");
        assert_eq!(body["messages"][3]["content"], "sure?");
    }
}
