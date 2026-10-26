//! Runs one request: streams the provider's answer into the session and the popup.
//!
//! Supervised: a panic inside the stream ends the run as failed (never a session stuck in
//! "streaming"). Cancelling (Stop, close, a newer run) aborts the task, which drops the
//! stream and with it the HTTP request.

use std::panic::AssertUnwindSafe;
use std::time::Instant;

use askanywhere_core::providers::{ChatRequest, Provider, StreamEvent};
use askanywhere_core::settings::ModelPick;
use futures_util::{FutureExt, StreamExt};
use tauri::{AppHandle, Manager, Runtime};

use crate::answer_history;
use crate::app_state::AppServices;
use crate::ipc::session_events;
use crate::popup_frame_timing::elapsed_ms;
use crate::provider_setup;
use crate::session_store::{RunKind, SessionStore};
use crate::session_view::SessionError;

/// Starts run `kind` for session `id`, with the model picked in the popup if any. Errors
/// name why nothing started.
pub fn start<R: Runtime>(
    app: &AppHandle<R>,
    id: u64,
    kind: RunKind,
    pick: Option<&ModelPick>,
) -> Result<(), &'static str> {
    let services = app.state::<AppServices>();
    let store = app.state::<SessionStore>();
    // Command ids are built-in names or random custom ids: never user text.
    let kind_name = match &kind {
        RunKind::Command(command) => command.id.clone(),
        RunKind::Prompt(_) => "prompt".into(),
        RunKind::Regenerate => "regenerate".into(),
        RunKind::FollowUp(_) => "followUp".into(),
    };
    let (run, request) = store.start_run(id, kind, &services.request_options())?;
    // Regenerate and follow-ups keep the provider of the session's command.
    let command = store.run_command(id);
    let provider = provider_setup::provider(&services, command.as_deref(), pick);
    // A model id from the settings, never user text.
    let model = provider.as_ref().ok().map(|(_, model)| model.as_str());
    // Whether a screen area goes with it (never the image itself).
    let image = request.messages.iter().any(|m| m.image.is_some());
    tracing::info!(
        session = id,
        run,
        kind = kind_name,
        ?model,
        image,
        "request started"
    );
    let provider = provider.map(|(provider, _)| provider);
    let task_app = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let answer = stream(&task_app, id, run, provider, request);
        if AssertUnwindSafe(answer).catch_unwind().await.is_err() {
            tracing::error!(session = id, run, "answer stream panicked");
            fail(&task_app, id, run, SessionError::app("internal"));
        }
    });
    store.attach_task(id, run, task);
    Ok(())
}

async fn stream<R: Runtime>(
    app: &AppHandle<R>,
    id: u64,
    run: u64,
    provider: Result<Provider, SessionError>,
    request: ChatRequest,
) {
    let started = Instant::now();
    let provider = match provider {
        Ok(provider) => provider,
        Err(error) => return fail(app, id, run, error),
    };
    let store = app.state::<SessionStore>();
    let mut pieces = provider.stream(&request);
    let (mut count, mut first_ms) = (0u32, None);
    while let Some(piece) = pieces.next().await {
        match piece {
            Ok(StreamEvent::Thinking) => session_events::thinking(app, id, run),
            Ok(StreamEvent::Text(text)) => {
                if !store.append(id, run, &text) {
                    return;
                }
                count += 1;
                first_ms.get_or_insert_with(|| elapsed_ms(started));
                session_events::chunk(app, id, run, text.expose());
            }
            Err(error) => return fail(app, id, run, error.into()),
        }
    }
    if store.finish(id, run) {
        let total_ms = elapsed_ms(started);
        tracing::info!(
            session = id,
            run,
            pieces = count,
            ?first_ms,
            total_ms,
            "answer finished"
        );
        answer_history::record(app, id);
        session_events::done(app, id, run);
    }
}

fn fail<R: Runtime>(app: &AppHandle<R>, id: u64, run: u64, error: SessionError) {
    // Code and status only: the provider's message may quote user text.
    tracing::info!(session = id, run, code = error.code, status = ?error.status, "request failed");
    if app.state::<SessionStore>().fail(id, run, error.clone()) {
        session_events::failed(app, id, run, &error);
    }
}
