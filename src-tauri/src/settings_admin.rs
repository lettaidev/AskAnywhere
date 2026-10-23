//! Changing settings from the settings window: preferences, the main hotkey, commands (and
//! their hotkeys) and import. Every change is saved first, then command hotkeys follow the
//! saved list and the popup is told to reload its commands and preferences
//! (`settings:changed`). Errors are codes the window translates.

use askanywhere_core::command_catalog::{self, CommandInput};
use askanywhere_core::settings::settings_import_export::{self, ImportSummary};
use askanywhere_core::settings::{Settings, SettingsStore, TryUpdateError};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::app_state::AppServices;
use crate::hotkey_manager::{HotkeyManager, main_hotkey};
use crate::popup_window::POPUP_LABEL;
use crate::{hotkey_text, tray_menu};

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
    applied(app);
    Ok(out)
}

/// Settings were saved: command hotkeys follow them, the popup reloads, the tray follows the
/// language.
pub fn applied<R: Runtime>(app: &AppHandle<R>) {
    sync_command_hotkeys(app);
    notify_popup(app);
    tray_menu::refresh(app);
}

/// Registers the saved command hotkeys (and releases ones no longer wanted).
pub fn sync_command_hotkeys<R: Runtime>(app: &AppHandle<R>) {
    let Ok(store) = store(app) else {
        return;
    };
    let wanted = || {
        command_catalog::command_hotkeys(&store.get())
            .into_iter()
            .filter_map(|(text, id)| Some((hotkey_text::parse(&text).ok()?, id)))
            .collect()
    };
    let shortcuts = app.global_shortcut();
    app.state::<HotkeyManager>().set_commands(
        wanted,
        |new| match shortcuts.register(new) {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "command hotkey not registered");
                false
            }
        },
        |old| {
            if let Err(e) = shortcuts.unregister(old) {
                tracing::warn!(error = %e, "command hotkey not released");
            }
        },
    );
}

/// Saves a command. Its hotkey must be a valid combination, not the main hotkey, not used
/// by another command (checked by the catalog) and not owned by another app.
pub fn save_command<R: Runtime>(
    app: &AppHandle<R>,
    mut input: CommandInput,
) -> Result<String, &'static str> {
    if !input.hotkey.trim().is_empty() {
        let shortcut = hotkey_text::parse(&input.hotkey)?;
        let hotkeys = app.state::<HotkeyManager>();
        if shortcut == hotkeys.main() {
            return Err("hotkeyTaken");
        }
        input.hotkey = hotkey_text::format(&shortcut);
        if !hotkeys.is_paused() && !hotkeys.holds_command_hotkey(shortcut) {
            // Probe: registering fails if another app owns it. Released again at once; the
            // sync after saving registers it for good.
            let shortcuts = app.global_shortcut();
            if shortcuts.register(shortcut).is_err() {
                return Err("hotkeyInUse");
            }
            let _ = shortcuts.unregister(shortcut);
        }
    }
    change(app, |s| s.save_command(input))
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
    let used_by_command = command_catalog::command_hotkeys(&store(app)?.get())
        .iter()
        .any(|(hotkey, _)| hotkey_text::parse(hotkey) == Ok(shortcut));
    if used_by_command {
        return Err("hotkeyTaken");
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
    let main = app.state::<HotkeyManager>().main();
    let summary: ImportSummary = change(app, |s| {
        let summary = settings_import_export::merge(s, imported);
        // The file's command hotkeys were never checked here: same rules as an edit.
        s.normalize_command_hotkeys(|text| {
            let shortcut = hotkey_text::parse(text).ok().filter(|s| *s != main)?;
            Some(hotkey_text::format(&shortcut))
        });
        Ok(summary)
    })?;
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
