//! First-run guide: welcome → provider and key → hotkey → try it in Notepad → done. Opened at
//! start while no provider is set up and the guide was never finished or closed; closing it
//! at any step counts as done (the tray and Settings stay available). Its capability grants
//! only provider setup, the hotkey text and closing itself.

use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::app_state::AppServices;
use crate::settings_admin;
use crate::tool_window::{self, ToolWindow};

pub const ONBOARDING_LABEL: &str = "onboarding";

/// The only site the guide may open (free Gemini API key page).
pub const KEY_PAGE_HOST: &str = "aistudio.google.com";

const SPEC: ToolWindow = ToolWindow {
    label: ONBOARDING_LABEL,
    page: "onboarding.html",
    size: (560.0, 640.0),
    min_size: (440.0, 480.0),
};

/// Whether the guide should open at start.
pub fn wanted<R: Runtime>(app: &AppHandle<R>) -> bool {
    let services = app.state::<AppServices>();
    services.settings().is_some_and(|s| {
        !s.get().onboarding_done && s.get().providers.is_empty() && s.read_only().is_none()
    })
}

/// Shows the guide (never on the main thread).
pub fn open<R: Runtime>(app: &AppHandle<R>) {
    tool_window::open(app, &SPEC, None);
}

/// The guide window is gone: it never opens by itself again.
pub fn closed<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let done = settings_admin::change(&app, |s| {
            s.onboarding_done = true;
            Ok(())
        });
        if let Err(code) = done {
            tracing::warn!(code, "first-run guide state not saved");
        }
    });
}

/// The guide's Finish button: closes the guide window only (async: closing a webview from
/// the main thread's command handler would wait on itself).
#[tauri::command]
pub async fn close_onboarding<R: Runtime>(app: AppHandle<R>) {
    if let Some(window) = app.get_webview_window(ONBOARDING_LABEL)
        && let Err(e) = window.close()
    {
        tracing::warn!(error = %e, "guide window not closed");
    }
}

/// A result was pasted or copied: the guide's try-it step is done (no text is sent).
pub fn try_it_done<R: Runtime>(app: &AppHandle<R>) {
    if app.get_webview_window(ONBOARDING_LABEL).is_some() {
        let _ = app.emit_to(ONBOARDING_LABEL, "onboarding:try-it-done", ());
    }
}
