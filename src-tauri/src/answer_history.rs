//! Saves finished answers to the encrypted local history while the user has it on (Privacy).
//! The store lives in the non-roaming local app data folder and is encrypted with DPAPI.

use std::path::Path;

use askanywhere_core::history::{Crypto, HistoryStore};
use askanywhere_platform::windows::{dpapi, durable_file_replace};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::app_state::AppServices;
use crate::history_window::HISTORY_LABEL;
use crate::session_store::SessionStore;

/// The history store in `dir` (`history.jsonl`).
pub fn open_store(dir: &Path) -> HistoryStore {
    HistoryStore::new(
        dir.join("history.jsonl"),
        durable_file_replace::replace,
        Crypto {
            protect: dpapi::protect,
            unprotect: dpapi::unprotect,
        },
    )
}

/// Session `id`'s answer just finished: saves it if history is on (in the background).
pub fn record<R: Runtime>(app: &AppHandle<R>, id: u64) {
    let services = app.state::<AppServices>();
    if !services.history_enabled() || services.history().is_none() {
        return;
    }
    let Some(entry) = app.state::<SessionStore>().history_entry(id) else {
        return;
    };
    if entry.output.expose().trim().is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let services = app.state::<AppServices>();
        let Some(history) = services.history() else {
            return;
        };
        // Asked again at write time: the user may have turned history off (and deleted it)
        // since the answer finished.
        match history.append_if(&entry, || services.history_enabled()) {
            Ok(true) => {
                let _ = app.emit_to(HISTORY_LABEL, "history:changed", ());
            }
            Ok(false) => {}
            Err(e) => tracing::warn!(kind = ?e.kind(), "history entry not saved"),
        }
    });
}
