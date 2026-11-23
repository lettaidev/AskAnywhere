//! AskAnywhere app shell: wires windows, plugins and IPC commands.

mod answer_history;
mod answer_stream;
mod app_quit;
mod app_state;
mod app_updater;
mod capture_flow;
mod history_window;
mod hotkey_manager;
mod hotkey_text;
mod ipc;
mod latency_stats;
mod launch_screen;
mod main_thread_watchdog;
mod navigation_guard;
mod onboarding_window;
mod paste_flow;
mod paste_retry;
mod popup_frame_timing;
mod popup_placement;
mod popup_recovery;
mod popup_window;
mod provider_admin;
mod provider_setup;
mod screen_capture_flow;
mod session_store;
mod session_view;
mod settings_admin;
mod settings_window;
mod tool_window;
mod tray_menu;
mod uninstall_cleanup;

use std::time::Instant;

use askanywhere_core::session_state_table::SessionEvent;
use tauri::{AppHandle, Manager, Runtime};

use app_state::AppServices;
use hotkey_manager::{HotkeyManager, HotkeySlot};
use ipc::{
    app_rule_commands, history_commands, provider_commands, session_commands, settings_commands,
};
use popup_frame_timing::FrameTiming;
use popup_window::PopupState;
use session_store::SessionStore;

/// Popup reports its first painted frame after a show (`seq`), or page load (`seq == 0`).
#[tauri::command]
fn popup_frame_presented<R: Runtime>(app: AppHandle<R>, seq: u64, has_focus: bool) {
    if seq == 0 {
        popup_recovery::mark_ready();
    }
    popup_frame_timing::frame_presented(&app, seq, has_focus);
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: &'static str,
    /// The "check for updates" setting.
    update_check: bool,
    /// A newer version found by the last check.
    update_version: Option<String>,
}

/// Version and update state for the About tab.
#[tauri::command(async)]
fn app_info<R: Runtime>(app: AppHandle<R>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        update_check: app
            .state::<AppServices>()
            .settings()
            .is_none_or(|s| s.get().update_check),
        update_version: app.state::<app_updater::UpdateState>().found_version(),
    }
}

/// Checks for a newer version now (About tab); returns it, if any.
#[tauri::command]
async fn update_check<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, &'static str> {
    app_updater::check(&app).await
}

/// Installs the found update and restarts (About tab). Returns only on failure.
#[tauri::command]
async fn update_install<R: Runtime>(app: AppHandle<R>) -> Result<(), &'static str> {
    tauri::async_runtime::spawn_blocking(move || app_updater::install(&app))
        .await
        .map_err(|_| "updateFailed")?
}

/// Opens a link from an answer in the system browser, after the user confirmed it (popup
/// only, see the capabilities).
#[tauri::command]
fn open_link(url: String) -> Result<(), &'static str> {
    let parsed = tauri::Url::parse(&url).map_err(|_| "invalidLink")?;
    let web = matches!(parsed.scheme(), "http" | "https");
    if !web || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("invalidLink");
    }
    // Scheme only: the URL may carry user or model text.
    tracing::info!(scheme = parsed.scheme(), "opening link in browser");
    if askanywhere_platform::windows::browser_launcher::open_url(parsed.as_str()) {
        Ok(())
    } else {
        Err("browserFailed")
    }
}

/// Runtime-agnostic part of the app, shared by `run()` and the IPC/ACL tests.
fn configure<R: Runtime>(builder: tauri::Builder<R>, process_start: Instant) -> tauri::Builder<R> {
    builder
        .manage(HotkeyManager::default())
        .manage(PopupState::default())
        .manage(FrameTiming::new(process_start))
        .manage(SessionStore::default())
        .manage(AppServices::default())
        .manage(app_updater::UpdateState::default())
        .plugin(navigation_guard::init())
        .on_window_event(|window, event| {
            // Runs inside tao's window procedure, hence the guard.
            askanywhere_platform::ffi_guard!((), {
                let app = window.app_handle();
                if window.label() == onboarding_window::ONBOARDING_LABEL {
                    if matches!(event, tauri::WindowEvent::Destroyed) {
                        onboarding_window::closed(app);
                    }
                    return;
                }
                if window.label() != popup_window::POPUP_LABEL {
                    return;
                }
                if matches!(event, tauri::WindowEvent::Destroyed) {
                    popup_recovery::on_destroyed(app);
                    return;
                }
                let id = app.state::<SessionStore>().current_id();
                match (event, id) {
                    // Alt+F4 / close button hide the popup (never quit: it is the only window).
                    (tauri::WindowEvent::CloseRequested { api, .. }, id) => {
                        api.prevent_close();
                        match id {
                            Some(id) => {
                                popup_window::close_session(app, id, SessionEvent::Close);
                            }
                            None => popup_window::hide(app),
                        }
                    }
                    (tauri::WindowEvent::Focused(false), Some(id)) => {
                        popup_window::close_session(app, id, SessionEvent::Blur);
                    }
                    _ => {}
                }
            })
        })
        .invoke_handler(tauri::generate_handler![
            popup_frame_presented,
            open_link,
            app_info,
            update_check,
            update_install,
            onboarding_window::close_onboarding,
            launch_screen::close_launch_screen,
            session_commands::session_view,
            session_commands::session_commands,
            session_commands::run_command,
            session_commands::send_prompt,
            session_commands::follow_up,
            session_commands::regenerate,
            session_commands::stop,
            session_commands::apply,
            session_commands::close_popup,
            session_commands::provider_status,
            session_commands::open_settings,
            session_commands::quit_app,
            session_commands::capture_screen_area,
            session_commands::model_pick_save,
            provider_commands::providers_list,
            provider_commands::provider_upsert,
            provider_commands::provider_delete,
            provider_commands::provider_set_default,
            provider_commands::provider_test,
            provider_commands::settings_reset,
            settings_commands::ui_prefs,
            settings_commands::settings_general,
            settings_commands::setting_set,
            settings_commands::hotkey_set,
            settings_commands::commands_list,
            settings_commands::command_save,
            settings_commands::command_delete,
            settings_commands::command_set_enabled,
            settings_commands::commands_reorder,
            settings_commands::commands_restore,
            settings_commands::settings_export,
            settings_commands::settings_import,
            app_rule_commands::app_rules_list,
            app_rule_commands::app_rule_save,
            app_rule_commands::app_rule_reset,
            app_rule_commands::running_apps_list,
            app_rule_commands::privacy_view,
            history_commands::history_list,
            history_commands::history_entry,
            history_commands::history_copy,
            history_commands::history_delete,
            history_commands::history_clear,
        ])
}

/// Runs the uninstaller's cleanup when `first_arg` asks for it; returns its exit code.
pub fn uninstall_cleanup(first_arg: Option<std::ffi::OsString>) -> Option<i32> {
    (first_arg? == uninstall_cleanup::FLAG).then(uninstall_cleanup::run)
}

pub fn run() {
    let process_start = Instant::now();
    // Before anything can panic: panic payloads may hold user text.
    askanywhere_core::logging::install_redacting_panic_hook();

    // Single-instance must be the first plugin registered. Its callback runs inside the
    // plugin's Win32 window procedure, hence the guard.
    let builder =
        tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            askanywhere_platform::ffi_guard!((), {
                // argv/cwd intentionally not logged.
                tracing::info!("second launch; instance already running");
                // Starting it again must never look like nothing happened.
                if !launch_screen::is_autostart(argv) {
                    tool_window::spawn_open(app, launch_screen::second_launch);
                }
            })
        }));

    // Dialog, autostart and updater are used from Rust only: no capability grants their JS
    // commands.
    configure(builder, process_start)
        .plugin(hotkey_manager::plugin())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(launch_screen::AUTOSTART_FLAG)
                .build(),
        )
        .plugin(app_updater::plugin())
        .setup(|app| {
            // A missing/locked log file must never stop the app from starting.
            let log_dir = app.path().app_log_dir().ok();
            if let Err(e) = askanywhere_core::logging::init(log_dir.as_deref()) {
                tracing::warn!(kind = ?e.kind(), "file logging unavailable");
            }
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "AskAnywhere started");
            // Crash dumps would hold the user's text: keep Windows Error Reporting out.
            if let Err(e) = askanywhere_platform::windows::error_reporting::exclude_this_app() {
                tracing::warn!(kind = ?e.kind(), "crash reports not excluded");
            }
            match app.path().app_data_dir() {
                Ok(dir) => app.state::<AppServices>().init(dir.join("settings.json")),
                Err(e) => tracing::error!(error = %e, "app data dir unknown; settings unavailable"),
            }
            provider_admin::forget_dropped_providers(
                &app.state::<AppServices>(),
                &provider_setup::CREDENTIAL_MANAGER,
            );
            match app.path().app_local_data_dir() {
                Ok(dir) => app.state::<AppServices>().init_history(&dir),
                Err(e) => {
                    tracing::error!(error = %e, "local data dir unknown; history unavailable")
                }
            }
            popup_window::init(app.handle());
            popup_recovery::watch(app.handle());
            let saved_hotkey = app
                .state::<AppServices>()
                .settings()
                .and_then(|s| s.get().hotkey.clone());
            if let Some(text) = saved_hotkey {
                match hotkey_text::parse(&text) {
                    Ok(shortcut) => app.state::<HotkeyManager>().set_initial(shortcut),
                    Err(code) => tracing::warn!(code, "saved hotkey unusable; default used"),
                }
            }
            let saved_screen_hotkey = app
                .state::<AppServices>()
                .settings()
                .and_then(|s| s.get().screen_hotkey.clone());
            if let Some(text) = saved_screen_hotkey {
                match hotkey_text::parse(&text) {
                    Ok(shortcut) => app
                        .state::<HotkeyManager>()
                        .set_initial_slot(HotkeySlot::Screen, shortcut),
                    Err(code) => tracing::warn!(code, "saved screen hotkey unusable; default used"),
                }
            }
            let hotkeys = app.state::<HotkeyManager>();
            hotkeys.register_all(app.handle());
            let tray = tray_menu::init(app.handle());
            // Without a tray the hotkey is the only way in: fall back to the default. The
            // saved choice stays in settings; the General tab shows the default in use.
            if !tray && !hotkeys.is_registered() && hotkeys.main() != hotkey_manager::main_hotkey()
            {
                tracing::warn!("saved hotkey not registered; using the default");
                hotkeys.set_initial(hotkey_manager::main_hotkey());
                hotkeys.register_all(app.handle());
            }
            settings_admin::sync_command_hotkeys(app.handle());
            // The guide already shows the app started; a Windows-startup launch stays silent.
            if onboarding_window::wanted(app.handle()) {
                tool_window::spawn_open(app.handle(), onboarding_window::open);
            } else if !launch_screen::is_autostart(std::env::args_os()) {
                tool_window::spawn_open(app.handle(), launch_screen::show);
            }
            main_thread_watchdog::spawn(app.handle().clone());
            app_updater::start(app.handle());
            app.state::<SessionStore>().warm_up();
            // Start the clipboard owner window now so the first capture does not wait for it.
            if askanywhere_platform::windows::clipboard_owner_window::get().is_none() {
                tracing::warn!("clipboard owner window unavailable; capture/paste disabled");
            }
            let watcher_app = app.handle().clone();
            let watching = askanywhere_platform::windows::foreground_watch::watch(move |window| {
                watcher_app
                    .state::<SessionStore>()
                    .foreground_changed(window);
            });
            if !watching {
                tracing::warn!("foreground watch unavailable; Replace is not downgraded");
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to run AskAnywhere")
        .run(|_app, event| {
            askanywhere_platform::ffi_guard!((), {
                // The popup is the only window: while its replacement is built there is none,
                // and Tauri would end the app. Quit (`code: Some`) is never held back.
                if let tauri::RunEvent::ExitRequested {
                    code: None, api, ..
                } = event
                    && popup_recovery::rebuilding()
                {
                    api.prevent_exit();
                }
            })
        });
}

#[cfg(test)]
mod ipc_acl_tests;
