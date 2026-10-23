//! Live tests against a real provider (network, costs tokens). Ignored by default; run with
//! (PowerShell; the key is read from a file so it stays out of shell history)
//!
//! ```powershell
//! $env:ASKANYWHERE_LIVE_FORMAT = "openai"   # or "anthropic"
//! $env:ASKANYWHERE_LIVE_BASE_URL = "https://api.deepseek.com"   # anthropic: .../anthropic
//! $env:ASKANYWHERE_LIVE_MODEL = "deepseek-flash"
//! $env:ASKANYWHERE_LIVE_API_KEY = Get-Content -Raw path\to\key.txt
//! cargo test -p askanywhere-core --test live_provider_test -- --ignored --nocapture --test-threads=1
//! ```
//!
//! `ASKANYWHERE_LIVE_FORMAT` defaults to `openai`; `ASKANYWHERE_LIVE_API_KEY` is optional
//! (local servers such as Ollama). Without a base URL and model every test prints "skipped"
//! and returns. Answers are printed (model output only, never the key).

// Run by hand to judge answers and latency: printing is the point.
#![allow(clippy::print_stdout)]

use std::time::{Duration, Instant};

use askanywhere_core::SensitiveText;
use askanywhere_core::builtin_commands::DEFAULT_RULES;
use askanywhere_core::command_catalog::{CatalogCommand, find_enabled};
use askanywhere_core::prompt_builder::{self, Task};
use askanywhere_core::providers::http_client_policy::{
    HttpClient, build_client, check_base_url, is_loopback,
};
use askanywhere_core::providers::{
    ApiFormat, ChatRequest, Provider, ProviderError, ProviderSpec, StreamEvent, Timeouts,
};
use askanywhere_core::settings::Settings;
use futures_util::StreamExt;
use secrecy::{ExposeSecret, SecretString};

struct Live {
    format: ApiFormat,
    base_url: String,
    model: String,
    api_key: Option<SecretString>,
    /// One client for every request, like the app: failures must not spoil its pool.
    client: HttpClient,
}

fn live() -> Option<Live> {
    let (Ok(base_url), Ok(model)) = (
        std::env::var("ASKANYWHERE_LIVE_BASE_URL"),
        std::env::var("ASKANYWHERE_LIVE_MODEL"),
    ) else {
        println!("  skipped: ASKANYWHERE_LIVE_BASE_URL / ASKANYWHERE_LIVE_MODEL not set");
        return None;
    };
    let format = match std::env::var("ASKANYWHERE_LIVE_FORMAT").as_deref() {
        Ok("anthropic") => ApiFormat::AnthropicMessages,
        _ => ApiFormat::OpenAiChat,
    };
    let api_key = std::env::var("ASKANYWHERE_LIVE_API_KEY")
        .ok()
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
        .map(SecretString::from);
    let client = build_client(is_loopback(&check_base_url(&base_url).unwrap())).unwrap();
    println!("  format {format:?}");
    Some(Live {
        format,
        base_url,
        model,
        api_key,
        client,
    })
}

impl Live {
    fn spec(&self, model: &str, key: Option<&SecretString>, timeouts: Timeouts) -> ProviderSpec {
        ProviderSpec {
            format: self.format,
            base_url: self.base_url.clone(),
            model: model.to_owned(),
            api_key: key.map(|key| SecretString::from(key.expose_secret().to_owned())),
            streaming: true,
            timeouts,
            max_tokens: 4096,
        }
    }

    fn provider_with(&self, model: &str, key: Option<&SecretString>, t: Timeouts) -> Provider {
        Provider::new(self.client.clone(), self.spec(model, key, t)).unwrap()
    }

    fn provider(&self) -> Provider {
        self.provider_with(&self.model, self.api_key.as_ref(), Timeouts::default())
    }
}

/// The whole answer, with time to "thinking", to the first text and in total.
async fn answer(provider: &Provider, request: &ChatRequest) -> Result<String, ProviderError> {
    let started = Instant::now();
    let (mut thinking, mut first) = (None, None);
    let mut text = String::new();
    let mut pieces = provider.stream(request);
    while let Some(piece) = pieces.next().await {
        match piece? {
            StreamEvent::Thinking => {
                thinking.get_or_insert_with(|| started.elapsed());
            }
            StreamEvent::Text(piece) => {
                text.push_str(piece.expose());
                first.get_or_insert_with(|| started.elapsed());
            }
        }
    }
    println!(
        "  thinking {thinking:?}, first text {first:?}, total {:?}, {} chars",
        started.elapsed(),
        text.chars().count()
    );
    Ok(text)
}

fn command(id: &str) -> CatalogCommand {
    find_enabled(&Settings::default(), id).expect("built-in command")
}

fn prompt(text: &str) -> ChatRequest {
    prompt_builder::build(
        Task::Prompt(&SensitiveText::new(text)),
        None,
        None,
        DEFAULT_RULES,
    )
}

#[tokio::test]
#[ignore = "live provider: needs ASKANYWHERE_LIVE_* env"]
async fn command_regenerate_and_follow_up() {
    let Some(live) = live() else { return };
    let provider = live.provider();

    // Vietnamese typed without diacritics: the rewrite adds multi-byte characters, which must
    // survive being split across network chunks.
    let selection = SensitiveText::new("toi di hoc muon vi troi mua to, toi xin loi co giao");
    let rewrite = command("rewrite");
    let request = prompt_builder::build(
        Task::Command(&rewrite),
        Some(&selection),
        Some("Notepad"),
        DEFAULT_RULES,
    );
    println!("rewrite:");
    let first = answer(&provider, &request).await.unwrap();
    println!("  -> {first}");
    println!("regenerate:");
    let again = answer(&provider, &request).await.unwrap();
    println!("  -> {again}");
    for text in [&first, &again] {
        assert!(!text.trim().is_empty());
        assert!(!text.contains('\u{FFFD}'), "broken UTF-8 in the answer");
    }

    // Follow-up must carry the history: only the first turn names the code word.
    let mut chat = prompt("Remember the code word PINEAPPLE-42. Reply only: ok");
    println!("prompt:");
    let ok = answer(&provider, &chat).await.unwrap();
    println!("  -> {ok}");
    let question = SensitiveText::new("What was the code word? Reply with the code word only.");
    prompt_builder::follow_up(&mut chat, SensitiveText::new(ok), question);
    println!("follow-up:");
    let word = answer(&provider, &chat).await.unwrap();
    println!("  -> {word}");
    // Models may answer with a non-breaking hyphen or another case.
    let word = word.to_uppercase().replace(['\u{2010}', '\u{2011}'], "-");
    assert!(word.contains("PINEAPPLE-42"), "follow-up lost the history");

    let translate = command("translate");
    let request = prompt_builder::build(
        Task::Command(&translate),
        Some(&selection),
        None,
        DEFAULT_RULES,
    );
    println!("translate:");
    let english = answer(&provider, &request).await.unwrap();
    println!("  -> {english}");
    assert!(!english.trim().is_empty());
}

#[tokio::test]
#[ignore = "live provider: needs ASKANYWHERE_LIVE_* env"]
async fn cancel_mid_answer_then_next_request_works() {
    let Some(live) = live() else { return };
    let provider = live.provider();
    let request = prompt("Write a 600-word essay about rivers.");
    let started = Instant::now();
    let mut pieces = provider.stream(&request);
    let mut received = 0;
    while let Some(piece) = pieces.next().await {
        piece.unwrap();
        received += 1;
        if received == 5 {
            break;
        }
    }
    // Dropping the stream closes the connection (checked against a local server in
    // `provider_stream_tests`); here: the shared client stays usable after it.
    drop(pieces);
    println!(
        "  cancelled after {received} pieces at {:?}",
        started.elapsed()
    );
    assert!(received >= 1);

    let next = answer(&provider, &prompt("Reply with the single word: ready")).await;
    assert!(!next.unwrap().trim().is_empty());
}

#[tokio::test]
#[ignore = "live provider: needs ASKANYWHERE_LIVE_* env"]
async fn errors_then_recovery() {
    let Some(live) = live() else { return };
    let request = prompt("Reply with the single word: ready");
    let defaults = Timeouts::default();

    if live.api_key.is_some() {
        let bad_key = SecretString::from("sk-invalid0000");
        let error = answer(
            &live.provider_with(&live.model, Some(&bad_key), defaults),
            &request,
        )
        .await
        .unwrap_err();
        println!("  bad key -> {} {error:?}", error.code());
        assert!(matches!(
            error,
            ProviderError::Http {
                status: 401 | 403,
                ..
            }
        ));
    }

    // Some local servers (llama.cpp) answer with whatever model is loaded.
    let bad_model =
        live.provider_with("no-such-model-askanywhere", live.api_key.as_ref(), defaults);
    match answer(&bad_model, &request).await {
        Ok(_) => println!("  bad model -> accepted by this server (no check)"),
        Err(error) => {
            println!("  bad model -> {} {error:?}", error.code());
            assert!(matches!(
                error,
                ProviderError::Http {
                    status: 400 | 404 | 422,
                    ..
                }
            ));
        }
    }

    // Nothing listens on port 9 (discard) here: refused connection, before any key is sent.
    let offline = ProviderSpec {
        base_url: "http://127.0.0.1:9/v1".into(),
        ..live.spec(&live.model, None, defaults)
    };
    let offline = Provider::new(build_client(true).unwrap(), offline).unwrap();
    let error = answer(&offline, &request).await.unwrap_err();
    println!("  offline -> {}", error.code());
    assert_eq!(error, ProviderError::Connect);

    let impatient = Timeouts {
        first_token: Duration::from_millis(1),
        idle: defaults.idle,
    };
    let slow = live.provider_with(&live.model, live.api_key.as_ref(), impatient);
    let error = answer(&slow, &request).await.unwrap_err();
    println!("  first-token timeout -> {}", error.code());
    assert_eq!(error, ProviderError::Timeout);

    // The same client keeps working after every failure.
    let recovered = answer(&live.provider(), &request).await.unwrap();
    println!("  recovered -> {recovered}");
    assert!(!recovered.trim().is_empty());
}

#[tokio::test]
#[ignore = "live provider: needs ASKANYWHERE_LIVE_* env"]
async fn non_streaming_and_connection_test() {
    let Some(live) = live() else { return };
    let spec = ProviderSpec {
        streaming: false,
        ..live.spec(&live.model, live.api_key.as_ref(), Timeouts::default())
    };
    let provider = Provider::new(live.client.clone(), spec).unwrap();
    println!("non-streaming:");
    let reply = answer(&provider, &prompt("Reply with the single word: ready"))
        .await
        .unwrap();
    println!("  -> {reply}");
    assert!(!reply.trim().is_empty());

    let check = live.provider().test_connection().await.unwrap();
    match &check.models {
        Some(models) => println!("  models: {models:?}"),
        None => println!("  no model list; small request succeeded"),
    }
}
