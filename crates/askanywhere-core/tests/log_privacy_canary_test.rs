//! Privacy canary: user text, answers, a screen-area image and an API key go through the real log file writer,
//! the panic hook, provider errors (a local server echoes them back), the settings file, a
//! damaged settings file and an export; afterwards no file under the test folder may contain them, in UTF-8, UTF-16
//! or base64. Its own test binary, because it installs the global log subscriber.

use std::path::Path;
use std::sync::Arc;

use askanywhere_core::SensitiveText;
use askanywhere_core::logging;
use askanywhere_core::providers::http_client_policy::build_client;
use askanywhere_core::providers::{
    ApiFormat, ChatMessage, ChatRequest, Provider, ProviderSpec, Role, Timeouts,
};
use askanywhere_core::sensitive_image::{ImageMediaType, SensitiveImage};
use askanywhere_core::settings::SettingsStore;
use askanywhere_core::settings::settings_import_export;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::StreamExt;
use secrecy::SecretString;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const TEXT: &str = "CanaryUserText-q8Zt3";
const ANSWER: &str = "CanaryAnswer-Lm4Vx";
const KEY: &str = "sk-canarykey-Rw7Pj";
/// The bytes of a screen-area image; requests send them as base64.
const IMAGE: &str = "CanaryImageBytes-Hd5Wq";

/// Serves each response to one connection, in order.
async fn server(responses: Vec<String>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint_url = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    tokio::spawn(async move {
        for response in responses {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 8192];
            // The request is small; read until its body has arrived.
            while !String::from_utf8_lossy(&request).contains("\"stream\"") {
                let n = socket.read(&mut buf).await.unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
            }
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    endpoint_url
}

fn response(status: &str, content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn canary_image() -> Arc<SensitiveImage> {
    let bytes = IMAGE.as_bytes().to_vec();
    Arc::new(SensitiveImage::new(ImageMediaType::Png, 1, 1, bytes))
}

/// Streams one request the way the app does (with a screen-area image when `image`) and logs
/// every event and error.
async fn run(endpoint_url: &str, image: bool) {
    let spec = ProviderSpec {
        format: ApiFormat::OpenAiChat,
        endpoint_url: endpoint_url.to_owned(),
        model: "m".into(),
        api_key: Some(SecretString::from(KEY.to_owned())),
        streaming: true,
        timeouts: Timeouts::default(),
        max_tokens: 100,
    };
    let provider = Provider::new(build_client(true).unwrap(), spec).unwrap();
    let request = ChatRequest {
        system: "rules".into(),
        messages: vec![ChatMessage {
            image: image.then(canary_image),
            ..ChatMessage::text(Role::User, SensitiveText::new(TEXT))
        }],
    };
    tracing::info!(?request, "request");
    let mut stream = provider.stream(&request);
    while let Some(piece) = stream.next().await {
        match piece {
            Ok(event) => tracing::info!(?event, "stream event"),
            // The app logs only the error code; the whole error must be safe too.
            Err(e) => tracing::warn!(error = ?e, "provider error"),
        }
    }
}

/// Every file under `root` with any of `needles`, in any of the encodings.
fn leaks(root: &Path, needles: &[&str]) -> Vec<String> {
    let mut patterns: Vec<(String, Vec<u8>)> = Vec::new();
    for needle in needles {
        patterns.push((format!("{needle} utf-8"), needle.as_bytes().to_vec()));
        let utf16 = needle.encode_utf16().flat_map(u16::to_le_bytes).collect();
        patterns.push((format!("{needle} utf-16"), utf16));
        // Base64 at all three alignments; the edge characters depend on neighbours.
        for pad in ["", "x", "xy"] {
            let encoded = STANDARD.encode(format!("{pad}{needle}"));
            let core = &encoded[4..encoded.len() - 4];
            patterns.push((format!("{needle} base64"), core.as_bytes().to_vec()));
        }
    }
    let mut found = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            for (name, pattern) in &patterns {
                if bytes
                    .windows(pattern.len())
                    .any(|w| w == pattern.as_slice())
                {
                    found.push(format!("{}: {name}", path.display()));
                }
            }
        }
    }
    found
}

#[tokio::test]
async fn no_user_text_answer_or_key_reaches_any_file() {
    let root = tempfile::tempdir().unwrap();
    let logs = root.path().join("logs");
    logging::init(Some(&logs)).unwrap();
    logging::install_redacting_panic_hook();

    // Sensitive values logged the way app code may log them.
    let text = SensitiveText::new(TEXT);
    tracing::info!(?text, %text, "selection");
    let key = SecretString::from(KEY.to_owned());
    tracing::info!(?key, "key");
    let image = canary_image();
    tracing::info!(?image, "screen area");

    // A panic whose message holds user text.
    let panicked = std::panic::catch_unwind(|| panic!("failed on {TEXT}"));
    assert!(panicked.is_err());

    // A provider answering, refusing (echoing the input, the image and the key), and sending
    // garbage: each once for a text request and once for a request with an image.
    let sse = format!(
        "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{ANSWER}\"}}}}]}}\n\ndata: [DONE]\n\n"
    );
    let echo = format!(
        "{{\"error\":{{\"message\":\"bad request: {TEXT} {} with key {KEY}\"}}}}",
        image.data_url().as_str()
    );
    let responses = [
        response("200 OK", "text/event-stream", &sse),
        response("400 Bad Request", "application/json", &echo),
        response("500 Internal Server Error", "text/plain", &echo),
        response(
            "200 OK",
            "text/event-stream",
            &format!("data: {{{TEXT}\n\n"),
        ),
    ];
    let endpoint_url = server(responses.iter().chain(&responses).cloned().collect()).await;
    for image in [false, true] {
        for _ in 0..4 {
            run(&endpoint_url, image).await;
        }
    }

    // Settings and an export (keys live in Credential Manager, never here).
    let store = SettingsStore::open(root.path().join("settings.json"), |from, to| {
        std::fs::rename(from, to)
    });
    store.update(|s| s.close_on_blur = true).unwrap();
    store.update(|s| s.close_on_blur = false).unwrap();
    let exported = settings_import_export::export(&store.get());
    std::fs::write(root.path().join("export.json"), exported).unwrap();
    // A damaged settings file (outside the scanned folder) holding user text: the log
    // reports it without quoting it.
    let elsewhere = tempfile::tempdir().unwrap();
    let damaged = elsewhere.path().join("settings.json");
    std::fs::write(&damaged, format!("{{\"ai_rules\": \"{TEXT}")).unwrap();
    let broken = SettingsStore::open(damaged, |from, to| std::fs::rename(from, to));
    assert!(broken.read_only().is_some());

    let log = std::fs::read_to_string(logs.join("askanywhere.log")).unwrap();
    assert!(log.contains("provider error"), "the log saw the errors");
    assert!(log.contains("panic"), "the log saw the panic");
    assert!(log.contains("not usable"), "the log saw the damaged file");
    let found = leaks(root.path(), &[TEXT, ANSWER, KEY, IMAGE]);
    assert!(
        found.is_empty(),
        "sensitive text written to disk: {found:#?}"
    );

    // The scan itself finds each encoding.
    let control = tempfile::tempdir().unwrap();
    let utf16: Vec<u8> = TEXT.encode_utf16().flat_map(u16::to_le_bytes).collect();
    std::fs::write(control.path().join("a"), utf16).unwrap();
    std::fs::write(control.path().join("b"), STANDARD.encode(format!("x{KEY}"))).unwrap();
    assert_eq!(leaks(control.path(), &[TEXT, KEY]).len(), 2);
}
