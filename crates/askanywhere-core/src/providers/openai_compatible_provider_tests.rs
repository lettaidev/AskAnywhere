//! Streaming tests against a scripted local HTTP server.

use std::time::Duration;

use futures_util::StreamExt;
use secrecy::SecretString;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use super::*;
use crate::providers::{ChatMessage, http_client_policy::build_client};

enum Step {
    Write(&'static str),
    Sleep(u64),
    /// Wait until the client closes the connection (true) or 3 s pass (false).
    AwaitClose,
}

const SSE_HEAD: &str =
    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";

/// Serves one connection with `script`. Yields the raw request and whether the client closed.
async fn server(script: Vec<Step>) -> (String, JoinHandle<(String, bool)>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let request = read_request(&mut socket).await;
        let mut closed = false;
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
                    let read = tokio::time::timeout(Duration::from_secs(3), socket.read(&mut buf));
                    closed = matches!(read.await, Ok(Ok(0) | Err(_)));
                }
            }
        }
        (request, closed)
    });
    (base_url, task)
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

fn provider(base_url: &str, key: Option<&str>, timeouts: Timeouts) -> OpenAiCompatible {
    let key = key.map(|k| SecretString::from(k.to_owned()));
    OpenAiCompatible::new(
        build_client(true).unwrap(),
        base_url,
        "test-model".into(),
        key,
        timeouts,
    )
    .unwrap()
}

fn request() -> ChatRequest {
    ChatRequest {
        system: "rules".into(),
        messages: vec![ChatMessage {
            role: Role::User,
            content: SensitiveText::new("xin chào"),
        }],
    }
}

async fn collect(provider: &OpenAiCompatible) -> Vec<Result<String, ProviderError>> {
    provider
        .stream(&request())
        .map(|piece| piece.map(SensitiveText::into_exposed))
        .collect()
        .await
}

#[tokio::test]
async fn streams_text_pieces_until_done() {
    let (url, server) = server(vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n"),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"Xin \"}}]}\n\n: ping\n\n"),
        Step::Sleep(20),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"ch"),
        Step::Write("ào\"},\"finish_reason\":null}]}\n\ndata: [DONE]\n\n"),
    ])
    .await;
    let pieces = collect(&provider(&url, Some("sk-test"), Timeouts::default())).await;
    assert_eq!(pieces, [Ok("Xin ".to_owned()), Ok("chào".to_owned())]);

    let (request, _) = server.await.unwrap();
    assert!(request.starts_with("POST /v1/chat/completions "));
    assert!(request.contains("authorization: Bearer sk-test"));
    let body: serde_json::Value =
        serde_json::from_str(&request[request.find("\r\n\r\n").unwrap() + 4..]).unwrap();
    assert_eq!(body["model"], "test-model");
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][1]["content"], "xin chào");
}

#[tokio::test]
async fn no_key_sends_no_authorization() {
    let (url, server) = server(vec![Step::Write(SSE_HEAD), Step::Write("data: [DONE]\n\n")]).await;
    assert!(
        collect(&provider(&url, None, Timeouts::default()))
            .await
            .is_empty()
    );
    let (request, _) = server.await.unwrap();
    assert!(!request.to_ascii_lowercase().contains("authorization"));
}

#[tokio::test]
async fn redirects_are_not_followed() {
    let (url, _server) = server(vec![Step::Write(
        "HTTP/1.1 307 Temporary Redirect\r\nLocation: https://evil.example/steal\r\nContent-Length: 0\r\n\r\n",
    )])
    .await;
    let pieces = collect(&provider(&url, Some("sk-test"), Timeouts::default())).await;
    assert_eq!(
        pieces,
        [Err(ProviderError::Http {
            status: 307,
            detail: None
        })]
    );
}

#[tokio::test]
async fn error_status_carries_provider_message() {
    let body = r#"{"error":{"message":"Incorrect API key"}}"#;
    let response: &'static str = Box::leak(
        format!("HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len())
            .into_boxed_str(),
    );
    let (url, _server) = server(vec![Step::Write(response)]).await;
    let pieces = collect(&provider(&url, Some("bad"), Timeouts::default())).await;
    let [
        Err(ProviderError::Http {
            status: 401,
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
    let (url, _server) = server(vec![
        Step::Write(SSE_HEAD),
        Step::Write(": ping\n\n"),
        Step::Sleep(150),
        Step::Write(": ping\n\n"),
        Step::Sleep(150),
        Step::Write(": ping\n\n"),
        Step::Sleep(1000),
    ])
    .await;
    let timeouts = Timeouts {
        first_token: Duration::from_millis(250),
        idle: Duration::from_secs(5),
    };
    assert_eq!(
        collect(&provider(&url, None, timeouts)).await,
        [Err(ProviderError::Timeout)]
    );
}

#[tokio::test]
async fn idle_timeout_after_text() {
    let (url, _server) = server(vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n"),
        Step::Sleep(1000),
    ])
    .await;
    let timeouts = Timeouts {
        first_token: Duration::from_secs(5),
        idle: Duration::from_millis(200),
    };
    assert_eq!(
        collect(&provider(&url, None, timeouts)).await,
        [Ok("a".to_owned()), Err(ProviderError::Timeout)]
    );
}

#[tokio::test]
async fn dropping_the_stream_closes_the_connection() {
    let (url, server) = server(vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n"),
        Step::AwaitClose,
    ])
    .await;
    let provider = provider(&url, None, Timeouts::default());
    let mut stream = provider.stream(&request());
    assert_eq!(stream.next().await.unwrap().unwrap().expose(), "a");
    drop(stream);
    let (_, closed) = server.await.unwrap();
    assert!(closed, "server did not see the connection close");
}

#[tokio::test]
async fn reasoning_progress_counts_as_a_first_event() {
    let reasoning = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"…\"}}]}\n\n";
    let (url, _server) = server(vec![
        Step::Write(SSE_HEAD),
        Step::Sleep(150),
        Step::Write(reasoning),
        Step::Sleep(150),
        Step::Write(reasoning),
        Step::Sleep(150),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n"),
    ])
    .await;
    let timeouts = Timeouts {
        first_token: Duration::from_millis(250),
        idle: Duration::from_secs(5),
    };
    assert_eq!(
        collect(&provider(&url, None, timeouts)).await,
        [Ok("ok".to_owned())]
    );
}

#[tokio::test]
async fn cut_off_answer_is_an_error_but_finish_reason_completes() {
    let (url, _server) = server(vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"half\"}}]}\n\n"),
    ])
    .await;
    assert_eq!(
        collect(&provider(&url, None, Timeouts::default())).await,
        [Ok("half".to_owned()), Err(ProviderError::Stream)]
    );

    let (url, _server) = server(vec![
        Step::Write(SSE_HEAD),
        Step::Write("data: {\"choices\":[{\"delta\":{\"content\":\"all\"},\"finish_reason\":\"stop\"}]}\n\n"),
    ])
    .await;
    assert_eq!(
        collect(&provider(&url, None, Timeouts::default())).await,
        [Ok("all".to_owned())]
    );
}

#[tokio::test]
async fn garbage_is_a_bad_response() {
    let (url, _server) = server(vec![Step::Write(SSE_HEAD), Step::Write("data: <html>\n\n")]).await;
    assert_eq!(
        collect(&provider(&url, None, Timeouts::default())).await,
        [Err(ProviderError::BadResponse)]
    );
}
