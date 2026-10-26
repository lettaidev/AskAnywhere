//! Settings window commands: General/Advanced/Privacy preferences, the main and screen-area
//! hotkeys, the
//! command list (with command hotkeys), export and import. Granted to the `settings` window only (`ui_prefs` also to the
//! popup). All async: settings-file I/O and hotkey registration stay off the main thread.

use askanywhere_core::builtin_commands::{DEFAULT_RULES, DefaultAction};
use askanywhere_core::command_catalog::{self, CommandInput};
use askanywhere_core::settings::settings_import_export::{self, MAX_IMPORT_BYTES};
use askanywhere_core::settings::{UiLanguage, UiTheme};
use askanywhere_core::text_limits::MAX_INPUT_CHARS_RANGE;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_autostart::AutoLaunchManager;
use tauri_plugin_dialog::Dialog;

use crate::app_state::AppServices;
use crate::hotkey_manager::{HotkeyManager, HotkeySlot, main_hotkey, screen_hotkey};
use crate::hotkey_text;
use crate::settings_admin::{self, ImportView};
use crate::settings_window::SETTINGS_LABEL;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiPrefs {
    language: UiLanguage,
    theme: UiTheme,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralView {
    hotkey: String,
    hotkey_default: String,
    /// The hotkey is registered (false: another app owns it, or hotkeys are paused).
    hotkey_active: bool,
    /// The screen-area hotkey, its default, and whether it is registered (false also when
    /// the main or a command hotkey has the same keys).
    screen_hotkey: String,
    screen_hotkey_default: String,
    screen_hotkey_active: bool,
    /// Hotkeys are paused from the tray (inactive for that reason, not another app).
    paused: bool,
    language: UiLanguage,
    theme: UiTheme,
    close_on_blur: bool,
    /// `None`: startup entry unavailable.
    launch_at_startup: Option<bool>,
    ai_rules: String,
    ai_rules_default: &'static str,
    max_input_chars: u32,
    max_input_range: [u32; 2],
    read_only: bool,
}

/// One preference change.
#[derive(Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum SettingChange {
    Language(UiLanguage),
    Theme(UiTheme),
    CloseOnBlur(bool),
    /// `None`: back to the shipped rules.
    AiRules(Option<String>),
    MaxInputChars(u32),
    LaunchAtStartup(bool),
    /// Tell the AI the app's friendly name.
    ShareAppName(bool),
    /// Read selections through UI Automation only (no Ctrl+C).
    CaptureUiaOnly(bool),
    /// Keep a local history of answers (turning it off keeps the file; Privacy offers to
    /// delete it).
    HistoryEnabled(bool),
    /// Look for a new version at start and once a day.
    UpdateCheck(bool),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandSettingsView {
    id: String,
    builtin: bool,
    enabled: bool,
    /// The user's name (`None`: the built-in's own, below).
    name: Option<String>,
    name_vi: &'static str,
    name_en: &'static str,
    /// The user's emoji; empty: the built-in's `icon` (custom: none).
    emoji: String,
    icon: &'static str,
    instruction: String,
    default_action: DefaultAction,
    answer_language: String,
    /// Own hotkey ("Ctrl+Alt+T"; empty: none).
    hotkey: String,
    /// That hotkey is registered (false: owned by another app, paused, or the command is off).
    hotkey_active: bool,
    provider_id: Option<String>,
    model: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandsView {
    commands: Vec<CommandSettingsView>,
    /// Hotkeys are paused from the tray.
    paused: bool,
    read_only: bool,
}

/// Language and theme, for every window.
#[tauri::command(async)]
pub fn ui_prefs<R: Runtime>(app: AppHandle<R>) -> UiPrefs {
    let settings = app.state::<AppServices>().settings().map(|s| s.get());
    UiPrefs {
        language: settings.as_ref().map_or(UiLanguage::System, |s| s.language),
        theme: settings.as_ref().map_or(UiTheme::System, |s| s.theme),
    }
}

#[tauri::command(async)]
pub fn settings_general<R: Runtime>(app: AppHandle<R>) -> Result<GeneralView, &'static str> {
    let services = app.state::<AppServices>();
    let store = services.settings().ok_or("settingsUnavailable")?;
    let settings = store.get();
    let hotkeys = app.state::<HotkeyManager>();
    Ok(GeneralView {
        hotkey: hotkey_text::format(&hotkeys.main()),
        hotkey_default: hotkey_text::format(&main_hotkey()),
        hotkey_active: hotkeys.is_registered(),
        screen_hotkey: hotkey_text::format(&hotkeys.screen()),
        screen_hotkey_default: hotkey_text::format(&screen_hotkey()),
        screen_hotkey_active: hotkeys.is_active(HotkeySlot::Screen),
        paused: hotkeys.is_paused(),
        language: settings.language,
        theme: settings.theme,
        close_on_blur: settings.close_on_blur,
        launch_at_startup: app
            .try_state::<AutoLaunchManager>()
            .and_then(|launch| launch.is_enabled().ok()),
        ai_rules: settings.ai_rules().to_owned(),
        ai_rules_default: DEFAULT_RULES,
        max_input_chars: u32::try_from(settings.max_input_chars()).unwrap_or(u32::MAX),
        max_input_range: [*MAX_INPUT_CHARS_RANGE.start(), *MAX_INPUT_CHARS_RANGE.end()],
        read_only: store.read_only().is_some(),
    })
}

#[tauri::command(async)]
pub fn setting_set<R: Runtime>(
    app: AppHandle<R>,
    change: SettingChange,
) -> Result<(), &'static str> {
    if let SettingChange::LaunchAtStartup(on) = change {
        let launch = app
            .try_state::<AutoLaunchManager>()
            .ok_or("startupUnavailable")?;
        let done = if on {
            launch.enable()
        } else {
            launch.disable()
        };
        return done.map_err(|e| {
            tracing::warn!(error = %e, on, "startup entry not changed");
            "startupUnavailable"
        });
    }
    settings_admin::change(&app, |s| {
        match change {
            SettingChange::Language(language) => s.language = language,
            SettingChange::Theme(theme) => s.theme = theme,
            SettingChange::CloseOnBlur(on) => s.close_on_blur = on,
            SettingChange::AiRules(rules) => s.set_ai_rules(rules)?,
            SettingChange::MaxInputChars(chars) if MAX_INPUT_CHARS_RANGE.contains(&chars) => {
                s.max_input_chars = chars;
            }
            SettingChange::MaxInputChars(_) => return Err("outOfRange"),
            SettingChange::ShareAppName(on) => s.share_app_name = on,
            SettingChange::CaptureUiaOnly(on) => s.capture_uia_only = on,
            SettingChange::HistoryEnabled(on) => s.history_enabled = on,
            SettingChange::UpdateCheck(on) => s.update_check = on,
            SettingChange::LaunchAtStartup(_) => {}
        }
        Ok(())
    })
}

/// Sets the main hotkey, or the screen-area one with `slot: "screen"` (the first-run guide
/// sends no slot). Returns the hotkey as shown ("Ctrl+Alt+K").
#[tauri::command(async)]
pub fn hotkey_set<R: Runtime>(
    app: AppHandle<R>,
    hotkey: String,
    slot: Option<HotkeySlot>,
) -> Result<String, &'static str> {
    settings_admin::set_hotkey(&app, &hotkey, slot.unwrap_or(HotkeySlot::Main))
}

#[tauri::command(async)]
pub fn commands_list<R: Runtime>(app: AppHandle<R>) -> Result<CommandsView, &'static str> {
    let services = app.state::<AppServices>();
    let store = services.settings().ok_or("settingsUnavailable")?;
    let settings = store.get();
    let hotkeys = app.state::<HotkeyManager>();
    let commands = command_catalog::commands(&settings)
        .into_iter()
        .map(|c| {
            let choice = settings.command_models.get(&c.id);
            CommandSettingsView {
                builtin: c.builtin.is_some(),
                enabled: c.enabled,
                name_vi: c.builtin.map_or("", |b| b.name_vi),
                name_en: c.builtin.map_or("", |b| b.name_en),
                icon: c.builtin.map_or("", |b| b.icon),
                name: c.name,
                emoji: c.emoji,
                instruction: c.instruction,
                default_action: c.default_action,
                answer_language: c.answer_language.unwrap_or_default(),
                hotkey_active: hotkeys.command_hotkey_active(&c.id),
                hotkey: c.hotkey.unwrap_or_default(),
                provider_id: choice.map(|m| m.provider_id.clone()),
                model: choice.and_then(|m| m.model.clone()).unwrap_or_default(),
                id: c.id,
            }
        })
        .collect();
    Ok(CommandsView {
        commands,
        paused: app.state::<HotkeyManager>().is_paused(),
        read_only: store.read_only().is_some(),
    })
}

/// Returns the command id.
#[tauri::command(async)]
pub fn command_save<R: Runtime>(
    app: AppHandle<R>,
    command: CommandInput,
) -> Result<String, &'static str> {
    settings_admin::save_command(&app, command)
}

#[tauri::command(async)]
pub fn command_delete<R: Runtime>(app: AppHandle<R>, id: String) -> Result<(), &'static str> {
    settings_admin::change(&app, |s| s.delete_command(&id))
}

#[tauri::command(async)]
pub fn command_set_enabled<R: Runtime>(
    app: AppHandle<R>,
    id: String,
    enabled: bool,
) -> Result<(), &'static str> {
    settings_admin::change(&app, |s| s.set_command_enabled(&id, enabled))
}

#[tauri::command(async)]
pub fn commands_reorder<R: Runtime>(
    app: AppHandle<R>,
    ids: Vec<String>,
) -> Result<(), &'static str> {
    settings_admin::change(&app, |s| s.reorder_commands(&ids))
}

/// `all`: also removes custom commands.
#[tauri::command(async)]
pub fn commands_restore<R: Runtime>(app: AppHandle<R>, all: bool) -> Result<(), &'static str> {
    settings_admin::change(&app, |s| {
        s.restore_commands(all);
        Ok(())
    })
}

/// Saves the settings (never keys) to a file the user picks. False: cancelled.
#[tauri::command(async)]
pub fn settings_export<R: Runtime>(app: AppHandle<R>) -> Result<bool, &'static str> {
    let store = app
        .state::<AppServices>()
        .inner()
        .settings()
        .ok_or("settingsUnavailable")?;
    let dialog = app.try_state::<Dialog<R>>().ok_or("dialogUnavailable")?;
    let mut picker = dialog
        .file()
        .add_filter("JSON", &["json"])
        .set_file_name("askanywhere-settings.json");
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        picker = picker.set_parent(&window);
    }
    let Some(path) = picker.blocking_save_file() else {
        return Ok(false);
    };
    let path = path.into_path().map_err(|_| "notSaved")?;
    std::fs::write(&path, settings_import_export::export(&store.get())).map_err(|e| {
        tracing::warn!(kind = ?e.kind(), "settings export not written");
        "notSaved"
    })?;
    tracing::info!("settings exported");
    Ok(true)
}

/// Merges a settings file the user picks. `None`: cancelled.
#[tauri::command(async)]
pub fn settings_import<R: Runtime>(app: AppHandle<R>) -> Result<Option<ImportView>, &'static str> {
    let dialog = app.try_state::<Dialog<R>>().ok_or("dialogUnavailable")?;
    let mut picker = dialog.file().add_filter("JSON", &["json"]);
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        picker = picker.set_parent(&window);
    }
    let Some(path) = picker.blocking_pick_file() else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|_| "notSettings")?;
    let too_large = std::fs::metadata(&path)
        .is_ok_and(|m| m.len() > u64::try_from(MAX_IMPORT_BYTES).unwrap_or(u64::MAX));
    if too_large {
        return Err("fileTooLarge");
    }
    let bytes = std::fs::read(&path).map_err(|e| {
        tracing::warn!(kind = ?e.kind(), "settings file not read");
        "notSettings"
    })?;
    settings_admin::import(&app, &bytes).map(Some)
}
