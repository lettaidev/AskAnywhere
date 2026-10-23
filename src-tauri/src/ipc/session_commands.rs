//! Popup commands for the open session. All except the lists take the session id and do
//! nothing for a closed or older session. Granted to the `popup` window only.
//!
//! Sync commands run on the main thread, which owns the popup window (needed by the hide
//! path); the slow parts (requests, pastes) run on tasks/workers.

use askanywhere_core::SensitiveText;
use askanywhere_core::builtin_commands::DefaultAction;
use askanywhere_core::command_catalog;
use askanywhere_core::session_state_table::{Effect, SessionEvent};
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use crate::answer_stream;
use crate::app_state::AppServices;
use crate::paste_flow;
use crate::popup_window;
use crate::provider_setup::{self, ProviderStatus};
use crate::session_store::{ApplyAction, RunKind, SessionStore};
use crate::session_view::SessionView;
use crate::{settings_admin, settings_window};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandView {
    id: String,
    emoji: String,
    /// The user's name (`None`: the built-in's own, below).
    name: Option<String>,
    name_vi: &'static str,
    name_en: &'static str,
    default_action: DefaultAction,
}

#[tauri::command]
pub fn session_view<R: Runtime>(app: AppHandle<R>) -> SessionView {
    app.state::<SessionStore>().view()
}

/// Commands that are on, in Alt+1..9 order (the user's order).
#[tauri::command]
pub fn session_commands<R: Runtime>(app: AppHandle<R>) -> Vec<CommandView> {
    let settings = app
        .state::<AppServices>()
        .settings()
        .map(|s| s.get())
        .unwrap_or_default();
    command_catalog::commands(&settings)
        .into_iter()
        .filter(|c| c.enabled)
        .map(|c| CommandView {
            name_vi: c.builtin.map_or("", |b| b.name_vi),
            name_en: c.builtin.map_or("", |b| b.name_en),
            id: c.id,
            emoji: c.emoji,
            name: c.name,
            default_action: c.default_action,
        })
        .collect()
}

#[tauri::command]
pub fn run_command<R: Runtime>(
    app: AppHandle<R>,
    session_id: u64,
    command_id: String,
) -> Result<(), &'static str> {
    let settings = app
        .state::<AppServices>()
        .settings()
        .map(|s| s.get())
        .unwrap_or_default();
    let command = command_catalog::find_enabled(&settings, &command_id).ok_or("unknownCommand")?;
    answer_stream::start(&app, session_id, RunKind::Command(command))
}

#[tauri::command]
pub fn send_prompt<R: Runtime>(
    app: AppHandle<R>,
    session_id: u64,
    text: String,
) -> Result<(), &'static str> {
    answer_stream::start(&app, session_id, RunKind::Prompt(SensitiveText::new(text)))
}

#[tauri::command]
pub fn follow_up<R: Runtime>(
    app: AppHandle<R>,
    session_id: u64,
    text: String,
) -> Result<(), &'static str> {
    answer_stream::start(
        &app,
        session_id,
        RunKind::FollowUp(SensitiveText::new(text)),
    )
}

#[tauri::command]
pub fn regenerate<R: Runtime>(app: AppHandle<R>, session_id: u64) -> Result<(), &'static str> {
    answer_stream::start(&app, session_id, RunKind::Regenerate)
}

/// Stops the answer; the partial answer stays.
#[tauri::command]
pub fn stop<R: Runtime>(app: AppHandle<R>, session_id: u64) {
    let effect = app
        .state::<SessionStore>()
        .event(session_id, SessionEvent::Stop, false);
    if effect == Some(Effect::StopRequest) {
        tracing::info!(session = session_id, "answer stopped");
    }
}

#[tauri::command]
pub fn apply<R: Runtime>(
    app: AppHandle<R>,
    session_id: u64,
    action: ApplyAction,
) -> Result<(), &'static str> {
    paste_flow::apply(&app, session_id, action)
}

/// Esc (outside streaming), the close button.
#[tauri::command]
pub fn close_popup<R: Runtime>(app: AppHandle<R>, session_id: u64) {
    popup_window::close_session(&app, session_id, SessionEvent::Close);
}

#[tauri::command]
pub fn provider_status<R: Runtime>(app: AppHandle<R>) -> ProviderStatus {
    provider_setup::status(&app.state::<AppServices>())
}

/// The answer to the clipboard-history question: `uia_only` false allows Ctrl+C capture
/// from now on, true reads through UI Automation only. The popup closes either way; the
/// user presses the hotkey again. Async: the settings file is written.
#[tauri::command]
pub async fn clipboard_consent<R: Runtime>(
    app: AppHandle<R>,
    session_id: u64,
    uia_only: bool,
) -> Result<(), &'static str> {
    if !app
        .state::<SessionStore>()
        .asks_clipboard_consent(session_id)
    {
        return Err("sessionClosed");
    }
    settings_admin::change(&app, |s| {
        if uia_only {
            s.capture_uia_only = true;
        } else {
            s.clipboard_history_ack = true;
        }
        Ok(())
    })?;
    tracing::info!(uia_only, "clipboard history question answered");
    let main = app.clone();
    let closed = app.run_on_main_thread(move || {
        askanywhere_platform::ffi_guard!((), {
            popup_window::close_session(&main, session_id, SessionEvent::Close)
        })
    });
    if let Err(e) = closed {
        tracing::warn!(error = %e, "popup not closed after the clipboard question");
    }
    Ok(())
}

/// The popup's "Set up provider" / "Settings": closes the popup and opens the settings
/// window. Async: building a window on the main thread deadlocks on Windows.
#[tauri::command]
pub async fn open_settings<R: Runtime>(app: AppHandle<R>) {
    let main = app.clone();
    let hidden = app.run_on_main_thread(move || match main.state::<SessionStore>().current_id() {
        Some(id) => popup_window::close_session(&main, id, SessionEvent::Close),
        None => popup_window::hide(&main),
    });
    if let Err(e) = hidden {
        tracing::warn!(error = %e, "popup not closed before opening settings");
    }
    settings_window::open(&app);
}
