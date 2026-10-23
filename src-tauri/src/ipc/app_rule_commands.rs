//! Settings window commands for the Per-app and Privacy tabs: app rules (built-in presets
//! plus the user's changes), the running-app picker and the privacy status. Granted to the
//! `settings` window only. All async: settings-file I/O and window enumeration stay off the
//! main thread.

use std::collections::{BTreeMap, HashMap};

use askanywhere_core::app_rules::{
    self, AppRule, CaptureStrategy, NewlineKey, PasteFormat, RiskClass,
    builtin_app_presets::PRESETS,
};
use askanywhere_platform::windows::{clipboard_history_settings, running_apps};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};

use crate::app_state::AppServices;
use crate::settings_admin;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppRuleView {
    /// Exe file name as shipped for presets, else as the user added it (lowercase).
    exe: String,
    /// Friendly name, when the app is running now.
    app_name: Option<String>,
    /// Has a built-in rule.
    builtin: bool,
    /// The user changed it (Reset brings back the built-in rule).
    customized: bool,
    risk_class: RiskClass,
    newline_key: NewlineKey,
    capture_strategy: CaptureStrategy,
    paste_format: PasteFormat,
    blocked: bool,
    pinned_commands: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppRulesView {
    apps: Vec<AppRuleView>,
    read_only: bool,
}

/// One app's rule as the editor saves it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppRuleInput {
    exe: String,
    risk_class: RiskClass,
    newline_key: NewlineKey,
    capture_strategy: CaptureStrategy,
    paste_format: PasteFormat,
    blocked: bool,
    pinned_commands: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningAppView {
    exe: String,
    app_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyView {
    share_app_name: bool,
    capture_uia_only: bool,
    /// Windows clipboard history (Win+V) is on.
    clipboard_history: bool,
    /// Windows syncs copied text to the user's other devices.
    clipboard_cloud_sync: bool,
    /// The user agreed to Ctrl+C capture while history or sync is on.
    clipboard_history_ack: bool,
    read_only: bool,
}

/// Built-in apps and the user's own, sorted by exe name.
#[tauri::command(async)]
pub fn app_rules_list<R: Runtime>(app: AppHandle<R>) -> Result<AppRulesView, &'static str> {
    let services = app.state::<AppServices>();
    let store = services.settings().ok_or("settingsUnavailable")?;
    let settings = store.get();
    let running: HashMap<String, String> = running_apps::running_apps()
        .into_iter()
        .map(|a| (app_rules::app_key(&a.exe_name), a.app_name))
        .collect();
    let mut exes: BTreeMap<String, String> = PRESETS
        .iter()
        .map(|preset| (app_rules::app_key(preset.exe), preset.exe.to_owned()))
        .collect();
    for key in settings.app_rules.keys() {
        exes.entry(key.clone()).or_insert_with(|| key.clone());
    }
    let apps = exes
        .into_iter()
        .map(|(key, exe)| {
            let rule: AppRule = app_rules::resolve(&exe, false, &settings.app_rules);
            AppRuleView {
                app_name: running.get(&key).cloned(),
                builtin: app_rules::builtin_app_presets::find(&exe).is_some(),
                customized: settings.app_rules.contains_key(&key),
                risk_class: rule.risk_class,
                newline_key: rule.newline_key,
                capture_strategy: rule.capture_strategy,
                paste_format: rule.paste_format,
                blocked: rule.blocked,
                pinned_commands: app_rules::pinned_commands(&exe, &settings.app_rules),
                exe,
            }
        })
        .collect();
    Ok(AppRulesView {
        apps,
        read_only: store.read_only().is_some(),
    })
}

#[tauri::command(async)]
pub fn app_rule_save<R: Runtime>(
    app: AppHandle<R>,
    rule: AppRuleInput,
) -> Result<(), &'static str> {
    let AppRuleInput {
        exe,
        risk_class,
        newline_key,
        capture_strategy,
        paste_format,
        blocked,
        pinned_commands,
    } = rule;
    let rule = AppRule {
        risk_class,
        newline_key,
        capture_strategy,
        paste_format,
        blocked,
    };
    settings_admin::change(&app, |s| s.save_app_rule(&exe, rule, pinned_commands))
}

/// Back to the built-in rule (an app without one leaves the list).
#[tauri::command(async)]
pub fn app_rule_reset<R: Runtime>(app: AppHandle<R>, exe: String) -> Result<(), &'static str> {
    settings_admin::change(&app, |s| {
        s.reset_app_rule(&exe);
        Ok(())
    })
}

/// Apps with a window open now, for the picker (names only, never window titles).
#[tauri::command(async)]
pub fn running_apps_list() -> Vec<RunningAppView> {
    running_apps::running_apps()
        .into_iter()
        .map(|a| RunningAppView {
            exe: a.exe_name,
            app_name: a.app_name,
        })
        .collect()
}

#[tauri::command(async)]
pub fn privacy_view<R: Runtime>(app: AppHandle<R>) -> Result<PrivacyView, &'static str> {
    let services = app.state::<AppServices>();
    let store = services.settings().ok_or("settingsUnavailable")?;
    let settings = store.get();
    let windows = clipboard_history_settings::read();
    Ok(PrivacyView {
        share_app_name: settings.share_app_name,
        capture_uia_only: settings.capture_uia_only,
        clipboard_history: windows.history,
        clipboard_cloud_sync: windows.cloud_sync,
        clipboard_history_ack: settings.clipboard_history_ack,
        read_only: store.read_only().is_some(),
    })
}
