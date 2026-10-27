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
use crate::hotkey_manager::{HotkeyManager, HotkeySlot, main_hotkey, screen_hotkey};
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
    let out = change_quietly(app, change)?;
    applied(app);
    Ok(out)
}

/// Like [`change`], for a setting nothing else follows (the popup's saved model): no
/// hotkey sync, no `settings:changed` (the popup would redraw), no tray refresh.
pub fn change_quietly<R: Runtime, T>(
    app: &AppHandle<R>,
    change: impl FnOnce(&mut Settings) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    store(app)?.try_update(change).map_err(|e| match e {
        TryUpdateError::Refused(code) => code,
        TryUpdateError::Settings(e) => {
            tracing::warn!(error = %e, "settings not saved");
            "notSaved"
        }
    })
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
/// by another command (checked by the catalog) and not owned by another app. It may not take
/// the screen hotkey's keys either, unless this command already has them (it predates the
/// screen hotkey, which gives way to it).
pub fn save_command<R: Runtime>(
    app: &AppHandle<R>,
    mut input: CommandInput,
) -> Result<String, &'static str> {
    if !input.hotkey.trim().is_empty() {
        let shortcut = hotkey_text::parse(&input.hotkey)?;
        let hotkeys = app.state::<HotkeyManager>();
        let settings = store(app)?.get();
        let kept = input
            .id
            .as_deref()
            .is_some_and(|id| command_holds(&settings, shortcut, Some(id)));
        if shortcut == hotkeys.main() || (shortcut == hotkeys.screen() && !kept) {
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

/// Makes `text` `slot`'s hotkey (main or screen area) and saves it; returns its display
/// form. It must differ from the other slot and every command hotkey. The old hotkey keeps
/// working if the new one is taken or cannot be saved.
pub fn set_hotkey<R: Runtime>(
    app: &AppHandle<R>,
    text: &str,
    slot: HotkeySlot,
) -> Result<String, &'static str> {
    let shortcut = hotkey_text::parse(text)?;
    if store(app)?.read_only().is_some() {
        return Err("readOnly");
    }
    let used_by_command = command_holds(&store(app)?.get(), shortcut, None);
    let hotkeys = app.state::<HotkeyManager>();
    if used_by_command || shortcut == hotkeys.shortcut(other(slot)) {
        return Err("hotkeyTaken");
    }
    let old = hotkeys.shortcut(slot);
    if !apply_hotkey(app, slot, shortcut) {
        return Err("hotkeyInUse");
    }
    let stored = (shortcut != default_hotkey(slot)).then(|| hotkey_text::format(&shortcut));
    if let Err(code) = change(app, |s| {
        *saved_hotkey_mut(s, slot) = stored;
        Ok(())
    }) {
        apply_hotkey(app, slot, old);
        return Err(code);
    }
    tracing::info!(?slot, "hotkey changed");
    Ok(hotkey_text::format(&shortcut))
}

/// A command that is on has `shortcut` as its hotkey (command `id` only, when given).
fn command_holds(settings: &Settings, shortcut: Shortcut, id: Option<&str>) -> bool {
    command_catalog::command_hotkeys(settings)
        .iter()
        .any(|(hotkey, command)| {
            hotkey_text::parse(hotkey) == Ok(shortcut) && id.is_none_or(|id| id == command)
        })
}

fn other(slot: HotkeySlot) -> HotkeySlot {
    match slot {
        HotkeySlot::Main => HotkeySlot::Screen,
        HotkeySlot::Screen => HotkeySlot::Main,
    }
}

pub fn default_hotkey(slot: HotkeySlot) -> Shortcut {
    match slot {
        HotkeySlot::Main => main_hotkey(),
        HotkeySlot::Screen => screen_hotkey(),
    }
}

/// The settings field holding `slot`'s hotkey (`None`: the default).
fn saved_hotkey(settings: &Settings, slot: HotkeySlot) -> &Option<String> {
    match slot {
        HotkeySlot::Main => &settings.hotkey,
        HotkeySlot::Screen => &settings.screen_hotkey,
    }
}

fn saved_hotkey_mut(settings: &mut Settings, slot: HotkeySlot) -> &mut Option<String> {
    match slot {
        HotkeySlot::Main => &mut settings.hotkey,
        HotkeySlot::Screen => &mut settings.screen_hotkey,
    }
}

/// Merges an exported settings file. Imported providers get new ids and no key.
pub fn import<R: Runtime>(app: &AppHandle<R>, bytes: &[u8]) -> Result<ImportView, &'static str> {
    let imported = settings_import_export::parse(bytes)?;
    let before = store(app)?.get();
    let hotkeys = app.state::<HotkeyManager>();
    let (main, screen) = (hotkeys.main(), hotkeys.screen());
    // A command that already has the screen hotkey's keys keeps them (the screen hotkey
    // gives way); otherwise a command may not take them.
    let screen_held = command_holds(&before, screen, None);
    let summary: ImportSummary = change(app, |s| {
        let summary = settings_import_export::merge(s, imported);
        // The file's command hotkeys were never checked here: same rules as an edit.
        s.normalize_command_hotkeys(|text| {
            let shortcut = hotkey_text::parse(text)
                .ok()
                .filter(|s| *s != main && (*s != screen || screen_held))?;
            Some(hotkey_text::format(&shortcut))
        });
        Ok(summary)
    })?;
    let mut hotkey_kept = false;
    for slot in [HotkeySlot::Main, HotkeySlot::Screen] {
        let old = saved_hotkey(&before, slot).clone();
        let new = saved_hotkey(&store(app)?.get(), slot).clone();
        if new == old {
            continue;
        }
        let shortcut = new
            .as_deref()
            .map_or(Ok(default_hotkey(slot)), hotkey_text::parse);
        // Kept as it was unless it registers and is not the other slot's hotkey.
        let other_slot = hotkeys.shortcut(other(slot));
        let applied = shortcut.is_ok_and(|s| s != other_slot && apply_hotkey(app, slot, s));
        if !applied {
            hotkey_kept = true;
            change(app, |s| {
                *saved_hotkey_mut(s, slot) = old;
                Ok(())
            })?;
        }
    }
    // Hotkeys moved after the merge's sync: a screen hotkey left out because the old main or
    // a command hotkey had its keys gets them now.
    sync_command_hotkeys(app);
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

/// Registers `shortcut` as `slot`'s hotkey (or remembers it while paused).
fn apply_hotkey<R: Runtime>(app: &AppHandle<R>, slot: HotkeySlot, shortcut: Shortcut) -> bool {
    let shortcuts = app.global_shortcut();
    app.state::<HotkeyManager>().change(
        slot,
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
