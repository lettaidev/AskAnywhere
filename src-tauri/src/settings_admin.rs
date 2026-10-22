//! Changing settings from the settings window: preferences, the main hotkey, commands and
//! import. Every change is saved first, then the popup is told to reload its commands and
//! preferences (`settings:changed`). Errors are codes the window translates.

use askanywhere_core::settings::settings_import_export::{self, ImportSummary};
use askanywhere_core::settings::{Settings, SettingsStore, TryUpdateError};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::app_state::AppServices;
use crate::hotkey_manager::{HotkeyManager, main_hotkey};
use crate::hotkey_text;
use crate::popup_window::POPUP_LABEL;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportView {
    providers: usize,
    commands: usize,
    skipped: usize,
    /// The file's hotkey could not be registered: the current one stays.
    hotkey_kept: bool,
}

/// Applies `change` and saves; nothing is written when it refuses.
pub fn change<R: Runtime, T>(
    app: &AppHandle<R>,
    change: impl FnOnce(&mut Settings) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    let out = store(app)?.try_update(change).map_err(|e| match e {
        TryUpdateError::Refused(code) => code,
        TryUpdateError::Settings(e) => {
            tracing::warn!(error = %e, "settings not saved");
            "notSaved"
        }
    })?;
    notify_popup(app);
    Ok(out)
}

/// The popup reloads commands and preferences (it stays warm while hidden).
pub fn notify_popup<R: Runtime>(app: &AppHandle<R>) {
    if let Err(e) = app.emit_to(POPUP_LABEL, "settings:changed", ()) {
        tracing::warn!(error = %e, "popup not told about changed settings");
    }
}

/// Makes `text` the main hotkey and saves it; returns its display form. The old hotkey
/// keeps working if the new one is taken or cannot be saved.
pub fn set_hotkey<R: Runtime>(app: &AppHandle<R>, text: &str) -> Result<String, &'static str> {
    let shortcut = hotkey_text::parse(text)?;
    if store(app)?.read_only().is_some() {
        return Err("readOnly");
    }
    let old = app.state::<HotkeyManager>().main();
    if !apply_hotkey(app, shortcut) {
        return Err("hotkeyInUse");
    }
    let stored = (shortcut != main_hotkey()).then(|| hotkey_text::format(&shortcut));
    if let Err(code) = change(app, |s| {
        s.hotkey = stored;
        Ok(())
    }) {
        apply_hotkey(app, old);
        return Err(code);
    }
    tracing::info!("main hotkey changed");
    Ok(hotkey_text::format(&shortcut))
}

/// Merges an exported settings file. Imported providers get new ids and no key.
pub fn import<R: Runtime>(app: &AppHandle<R>, bytes: &[u8]) -> Result<ImportView, &'static str> {
    let imported = settings_import_export::parse(bytes)?;
    let old_hotkey = store(app)?.get().hotkey.clone();
    let summary: ImportSummary = change(app, |s| Ok(settings_import_export::merge(s, imported)))?;
    let new_hotkey = store(app)?.get().hotkey.clone();
    let mut hotkey_kept = false;
    if new_hotkey != old_hotkey {
        let shortcut = new_hotkey
            .as_deref()
            .map_or(Ok(main_hotkey()), hotkey_text::parse);
        if !shortcut.is_ok_and(|s| apply_hotkey(app, s)) {
            hotkey_kept = true;
            change(app, |s| {
                s.hotkey = old_hotkey;
                Ok(())
            })?;
        }
    }
    tracing::info!(
        providers = summary.providers,
        commands = summary.commands,
        skipped = summary.skipped,
        hotkey_kept,
        "settings imported"
    );
    Ok(ImportView {
        providers: summary.providers,
        commands: summary.commands,
        skipped: summary.skipped,
        hotkey_kept,
    })
}

/// Registers `shortcut` as the main hotkey (or remembers it while paused).
fn apply_hotkey<R: Runtime>(app: &AppHandle<R>, shortcut: Shortcut) -> bool {
    let shortcuts = app.global_shortcut();
    app.state::<HotkeyManager>().change_main(
        shortcut,
        |new| match shortcuts.register(new) {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "new hotkey not registered");
                false
            }
        },
        |old| {
            if let Err(e) = shortcuts.unregister(old) {
                tracing::warn!(error = %e, "old hotkey not released");
            }
        },
    )
}

fn store<R: Runtime>(app: &AppHandle<R>) -> Result<&SettingsStore, &'static str> {
    app.state::<AppServices>()
        .inner()
        .settings()
        .ok_or("settingsUnavailable")
}
