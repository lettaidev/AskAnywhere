//! Provider tests against a scripted local HTTP server: both API formats, streaming and not,
//! timeouts, cancelling, errors, the endpoint URL used as typed and Test connection.

use std::time::Duration;

use futures_util::StreamExt;
use secrecy::SecretString;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use super::*;
use crate::providers::http_client_policy::build_client;

enum Step {
    Write(&'static str),
    Sleep(u64),
    /// Wait until the client closes the connection (true) or 3 s pass (false).
    AwaitClose,
}

const SSE_HEAD: &str =
    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";

/// Serves one connection per script, in order. Returns the server's origin
/// (`http://127.0.0.1:port`, no path); yields each raw request and whether the client closed
/// the last connection.
async fn server(scripts: Vec<Vec<Step>>) -> (String, JoinHandle<(Vec<String>, bool)>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let mut requests = Vec::new();
        let mut closed = false;
        for script in scripts {
            let (mut socket, _) = listener.accept().await.unwrap();
            requests.push(read_request(&mut socket).await);
            closed = false;
            for step in script {
                match step {
                    Step::Write(text) => {
                        if socket.write_all(text.as_bytes()).await.is_err() {
                            closed = true;
                            break;
                        }
                    }
                    Step::Sleep(ms) => tokio::time::sleep(Duration::from_millis(ms)).await,
                    Step::AwaitClose => {
                        let mut buf = [0u8; 64];
                        let read =
                            tokio::time::timeout(Duration::from_secs(3), socket.read(&mut buf));
                        closed = matches!(read.await, Ok(Ok(0) | Err(_)));
                    }
                }
            }
        }
        (requests, closed)
    });
    (origin, task)
}

async fn read_request(socket: &mut TcpStream) -> String {
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = socket.read(&mut buf).await.unwrap();
        data.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&data).into_owned();
        if let Some(head_end) = text.find("\r\n\r\n") {
            let length = text[..head_end]
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|v| v.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            if data.len() >= head_end + 4 + length || n == 0 {
                return text;
            }
        }
    }
}

/// A `Connection: close` response with a JSON body (leaked: scripts hold `&'static str`).
fn json_response(status: &str, body: &str) -> &'static str {
    Box::leak(
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .into_boxed_str(),
    )
}

fn spec(format: ApiFormat, endpoint_url: &str, key: Option<&str>) -> ProviderSpec {
    ProviderSpec {
        format,
        endpoint_url: endpoint_url.to_owned(),
        model: "test-model".into(),
        api_key: key.map(|k| SecretString::from(k.to_owned())),
        streaming: true,
        timeouts: Timeouts::default(),
        max_tokens: 1000,
    }
}

/// An OpenAI-format provider at `{origin}/v1/chat/completions`.
fn openai(origin: &str, key: Option<&str>, timeouts: Timeouts) -> Provider {
    let endpoint = format!("{origin}/v1/chat/completions");
    let spec = ProviderSpec {
        timeouts,
        ..spec(ApiFormat::OpenAiChat, &endpoint, key)
    };
    Provider::new(build_client(true).unwrap(), spec).unwrap()
}

fn request() -> ChatRequest {
    ChatRequest {
        system: "rules".into(),
        messages: vec![ChatMessage::text(
            Role::User,
            SensitiveText::new("xin chào"),
        )],
    }
}

/// Stream items as strings: text, `<thinking>`, or the error.
async fn collect(provider: &Provider) -> Vec<Result<String, ProviderError>> {
    provider
        .stream(&request())
        .map(|piece| {
            piece.map(|event| match event {
                StreamEvent::Text(text) => text.into_exposed(),
                StreamEvent::Thinking => "<thinking>".to_owned(),
            })
        })
        .collect()
        .await
}

fn body_of(request: &str) -> serde_json::Value {
    serde_json::from_str(&request[request.find("\r\n\r\n").unwrap() + 4..]).unwrap()
}

fn text(s: &str) -> Result<String, ProviderError> {
    Ok(s.to_owned())
}

#[tokio::test]
async fn openai_streams_text_pieces_until_done() {
    let (url, server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n"),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"Xin \"}}]}\n\n: ping\n\n"),
        Step::Sleep(20),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"ch"),
        Step::Write("ào\"},\"finish_reason\":null}]}\n\ndata: [DONE]\n\n"),
    ]])
    .await;
    let pieces = collect(&openai(&url, Some("sk-test"), Timeouts::default())).await;
    assert_eq!(pieces, [text("Xin "), text("chào")]);

    let (requests, _) = server.await.unwrap();
    assert!(requests[0].starts_with("POST /v1/chat/completions "));
    assert!(requests[0].contains("authorization: Bearer sk-test"));
    let body = body_of(&requests[0]);
    assert_eq!(body["model"], "test-model");
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][1]["content"], "xin chào");
}

#[tokio::test]
async fn anthropic_streams_text_after_thinking() {
    let (url, server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("event: message_start\ndata: {\"type\":\"message_start\",\"message\":{}}\n\n"),
        Step::Write("event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n"),
        Step::Write("event: ping\ndata: {\"type\": \"ping\"}\n\n"),
        Step::Write("event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"We\"}}\n\n"),
        Step::Write("event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Tôi \"}}\n\n"),
        Step::Write("event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"đi\"}}\n\n"),
        Step::Write("event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\n"),
        Step::Write("event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"),
    ]])
    .await;
    let provider = Provider::new(
        build_client(true).unwrap(),
        spec(
            ApiFormat::AnthropicMessages,
            &format!("{url}/v1/messages"),
            Some("sk-ant"),
        ),
    )
    .unwrap();
    let pieces = collect(&provider).await;
    assert_eq!(pieces, [text("<thinking>"), text("Tôi "), text("đi")]);

    let (requests, _) = server.await.unwrap();
    assert!(requests[0].starts_with("POST /v1/messages "));
    assert!(requests[0].contains("x-api-key: sk-ant"));
    assert!(requests[0].contains("anthropic-version: 2023-06-01"));
    assert!(!requests[0].to_ascii_lowercase().contains("authorization"));
    let body = body_of(&requests[0]);
    assert_eq!(body["system"], "rules");
    assert_eq!(body["max_tokens"], 1000);
}

#[tokio::test]
async fn anthropic_token_limit_with_no_text_is_cut_off() {
    let (url, _server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"We\"}}\n\n"),
        Step::Write("data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\"}}\n\n"),
        Step::Write("data: {\"type\":\"message_stop\"}\n\n"),
    ]])
    .await;
    let provider = Provider::new(
        build_client(true).unwrap(),
        spec(ApiFormat::AnthropicMessages, &url, None),
    )
    .unwrap();
    assert_eq!(
        collect(&provider).await,
        [text("<thinking>"), Err(ProviderError::CutOff)]
    );
}

#[tokio::test]
async fn openai_length_finish_keeps_the_part_then_cut_off() {
    let (url, _server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"half\"},\"finish_reason\":\"length\"}]}\n\n"),
        Step::Write("data: [DONE]\n\n"),
    ]])
    .await;
    assert_eq!(
        collect(&openai(&url, None, Timeouts::default())).await,
        [text("half"), Err(ProviderError::CutOff)]
    );
}

#[tokio::test]
async fn non_streaming_reply_in_both_formats() {
    let openai_reply = r#"{"choices":[{"message":{"content":"Một"},"finish_reason":"stop"}]}"#;
    let anthropic_reply = r#"{"content":[{"type":"thinking","thinking":"x"},{"type":"text","text":"Hai"}],"stop_reason":"end_turn"}"#;
    for (format, reply, expected) in [
        (ApiFormat::OpenAiChat, openai_reply, "Một"),
        (ApiFormat::AnthropicMessages, anthropic_reply, "Hai"),
    ] {
        let (url, server) = server(vec![vec![Step::Write(json_response("200 OK", reply))]]).await;
        let spec = ProviderSpec {
            streaming: false,
            ..spec(format, &url, None)
        };
        let provider = Provider::new(build_client(true).unwrap(), spec).unwrap();
        assert_eq!(collect(&provider).await, [text(expected)]);
        let (requests, _) = server.await.unwrap();
        assert_eq!(body_of(&requests[0])["stream"], false);
    }
}

#[tokio::test]
async fn no_key_sends_no_authorization() {
    let (url, server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: [DONE]\n\n"),
    ]])
    .await;
    assert!(
        collect(&openai(&url, None, Timeouts::default()))
            .await
            .is_empty()
    );
    let (requests, _) = server.await.unwrap();
    assert!(!requests[0].to_ascii_lowercase().contains("authorization"));
}

#[tokio::test]
async fn redirects_are_not_followed() {
    let (url, _server) = server(vec![vec![Step::Write(
        "HTTP/1.1 307 Temporary Redirect\r\nLocation: https://evil.example/steal\r\nContent-Length: 0\r\n\r\n",
    )]])
    .await;
    let pieces = collect(&openai(&url, Some("sk-test"), Timeouts::default())).await;
    assert!(matches!(
        &pieces[..],
        [Err(ProviderError::Http { status: 307, .. })]
    ));
}

#[tokio::test]
async fn error_status_carries_class_and_provider_message() {
    let body = r#"{"error":{"message":"Incorrect API key"}}"#;
    let (url, _server) = server(vec![vec![Step::Write(json_response(
        "401 Unauthorized",
        body,
    ))]])
    .await;
    let pieces = collect(&openai(&url, Some("bad"), Timeouts::default())).await;
    let [
        Err(ProviderError::Http {
            status: 401,
            class: HttpErrorClass::InvalidKey,
            detail: Some(detail),
        }),
    ] = &pieces[..]
    else {
        panic!("unexpected: {pieces:?}");
    };
    assert_eq!(detail.expose(), "Incorrect API key");
}

#[tokio::test]
async fn keep_alives_do_not_extend_the_first_token_timeout() {
    let (url, _server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write(": ping\n\n"),
        Step::Sleep(150),
        Step::Write(": ping\n\n"),
        Step::Sleep(150),
        Step::Write(": ping\n\n"),
        Step::Sleep(1000),
    ]])
    .await;
    let timeouts = Timeouts {
        first_token: Duration::from_millis(250),
        idle: Duration::from_secs(5),
    };
    assert_eq!(
        collect(&openai(&url, None, timeouts)).await,
        [Err(ProviderError::Timeout)]
    );
}

#[tokio::test]
async fn announcements_do_not_end_the_first_token_wait() {
    // Anthropic servers send `message_start` at once; a slow local model must still get the
    // provider's first-token time, not the shorter idle time.
    let (url, _server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"type\":\"message_start\",\"message\":{}}\n\n"),
        Step::Write("data: {\"type\":\"ping\"}\n\n"),
        Step::Sleep(400),
        Step::Write("data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\n"),
        Step::Write("data: {\"type\":\"message_stop\"}\n\n"),
    ]])
    .await;
    let quick_idle = ProviderSpec {
        timeouts: Timeouts {
            first_token: Duration::from_secs(5),
            idle: Duration::from_millis(150),
        },
        ..spec(ApiFormat::AnthropicMessages, &url, None)
    };
    let provider = Provider::new(build_client(true).unwrap(), quick_idle).unwrap();
    assert_eq!(collect(&provider).await, [text("ok")]);
}

#[tokio::test]
async fn idle_timeout_after_text() {
    let (url, _server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n"),
        Step::Sleep(1000),
    ]])
    .await;
    let timeouts = Timeouts {
        first_token: Duration::from_secs(5),
        idle: Duration::from_millis(200),
    };
    assert_eq!(
        collect(&openai(&url, None, timeouts)).await,
        [text("a"), Err(ProviderError::Timeout)]
    );
}

#[tokio::test]
async fn dropping_the_stream_closes_the_connection() {
    let (url, server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n"),
        Step::AwaitClose,
    ]])
    .await;
    let provider = openai(&url, None, Timeouts::default());
    let mut stream = provider.stream(&request());
    let first = stream.next().await.unwrap().unwrap();
    assert_eq!(first, StreamEvent::Text(SensitiveText::new("a")));
    drop(stream);
    let (_, closed) = server.await.unwrap();
    assert!(closed, "server did not see the connection close");
}

#[tokio::test]
async fn reasoning_progress_counts_as_a_first_event_and_says_thinking_once() {
    let reasoning = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"…\"}}]}\n\n";
    let (url, _server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Sleep(150),
        Step::Write(reasoning),
        Step::Sleep(150),
        Step::Write(reasoning),
        Step::Sleep(150),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n"),
    ]])
    .await;
    let timeouts = Timeouts {
        first_token: Duration::from_millis(250),
        idle: Duration::from_secs(5),
    };
    assert_eq!(
        collect(&openai(&url, None, timeouts)).await,
        [text("<thinking>"), text("ok")]
    );
}

#[tokio::test]
async fn body_end_without_finish_is_an_error_but_finish_reason_completes() {
    let (url, _server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"half\"}}]}\n\n"),
    ]])
    .await;
    assert_eq!(
        collect(&openai(&url, None, Timeouts::default())).await,
        [text("half"), Err(ProviderError::Stream)]
    );

    let (url, _server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"all\"},\"finish_reason\":\"stop\"}]}\n\n"),
    ]])
    .await;
    assert_eq!(
        collect(&openai(&url, None, Timeouts::default())).await,
        [text("all")]
    );
}

#[tokio::test]
async fn garbage_is_a_bad_response() {
    let (url, _server) = server(vec![vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: <html>\n\n"),
    ]])
    .await;
    assert_eq!(
        collect(&openai(&url, None, Timeouts::default())).await,
        [Err(ProviderError::BadResponse)]
    );
}

#[tokio::test]
async fn requests_go_to_the_endpoint_url_as_typed() {
    // The API format never adds, drops or changes path segments, query or trailing slash.
    for (format, path) in [
        (
            ApiFormat::OpenAiChat,
            "/openai/deployments/d/chat/completions?api-version=2024-10-21",
        ),
        (ApiFormat::AnthropicMessages, "/proxy/anthropic/"),
        (ApiFormat::AnthropicMessages, "/v1/messages?beta=true"),
        (ApiFormat::OpenAiChat, "/v1"),
    ] {
        let (url, server) = server(vec![vec![
            Step::Write(SSE_HEAD),
            Step::Write("data: [DONE]\n\n"),
        ]])
        .await;
        let provider = Provider::new(
            build_client(true).unwrap(),
            spec(format, &format!("{url}{path}"), None),
        )
        .unwrap();
        let _ = collect(&provider).await;
        let (requests, _) = server.await.unwrap();
        assert!(
            requests[0].starts_with(&format!("POST {path} HTTP/1.1")),
            "{format:?} {path}: {}",
            requests[0].lines().next().unwrap_or_default()
        );
    }
}

#[tokio::test]
async fn connection_test_is_one_small_request_with_the_model() {
    let reply = r#"{"content":[{"type":"text","text":"OK"}],"stop_reason":"end_turn"}"#;
    let (url, server) = server(vec![vec![Step::Write(json_response("200 OK", reply))]]).await;
    let provider = Provider::new(
        build_client(true).unwrap(),
        spec(
            ApiFormat::AnthropicMessages,
            &format!("{url}/v1/messages"),
            Some("sk-ant"),
        ),
    )
    .unwrap();
    provider.test_connection().await.unwrap();
    let (requests, _) = server.await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("POST /v1/messages "));
    assert!(requests[0].contains("x-api-key: sk-ant"));
    let body = body_of(&requests[0]);
    assert_eq!(body["model"], "test-model");
    assert_eq!(body["stream"], false);
    assert_eq!(body["max_tokens"], PING_MAX_TOKENS);
    assert!(body.get("system").is_none());
}

#[tokio::test]
async fn connection_test_reports_a_missing_endpoint() {
    let (url, _server) = server(vec![vec![Step::Write(json_response(
        "404 Not Found",
        r#"{"error":{"message":"Not Found"}}"#,
    ))]])
    .await;
    let error = openai(&url, None, Timeouts::default())
        .test_connection()
        .await
        .unwrap_err();
    assert!(matches!(error, ProviderError::Http { status: 404, .. }));
}

#[tokio::test]
async fn connection_test_rejects_a_reply_in_another_format() {
    // A captive portal or proxy page answering 200 is not a working provider.
    let (url, _server) = server(vec![vec![Step::Write("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\nContent-Length: 13\r\n\r\n<html></html>")]])
    .await;
    let error = openai(&url, None, Timeouts::default())
        .test_connection()
        .await
        .unwrap_err();
    assert_eq!(error, ProviderError::BadResponse);
}

#[tokio::test]
async fn connection_test_reports_a_bad_key() {
    let body = r#"{"error":{"message":"Authentication Fails","type":"authentication_error"}}"#;
    let (url, _server) = server(vec![vec![Step::Write(json_response(
        "401 Unauthorized",
        body,
    ))]])
    .await;
    let error = openai(&url, Some("bad"), Timeouts::default())
        .test_connection()
        .await
        .unwrap_err();
    assert_eq!(error.code(), "invalidKey");
}
