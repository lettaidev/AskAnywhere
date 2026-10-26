use super::{HttpErrorClass, ProviderError};

fn class_of(status: u16, body: &str) -> HttpErrorClass {
    match ProviderError::http(status, body.as_bytes()) {
        ProviderError::Http { class, .. } => class,
        other => panic!("not http: {other:?}"),
    }
}

#[test]
fn reads_the_provider_message() {
    let error = ProviderError::http(401, br#"{"error":{"message":"Bad key","type":"auth"}}"#);
    let ProviderError::Http { status, detail, .. } = error else {
        panic!("not http");
    };
    assert_eq!(status, 401);
    assert_eq!(detail.unwrap().expose(), "Bad key");
    let ProviderError::Http { detail, .. } = ProviderError::http(500, b"<html>oops</html>") else {
        panic!("not http");
    };
    assert!(detail.is_none());
    // Ollama: `{"error": "text"}`; DeepSeek without key: plain text.
    let ProviderError::Http { detail, .. } = ProviderError::http(404, br#"{"error":"no model"}"#)
    else {
        panic!("not http");
    };
    assert_eq!(detail.unwrap().expose(), "no model");
    let ProviderError::Http { detail, .. } =
        ProviderError::http(401, b"Authentication Fails (governor)")
    else {
        panic!("not http");
    };
    assert_eq!(detail.unwrap().expose(), "Authentication Fails (governor)");
}

#[test]
fn classes_from_status_and_body() {
    assert_eq!(class_of(401, ""), HttpErrorClass::InvalidKey);
    assert_eq!(class_of(429, "{}"), HttpErrorClass::Quota);
    assert_eq!(
        class_of(402, r#"{"error":{"message":"Insufficient Balance"}}"#),
        HttpErrorClass::Quota
    );
    // DeepSeek: unknown model is a 400.
    let deepseek = r#"{"error":{"message":"The supported API model names are deepseek-flash, deepseek-v4-pro, but you passed nope.","type":"invalid_request_error"}}"#;
    assert_eq!(class_of(400, deepseek), HttpErrorClass::ModelNotFound);
    let openai = r#"{"error":{"message":"The model `x` does not exist","code":"model_not_found"}}"#;
    assert_eq!(class_of(404, openai), HttpErrorClass::ModelNotFound);
    let anthropic =
        r#"{"type":"error","error":{"type":"not_found_error","message":"model: claude-x"}}"#;
    assert_eq!(class_of(404, anthropic), HttpErrorClass::ModelNotFound);
    let unsupported = r#"{"error":{"message":"temperature is not supported with this model"}}"#;
    assert_eq!(class_of(400, unsupported), HttpErrorClass::BadRequest);
    let ollama = r#"{"error":"model \"llama9\" not found, try pulling it first"}"#;
    assert_eq!(class_of(404, ollama), HttpErrorClass::ModelNotFound);
    assert_eq!(
        class_of(404, "404 page not found"),
        HttpErrorClass::EndpointNotFound
    );
    let context = r#"{"error":{"message":"This model's maximum context length is 8192 tokens"}}"#;
    assert_eq!(class_of(400, context), HttpErrorClass::ContextTooLong);
    assert_eq!(class_of(400, "{}"), HttpErrorClass::BadRequest);
    assert_eq!(class_of(503, ""), HttpErrorClass::Server);
    let overloaded =
        r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
    assert_eq!(class_of(529, overloaded), HttpErrorClass::Server);
    assert_eq!(class_of(200, overloaded), HttpErrorClass::Server);
    assert_eq!(class_of(307, ""), HttpErrorClass::Other);
}

#[test]
fn image_rejections_from_text_only_models() {
    let image = HttpErrorClass::ImageNotSupported;
    let openai = r#"{"error":{"message":"Invalid content type. image_url is only supported by certain models.","type":"invalid_request_error"}}"#;
    assert_eq!(class_of(400, openai), image);
    let deepseek = r#"{"error":{"message":"Failed to deserialize the JSON body into the target type: messages[0]: unknown variant `image_url`, expected `text`","type":"invalid_request_error"}}"#;
    assert_eq!(class_of(400, deepseek), image);
    assert_eq!(class_of(422, deepseek), image);
    let openrouter =
        r#"{"error":{"message":"No endpoints found that support image input","code":404}}"#;
    assert_eq!(class_of(404, openrouter), image);
    let lm_studio = r#"{"error":"Model does not support images. Please use a model that does."}"#;
    assert_eq!(class_of(400, lm_studio), image);
    let ollama = r#"{"error":"model does not support image input"}"#;
    assert_eq!(class_of(500, ollama), image);
    let groq = r#"{"error":{"message":"'messages.0' : for 'role:user' the following must be satisfied[('messages.0.content' : value must be a string)] messages[0].content must be a string","type":"invalid_request_error"}}"#;
    assert_eq!(class_of(400, groq), image);
}

#[test]
fn image_words_never_override_key_quota_model_or_size_errors() {
    let bad_key = r#"{"error":{"message":"Invalid key for image_url requests"}}"#;
    assert_eq!(class_of(401, bad_key), HttpErrorClass::InvalidKey);
    assert_eq!(class_of(429, bad_key), HttpErrorClass::Quota);
    // A text request to a missing model whose name says "multimodal" stays a model error.
    let missing = r#"{"error":{"message":"The model `phi-4-multimodal-instruct` does not exist","code":"model_not_found"}}"#;
    assert_eq!(class_of(404, missing), HttpErrorClass::ModelNotFound);
    let deepseek = r#"{"error":{"message":"The supported API model names are deepseek-flash, but you passed phi-4-multimodal.","type":"invalid_request_error"}}"#;
    assert_eq!(class_of(400, deepseek), HttpErrorClass::ModelNotFound);
    let ollama = r#"{"error":"model \"llava-multimodal\" not found, try pulling it first"}"#;
    assert_eq!(class_of(404, ollama), HttpErrorClass::ModelNotFound);
    let vllm = r#"{"error":{"message":"phi-4 is not a multimodal model"}}"#;
    assert_eq!(class_of(400, vllm), HttpErrorClass::ImageNotSupported);
    let too_big = r#"{"type":"error","error":{"type":"invalid_request_error","message":"messages.0.content.0.image.source.base64: image exceeds 5 MB maximum: 6291456 bytes > 5242880 bytes"}}"#;
    assert_eq!(class_of(400, too_big), HttpErrorClass::BadRequest);
}
