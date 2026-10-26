//! Anthropic Messages format (Anthropic, DeepSeek's `/anthropic` endpoint, other compatible
//! servers). Only `text` content is the answer; `thinking` blocks are reasoning (shown as
//! "thinking", never as text). `max_tokens` is required and reasoning counts against it.

use reqwest::{RequestBuilder, Url};
use secrecy::{ExposeSecret, SecretString};

use super::stream_driver::{Chunk, End, Exchange};
use super::{ChatMessage, ChatRequest, ProviderError, Role, join};
use crate::SensitiveText;

const API_VERSION: &str = "2023-06-01";

pub(super) const EXCHANGE: Exchange = Exchange {
    chat_url,
    models_url,
    body,
    authorize,
    parse_event,
    parse_reply,
};

fn chat_url(base: &Url) -> Url {
    join(&unversioned(base), "v1/messages")
}

fn models_url(base: &Url) -> Url {
    let mut url = join(&unversioned(base), "v1/models");
    // The list is paged (20 by default).
    url.set_query(Some("limit=1000"));
    url
}

/// The base without a trailing `/v1` that users often paste (`https://api.anthropic.com/v1`).
fn unversioned(base: &Url) -> Url {
    let mut url = base.clone();
    let path = base.path().trim_end_matches('/');
    url.set_path(path.strip_suffix("/v1").unwrap_or(path));
    url
}

fn body(model: &str, request: &ChatRequest, stream: bool, max_tokens: u32) -> serde_json::Value {
    let messages: Vec<_> = request
        .messages
        .iter()
        .map(|message| {
            let role = match message.role {
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            serde_json::json!({"role": role, "content": content(message)})
        })
        .collect();
    let mut body = serde_json::json!({
        "model": model,
        "max_tokens": max_tokens,
        "stream": stream,
        "messages": messages,
    });
    if !request.system.is_empty() {
        body["system"] = request.system.clone().into();
    }
    body
}

/// A text turn is a plain string (as always); a turn with an image is an image block then a
/// text block. The JSON body and reqwest's serialized copy hold the base64 unzeroed (neither
/// offers zeroizing); both are freed after the request, and neither is ever logged.
fn content(message: &ChatMessage) -> serde_json::Value {
    let text = message.content.expose();
    match &message.image {
        None => text.into(),
        Some(image) => serde_json::json!([
            {
                "type": "image",
                "source": {
                    "type": "base64",
                    "media_type": image.media_type().mime(),
                    "data": image.base64().as_str(),
                },
            },
            {"type": "text", "text": text},
        ]),
    }
}

fn authorize(http: RequestBuilder, key: Option<&SecretString>) -> RequestBuilder {
    let http = http.header("anthropic-version", API_VERSION);
    match key {
        Some(key) => http.header("x-api-key", key.expose_secret()),
        None => http,
    }
}

/// One event payload (`{"type": ..}`); the SSE `event:` line repeats the type.
fn parse_event(data: &str) -> Result<Chunk, ProviderError> {
    let value: serde_json::Value =
        serde_json::from_str(data).map_err(|_| ProviderError::BadResponse)?;
    let field = |pointer: &str| value.pointer(pointer).and_then(serde_json::Value::as_str);
    let mut chunk = Chunk::default();
    match field("/type").ok_or(ProviderError::BadResponse)? {
        "error" => return Err(ProviderError::http(200, data.as_bytes())),
        "content_block_start" => match field("/content_block/type") {
            Some("thinking" | "redacted_thinking") => chunk.thinking = true,
            Some("text") => chunk.text = text(field("/content_block/text")),
            _ => {}
        },
        "content_block_delta" => match field("/delta/type") {
            Some("text_delta") => chunk.text = text(field("/delta/text")),
            Some("thinking_delta") => chunk.thinking = true,
            _ => {}
        },
        "message_delta" => chunk.end = stop(field("/delta/stop_reason")),
        "message_stop" => chunk.end = Some(End::Closed),
        // message_start, content_block_stop, signature deltas, future event types.
        _ => {}
    }
    Ok(chunk)
}

/// `{"content":[{"type":"text","text":..},..],"stop_reason":..}`.
fn parse_reply(body: &[u8]) -> Result<Chunk, ProviderError> {
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| ProviderError::BadResponse)?;
    if value.get("type").and_then(serde_json::Value::as_str) == Some("error") {
        return Err(ProviderError::http(200, body));
    }
    let blocks = value
        .get("content")
        .and_then(serde_json::Value::as_array)
        .ok_or(ProviderError::BadResponse)?;
    let answer: String = blocks
        .iter()
        .filter(|block| block.get("type").and_then(serde_json::Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text")?.as_str())
        .collect();
    let stop_reason = value.get("stop_reason").and_then(serde_json::Value::as_str);
    Ok(Chunk {
        text: text(Some(&answer)),
        end: Some(stop(stop_reason).unwrap_or(End::Complete)),
        ..Chunk::default()
    })
}

fn text(text: Option<&str>) -> Option<SensitiveText> {
    text.filter(|text| !text.is_empty()).map(SensitiveText::new)
}

fn stop(reason: Option<&str>) -> Option<End> {
    match reason? {
        "max_tokens" => Some(End::CutOff),
        "refusal" => Some(End::Blocked),
        _ => Some(End::Complete),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_add_the_version_once() {
        for base in [
            "https://api.anthropic.com",
            "https://api.anthropic.com/",
            "https://api.anthropic.com/v1",
        ] {
            let base = Url::parse(base).unwrap();
            assert_eq!(
                chat_url(&base).as_str(),
                "https://api.anthropic.com/v1/messages"
            );
        }
        let deepseek = Url::parse("https://api.deepseek.com/anthropic").unwrap();
        assert_eq!(
            chat_url(&deepseek).as_str(),
            "https://api.deepseek.com/anthropic/v1/messages"
        );
        assert_eq!(
            models_url(&deepseek).as_str(),
            "https://api.deepseek.com/anthropic/v1/models?limit=1000"
        );
    }

    #[test]
    fn body_has_top_level_system_and_max_tokens() {
        let request = ChatRequest {
            system: "rules".into(),
            messages: vec![ChatMessage::text(
                Role::User,
                SensitiveText::new("xin chào"),
            )],
        };
        let body = body("deepseek-flash", &request, true, 4096);
        assert_eq!(body["system"], "rules");
        assert_eq!(body["max_tokens"], 4096);
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["messages"][0]["content"], "xin chào");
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
            r#"{"max_tokens":4096,"messages":[{"content":"q1","role":"user"},{"content":"a1","role":"assistant"},{"content":"q2","role":"user"}],"model":"m","stream":true,"system":"rules"}"#
        );
    }

    #[test]
    fn image_turn_is_an_image_block_then_a_text_block() {
        use crate::sensitive_image::{ImageMediaType, SensitiveImage};
        let image = SensitiveImage::new(ImageMediaType::Jpeg, 1, 1, vec![1, 2, 3]);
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
        assert_eq!(body["system"], "rules");
        assert_eq!(
            body["messages"][0]["content"],
            serde_json::json!([
                {
                    "type": "image",
                    "source": {"type": "base64", "media_type": "image/jpeg", "data": "AQID"},
                },
                {"type": "text", "text": "what is it?"},
            ])
        );
        assert_eq!(body["messages"][1]["content"], "a cat");
        assert_eq!(body["messages"][2]["content"], "sure?");
    }

    #[test]
    fn events_text_thinking_and_ends() {
        let event = |data: &str| parse_event(data).unwrap();
        let thinking = event(
            r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
        );
        assert!(thinking.thinking && thinking.text.is_none());
        let delta = event(
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"We"}}"#,
        );
        assert!(delta.thinking && delta.text.is_none());
        let text = event(
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Xin"}}"#,
        );
        assert_eq!(text.text.unwrap().expose(), "Xin");
        let ping = event(r#"{"type":"ping"}"#);
        assert!(ping.text.is_none() && !ping.thinking && ping.end.is_none());
        let stop = |reason: &str| {
            event(&format!(
                r#"{{"type":"message_delta","delta":{{"stop_reason":"{reason}"}}}}"#
            ))
            .end
        };
        assert_eq!(stop("end_turn"), Some(End::Complete));
        assert_eq!(stop("max_tokens"), Some(End::CutOff));
        assert_eq!(stop("refusal"), Some(End::Blocked));
        assert_eq!(event(r#"{"type":"message_stop"}"#).end, Some(End::Closed));
        let error = parse_event(
            r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
        );
        assert!(matches!(
            error,
            Err(ProviderError::Http { status: 200, .. })
        ));
        assert!(matches!(parse_event("{}"), Err(ProviderError::BadResponse)));
    }

    #[test]
    fn reply_keeps_only_text_blocks() {
        let reply = parse_reply(
            br#"{"content":[{"type":"thinking","thinking":"hm"},{"type":"text","text":"Hi"}],"stop_reason":"end_turn"}"#,
        )
        .unwrap();
        assert_eq!(reply.text.unwrap().expose(), "Hi");
        assert_eq!(reply.end, Some(End::Complete));
        // DeepSeek with a tiny max_tokens: reasoning only, no text.
        let cut = parse_reply(
            br#"{"content":[{"type":"thinking","thinking":"We need"}],"stop_reason":"max_tokens"}"#,
        )
        .unwrap();
        assert!(cut.text.is_none());
        assert_eq!(cut.end, Some(End::CutOff));
    }
}
