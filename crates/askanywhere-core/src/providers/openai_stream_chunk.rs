//! One OpenAI-style stream chunk (`data: {...}` payload of `/chat/completions` streaming).

use super::provider_error::ProviderError;
use crate::SensitiveText;

pub struct StreamChunk {
    /// Answer text (`choices[0].delta.content`); `None` for chunks without any (role
    /// announcement, finish reason, reasoning tokens).
    pub text: Option<SensitiveText>,
    /// `choices[0].finish_reason` is set: the answer is complete.
    pub finished: bool,
}

pub fn parse_chunk(data: &str) -> Result<StreamChunk, ProviderError> {
    let value: serde_json::Value =
        serde_json::from_str(data).map_err(|_| ProviderError::BadResponse)?;
    if value.get("error").is_some() {
        return Err(ProviderError::http(200, data.as_bytes()));
    }
    let text = value
        .pointer("/choices/0/delta/content")
        .and_then(serde_json::Value::as_str)
        .filter(|text| !text.is_empty())
        .map(SensitiveText::new);
    let finished = value
        .pointer("/choices/0/finish_reason")
        .is_some_and(|reason| !reason.is_null());
    Ok(StreamChunk { text, finished })
}

#[cfg(test)]
mod tests {
    use super::parse_chunk;
    use crate::providers::ProviderError;

    #[test]
    fn reads_text_and_finish_reason() {
        let chunk = parse_chunk(r#"{"choices":[{"delta":{"content":"hi"},"finish_reason":null}]}"#)
            .unwrap();
        assert_eq!(chunk.text.unwrap().expose(), "hi");
        assert!(!chunk.finished);
        let end = parse_chunk(r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#).unwrap();
        assert!(end.text.is_none());
        assert!(end.finished);
        let reasoning =
            parse_chunk(r#"{"choices":[{"delta":{"reasoning_content":"thinking"}}]}"#).unwrap();
        assert!(reasoning.text.is_none());
    }

    #[test]
    fn errors_and_garbage() {
        assert!(matches!(
            parse_chunk(r#"{"error":{"message":"overloaded"}}"#),
            Err(ProviderError::Http { status: 200, .. })
        ));
        assert!(matches!(
            parse_chunk("<html>"),
            Err(ProviderError::BadResponse)
        ));
    }
}
