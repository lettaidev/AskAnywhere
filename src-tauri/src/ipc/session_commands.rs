//! Popup commands for the open session. All except the lists take the session id and do
//! nothing for a closed or older session. Granted to the `popup` window only.
//!
//! Sync commands run on the main thread, which owns the popup window (needed by the hide
//! path); the slow parts (requests, pastes) run on tasks/workers.

use askanywhere_core::SensitiveText;
use askanywhere_core::builtin_commands::{BUILTIN_COMMANDS, DefaultAction};
use askanywhere_core::session_state_table::{Effect, SessionEvent};
use secrecy::SecretString;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use crate::answer_stream;
use crate::app_state::AppServices;
use crate::paste_flow;
use crate::popup_window;
use crate::provider_setup::{self, ProviderStatus};
use crate::session_store::{ApplyAction, RunKind, SessionStore};
use crate::session_view::SessionView;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandView {
    id: &'static str,
    emoji: &'static str,
    name_vi: &'static str,
    name_en: &'static str,
    /// `replace`, `insertBelow`, `copy` or `view`.
    default_action: &'static str,
}

#[tauri::command]
pub fn session_view<R: Runtime>(app: AppHandle<R>) -> SessionView {
    app.state::<SessionStore>().view()
}

/// Built-in commands in Alt+1..9 order.
#[tauri::command]
pub fn session_commands() -> Vec<CommandView> {
    BUILTIN_COMMANDS
        .iter()
        .map(|c| CommandView {
            id: c.id,
            emoji: c.emoji,
            name_vi: c.name_vi,
            name_en: c.name_en,
            default_action: match c.default_action {
                DefaultAction::Replace => "replace",
                DefaultAction::InsertBelow => "insertBelow",
                DefaultAction::Copy => "copy",
                DefaultAction::View => "view",
            },
        })
        .collect()
}

#[tauri::command]
pub fn run_command<R: Runtime>(
    app: AppHandle<R>,
    session_id: u64,
    command_id: String,
) -> Result<(), &'static str> {
    answer_stream::start(&app, session_id, RunKind::Command(command_id))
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

/// Temporary popup setup form, after the user confirmed: replace an unusable settings file
/// with defaults.
#[tauri::command]
pub fn settings_reset<R: Runtime>(app: AppHandle<R>) -> Result<(), &'static str> {
    provider_setup::reset_settings(&app.state::<AppServices>())
}

/// Temporary popup setup form. The key is write-only: no command returns it.
#[tauri::command]
pub fn provider_save<R: Runtime>(
    app: AppHandle<R>,
    base_url: String,
    model: String,
    api_key: Option<String>,
) -> Result<(), &'static str> {
    let api_key = api_key
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
        .map(SecretString::from);
    provider_setup::save(&app.state::<AppServices>(), &base_url, &model, api_key)
}
