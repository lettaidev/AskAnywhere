//! The tray icon: the app's home while no window is open. Left click opens Settings; the
//! menu has (Install update) · Settings · Pause/Resume · History · About · Quit. Labels follow the interface
//! language (read from the UI's own dictionaries, so there is one set of strings); a paused
//! app shows a grey, faded icon.
//!
//! Tray events arrive on the main thread: windows are opened from a task (building a webview
//! there deadlocks) and pausing runs on a worker (registration waits for the main thread).

use std::sync::LazyLock;

use askanywhere_core::settings::UiLanguage;
use askanywhere_platform::windows::ui_language;
use serde_json::{Map, Value};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

use crate::app_state::AppServices;
use crate::app_updater::{self, UpdateState};
use crate::hotkey_manager::HotkeyManager;
use crate::tool_window::spawn_open;
use crate::{app_quit, history_window, screen_capture_flow, settings_window};

const TRAY_ID: &str = "main";
const CAPTURE: &str = "captureScreen";
const SETTINGS: &str = "settings";
const PAUSE: &str = "pause";
const HISTORY: &str = "history";
const ABOUT: &str = "about";
const QUIT: &str = "quit";
const UPDATE: &str = "update";

static EN: LazyLock<Map<String, Value>> =
    LazyLock::new(|| dictionary(include_str!("../../ui/src/lib/i18n/en.json")));
static VI: LazyLock<Map<String, Value>> =
    LazyLock::new(|| dictionary(include_str!("../../ui/src/lib/i18n/vi.json")));

fn dictionary(json: &str) -> Map<String, Value> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Text `key` in Vietnamese or English (English, then the key, when missing).
fn text(vietnamese: bool, key: &str) -> String {
    let lookup = |d: &Map<String, Value>| d.get(key).and_then(Value::as_str).map(str::to_owned);
    vietnamese
        .then(|| lookup(&VI))
        .flatten()
        .or_else(|| lookup(&EN))
        .unwrap_or_else(|| key.to_owned())
}

fn vietnamese<R: Runtime>(app: &AppHandle<R>) -> bool {
    let services = app.state::<AppServices>();
    match services.settings().map(|s| s.get().language) {
        Some(UiLanguage::Vi) => true,
        Some(UiLanguage::En) => false,
        Some(UiLanguage::System) | None => ui_language::is_vietnamese(),
    }
}

/// Creates the tray icon (at startup). False if Windows refused it.
pub fn init<R: Runtime>(app: &AppHandle<R>) -> bool {
    let built = TrayIconBuilder::with_id(TRAY_ID)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            askanywhere_platform::ffi_guard!((), { on_menu(app, event.id().as_ref()) })
        })
        .on_tray_icon_event(|tray, event| {
            askanywhere_platform::ffi_guard!((), {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    spawn_open(tray.app_handle(), settings_window::open);
                }
            })
        })
        .build(app);
    match built {
        Ok(_) => {
            refresh(app);
            true
        }
        Err(e) => {
            tracing::warn!(error = %e, "tray icon not created");
            false
        }
    }
}

/// Menu labels, tooltip and icon for the current language and pause state.
pub fn refresh<R: Runtime>(app: &AppHandle<R>) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let vietnamese = vietnamese(app);
    let paused = app.state::<HotkeyManager>().is_paused();
    let update = app.state::<UpdateState>().found_version();
    match menu(app, vietnamese, paused, update.as_deref()) {
        Ok(menu) => {
            if let Err(e) = tray.set_menu(Some(menu)) {
                tracing::warn!(error = %e, "tray menu not set");
            }
        }
        Err(e) => tracing::warn!(error = %e, "tray menu not built"),
    }
    let tooltip = if paused {
        "tray.tooltipPaused"
    } else {
        "tray.tooltip"
    };
    let _ = tray.set_tooltip(Some(text(vietnamese, tooltip)));
    if let Err(e) = tray.set_icon(icon(app, paused)) {
        tracing::warn!(error = %e, "tray icon not updated");
    }
}

/// Shows or hides the tray icon (hidden before the update installer ends the process, so no
/// dead icon stays behind; shown again if the install did not start).
pub fn set_visible<R: Runtime>(app: &AppHandle<R>, visible: bool) {
    if let Some(tray) = app.tray_by_id(TRAY_ID)
        && let Err(e) = tray.set_visible(visible)
    {
        tracing::warn!(error = %e, visible, "tray icon visibility not changed");
    }
}

fn menu<R: Runtime>(
    app: &AppHandle<R>,
    vietnamese: bool,
    paused: bool,
    update: Option<&str>,
) -> tauri::Result<Menu<R>> {
    let item = |id: &str, label: String| MenuItem::with_id(app, id, label, true, None::<&str>);
    let label = |key: &str| text(vietnamese, key);
    let pause = if paused { "tray.resume" } else { "tray.pause" };
    let menu = Menu::with_items(
        app,
        &[
            &item(CAPTURE, label("tray.captureScreen"))?,
            &PredefinedMenuItem::separator(app)?,
            &item(SETTINGS, label("tray.settings"))?,
            &item(PAUSE, label(pause))?,
            &item(HISTORY, label("tray.history"))?,
            &item(ABOUT, label("tray.about"))?,
            &PredefinedMenuItem::separator(app)?,
            &item(QUIT, label("tray.quit"))?,
        ],
    )?;
    if let Some(version) = update {
        let install = label("tray.update").replace("{version}", version);
        menu.prepend_items(&[
            &item(UPDATE, install)?,
            &PredefinedMenuItem::separator(app)?,
        ])?;
    }
    Ok(menu)
}

/// The app icon; grey and half transparent while paused.
fn icon<R: Runtime>(app: &AppHandle<R>, paused: bool) -> Option<Image<'static>> {
    let icon = app.default_window_icon()?;
    let mut rgba = icon.rgba().to_vec();
    if paused {
        dim(&mut rgba);
    }
    Some(Image::new_owned(rgba, icon.width(), icon.height()))
}

/// Greys out RGBA pixels and halves their opacity.
fn dim(rgba: &mut [u8]) {
    for pixel in rgba.chunks_exact_mut(4) {
        let luma =
            (u32::from(pixel[0]) * 30 + u32::from(pixel[1]) * 59 + u32::from(pixel[2]) * 11) / 100;
        let grey = u8::try_from(luma).unwrap_or(u8::MAX);
        pixel[..3].fill(grey);
        pixel[3] /= 2;
    }
}

fn on_menu<R: Runtime>(app: &AppHandle<R>, id: &str) {
    match id {
        CAPTURE => screen_capture_flow::start_from_tray(app),
        SETTINGS => spawn_open(app, settings_window::open),
        PAUSE => toggle_pause(app),
        HISTORY => spawn_open(app, history_window::open),
        ABOUT => spawn_open(app, settings_window::open_about),
        QUIT => app_quit::quit(app),
        UPDATE => install_update(app),
        _ => {}
    }
}

fn install_update<R: Runtime>(app: &AppHandle<R>) {
    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("update".into())
        .spawn(move || {
            // Logged inside; the tray item stays for another try.
            let _ = app_updater::install(&worker_app);
        });
    if spawned.is_err() {
        tracing::warn!("update install not started");
    }
}

fn toggle_pause<R: Runtime>(app: &AppHandle<R>) {
    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("pause".into())
        .spawn(move || {
            let paused = worker_app
                .state::<HotkeyManager>()
                .toggle_paused(&worker_app);
            tracing::info!(paused, "hotkeys paused or resumed from the tray");
            refresh(&worker_app);
        });
    if spawned.is_err() {
        tracing::warn!("pause toggle not started");
    }
}

#[cfg(test)]
mod tests {
    use super::{dim, text};

    #[test]
    fn labels_come_from_the_ui_dictionaries_with_english_fallback() {
        assert_eq!(text(false, "tray.quit"), "Quit");
        assert_ne!(text(true, "tray.quit"), "Quit");
        assert_eq!(text(true, "no.such.key"), "no.such.key");
        assert_eq!(text(false, "tray.captureScreen"), "Capture screen area");
        assert_ne!(text(true, "tray.captureScreen"), "tray.captureScreen");
    }

    #[test]
    fn paused_icon_is_grey_and_faded() {
        let mut pixels = [200, 100, 0, 255, 0, 0, 0, 0];
        dim(&mut pixels);
        assert_eq!(pixels, [119, 119, 119, 127, 0, 0, 0, 0]);
    }
}
