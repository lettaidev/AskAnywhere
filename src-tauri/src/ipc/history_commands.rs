//! History window commands: list/search, one full entry, copy again, delete, clear. Granted
//! to the history window only, except `history_clear`, which the settings window may call
//! too (Privacy → Delete history: it removes text, never shows it). Async: decrypting and
//! rewriting the file must not block the main thread.

use askanywhere_core::builtin_commands;
use askanywhere_core::command_catalog;
use askanywhere_core::history::{HistoryEntry, HistoryStore};
use askanywhere_platform::windows::clipboard_paste;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::app_state::AppServices;
use crate::history_window::HISTORY_LABEL;
use crate::hotkey_manager::HotkeyManager;

/// Characters of each text in the list (full text via `history_entry`).
const PREVIEW_CHARS: usize = 240;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryListView {
    /// History is on (new answers are saved).
    enabled: bool,
    items: Vec<HistoryItemView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItemView {
    id: String,
    ts: u64,
    app: String,
    command: Option<CommandLabel>,
    prompt: Option<String>,
    input: Option<String>,
    output: String,
    /// The answer was about a screen area (the image is never stored).
    screen_area: bool,
}

/// How the window names the command (the popup's naming: the user's name, or the built-in's
/// in the interface language).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandLabel {
    /// The user's emoji; empty: the built-in's `icon`.
    emoji: String,
    icon: &'static str,
    name: Option<String>,
    name_vi: Option<&'static str>,
    name_en: Option<&'static str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntryView {
    prompt: Option<String>,
    input: Option<String>,
    output: String,
    screen_area: bool,
}

fn store(services: &AppServices) -> Result<&HistoryStore, &'static str> {
    services.history().ok_or("historyUnavailable")
}

fn find(history: &HistoryStore, id: &str) -> Result<HistoryEntry, &'static str> {
    history
        .entry(id)
        .map_err(|_| "historyUnreadable")?
        .ok_or("historyEntryGone")
}

fn preview(text: &str) -> String {
    text.chars().take(PREVIEW_CHARS).collect()
}

/// Entries matching `query` (all when empty), newest first. Decrypting every entry is slow
/// for a big file, so it runs on the blocking pool, not beside the answer streams.
#[tauri::command]
pub async fn history_list<R: Runtime>(
    app: AppHandle<R>,
    query: String,
) -> Result<HistoryListView, &'static str> {
    tauri::async_runtime::spawn_blocking(move || list(&app, &query))
        .await
        .map_err(|_| "historyUnreadable")?
}

fn list<R: Runtime>(app: &AppHandle<R>, query: &str) -> Result<HistoryListView, &'static str> {
    let services = app.state::<AppServices>();
    let history = store(&services)?;
    let settings = services.settings().map(|s| s.get()).unwrap_or_default();
    let commands = command_catalog::commands(&settings);
    let label = |id: &str| -> CommandLabel {
        let builtin = builtin_commands::find(id);
        let own = commands.iter().find(|c| c.id == id);
        CommandLabel {
            emoji: own.map_or_else(String::new, |c| c.emoji.clone()),
            icon: builtin.map_or("", |c| c.icon),
            name: own.and_then(|c| c.name.clone()),
            name_vi: builtin.map(|c| c.name_vi),
            name_en: builtin.map(|c| c.name_en),
        }
    };
    let items = history
        .entries()
        .map_err(|_| "historyUnreadable")?
        .into_iter()
        .filter(|entry| entry.matches(query))
        .map(|entry| HistoryItemView {
            command: entry.command.as_deref().map(label),
            prompt: entry.prompt.map(|t| preview(t.expose())),
            input: entry.input.map(|t| preview(t.expose())),
            output: preview(entry.output.expose()),
            screen_area: entry.screen_area,
            id: entry.id,
            ts: entry.ts,
            app: entry.app,
        })
        .collect();
    Ok(HistoryListView {
        enabled: services.history_enabled(),
        items,
    })
}

/// Entry `id` in full.
#[tauri::command(async)]
pub fn history_entry<R: Runtime>(
    app: AppHandle<R>,
    id: String,
) -> Result<HistoryEntryView, &'static str> {
    let services = app.state::<AppServices>();
    let entry = find(store(&services)?, &id)?;
    Ok(HistoryEntryView {
        prompt: entry.prompt.map(|t| t.into_exposed()),
        input: entry.input.map(|t| t.into_exposed()),
        output: entry.output.into_exposed(),
        screen_area: entry.screen_area,
    })
}

/// Puts entry `id`'s answer on the clipboard (an ordinary copy: no restore). Refused while a
/// capture or paste uses the clipboard.
#[tauri::command(async)]
pub fn history_copy<R: Runtime>(app: AppHandle<R>, id: String) -> Result<(), &'static str> {
    if app.state::<HotkeyManager>().is_busy() {
        return Err("busy");
    }
    let services = app.state::<AppServices>();
    let entry = find(store(&services)?, &id)?;
    if clipboard_paste::copy(&entry.output) {
        Ok(())
    } else {
        Err("copyFailed")
    }
}

#[tauri::command(async)]
pub fn history_delete<R: Runtime>(app: AppHandle<R>, id: String) -> Result<(), &'static str> {
    let services = app.state::<AppServices>();
    store(&services)?
        .delete(&id)
        .map_err(|_| "historyNotSaved")?;
    Ok(())
}

/// Deletes the whole history file.
#[tauri::command(async)]
pub fn history_clear<R: Runtime>(app: AppHandle<R>) -> Result<(), &'static str> {
    let services = app.state::<AppServices>();
    store(&services)?.clear().map_err(|_| "historyNotSaved")?;
    tracing::info!("history cleared");
    let _ = app.emit_to(HISTORY_LABEL, "history:changed", ());
    Ok(())
}
