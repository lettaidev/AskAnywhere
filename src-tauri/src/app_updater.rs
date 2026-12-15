//! Auto-update (`tauri-plugin-updater`, Rust only: no window gets its JS commands). The
//! signed `latest.json` of the repo's latest GitHub release is checked 30 s after start and then
//! once a day while the "check for updates" setting is on (hourly retries after a failure);
//! the request carries no user data. Debug builds never check on their own. A newer version
//! shows in the tray and the About tab. Installing it downloads and verifies the installer
//! while everything keeps working, then stops new work and waits for a running capture or
//! paste (clipboard restore included) like Quit, and hands over to the installer, which
//! replaces the app and starts the new version.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::app_quit;
use crate::app_state::AppServices;
use crate::hotkey_manager::HotkeyManager;
use crate::tray_menu;

const FIRST_CHECK: Duration = Duration::from_secs(30);
const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// How often the background thread wakes to see whether a check is due (a sleeping PC
/// does not count down a long sleep reliably); also the retry delay after a failed check.
const TICK: Duration = Duration::from_secs(60 * 60);
/// Limit for the manifest request and, separately, the installer download (a few MB).
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct UpdateState {
    /// The updater plugin is registered (the real app, not the IPC tests).
    enabled: AtomicBool,
    /// A newer version found by the last check.
    found: Mutex<Option<Update>>,
    installing: AtomicBool,
}

impl UpdateState {
    /// Version found by the last check, if newer than this one.
    pub fn found_version(&self) -> Option<String> {
        self.found.lock().as_ref().map(|u| u.version.clone())
    }
}

/// The plugin, registered by `run()` only.
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config> {
    tauri_plugin_updater::Builder::new().build()
}

/// Enables updates and starts the background checks (setup; release builds only, so a dev
/// build is never offered a release to install over it).
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    app.state::<UpdateState>()
        .enabled
        .store(true, Ordering::Release);
    if cfg!(debug_assertions) {
        return;
    }
    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("update-check".into())
        .spawn(move || background(&worker_app));
    if spawned.is_err() {
        tracing::warn!("update checks not started");
    }
}

fn background<R: Runtime>(app: &AppHandle<R>) {
    std::thread::sleep(FIRST_CHECK);
    let mut last_success: Option<SystemTime> = None;
    loop {
        let due = last_success.is_none_or(|t| t.elapsed().map_or(true, |e| e >= INTERVAL));
        let wanted = app
            .state::<AppServices>()
            .settings()
            .is_some_and(|s| s.get().update_check);
        // A failed check (logged inside) is retried at the next tick.
        if due && wanted && tauri::async_runtime::block_on(check(app)).is_ok() {
            last_success = Some(SystemTime::now());
        }
        std::thread::sleep(TICK);
    }
}

/// Fetches the manifest; returns the newer version, if any.
pub async fn check<R: Runtime>(app: &AppHandle<R>) -> Result<Option<String>, &'static str> {
    let state = app.state::<UpdateState>();
    if !state.enabled.load(Ordering::Acquire) {
        return Err("updateUnavailable");
    }
    let updater = app
        .updater_builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|e| {
            tracing::warn!(error = %e, "updater unavailable");
            "updateUnavailable"
        })?;
    // The error names only the public manifest URL.
    let update = updater.check().await.map_err(|e| {
        tracing::warn!(error = %e, "update check failed");
        "updateCheckFailed"
    })?;
    let version = update.as_ref().map(|u| u.version.clone());
    tracing::info!(found = ?version, "update check done");
    *state.found.lock() = update;
    tray_menu::refresh(app);
    Ok(version)
}

/// Installs the found update and restarts into it. Blocks (download, waiting for a paste):
/// call from a worker thread. On Windows a successful install never returns.
pub fn install<R: Runtime>(app: &AppHandle<R>) -> Result<(), &'static str> {
    let state = app.state::<UpdateState>();
    let update = state.found.lock().clone().ok_or("noUpdate")?;
    if state.installing.swap(true, Ordering::AcqRel) {
        return Err("updateRunning");
    }
    let _installing = ClearOnDrop(&state.installing);

    // Download and verify the signature while the app keeps working.
    tracing::info!(version = %update.version, "downloading update");
    let bytes = tauri::async_runtime::block_on(update.download(|_, _| {}, || {})).map_err(|e| {
        tracing::warn!(error = %e, "update download failed");
        "updateFailed"
    })?;

    let hotkeys = app.state::<HotkeyManager>();
    let restore = Restore {
        app,
        resume: !hotkeys.is_paused(),
    };
    let idle = app_quit::stop_work(app);
    tray_menu::refresh(app);
    if !idle {
        tracing::warn!("capture or paste still running; update postponed");
        return Err("busy");
    }
    // The installer ends this process: hide the tray icon first so none is left behind.
    tray_menu::set_visible(app, false);
    if let Err(e) = update.install(bytes) {
        tracing::warn!(error = %e, "update install failed");
        return Err("updateFailed");
    }
    std::mem::forget(restore);
    app.restart()
}

/// Clears the "installing" flag however `install` ends (error or panic).
struct ClearOnDrop<'a>(&'a AtomicBool);

impl Drop for ClearOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Gives back what a stopped install took: the tray icon and, unless the user had paused
/// them, the hotkeys.
struct Restore<'a, R: Runtime> {
    app: &'a AppHandle<R>,
    resume: bool,
}

impl<R: Runtime> Drop for Restore<'_, R> {
    fn drop(&mut self) {
        if self.resume {
            self.app
                .state::<HotkeyManager>()
                .set_paused(self.app, false);
        }
        tray_menu::set_visible(self.app, true);
        tray_menu::refresh(self.app);
    }
}
