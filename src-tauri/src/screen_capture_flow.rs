//! Screen-area hotkey, tray item or the popup's button → freeze-frame → overlay → area → popup.
//!
//! Main thread: remember the app in front (Insert pastes at its caret; the tray has none; the
//! popup's button keeps the popup's own target app), refuse blocked apps, reserve the popup
//! show (nothing visible) and start the session in `Selecting`. One-shot worker: grab every monitor (the work token is held only for this,
//! so a slow drag never looks stuck), run the overlay, encode the area. Main thread again:
//! store the area and show + focus the popup near the cursor (where the drag ended), or end
//! the session when the overlay was cancelled. Ending the session any other way (hotkey,
//! Quit, recovery) cancels the overlay through the session's `RegionRequest`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::{Duration, Instant};

use askanywhere_core::app_rules::{self, AppRule};
use askanywhere_core::session_state_table::SessionEvent;
use askanywhere_core::settings::SettingsStore;
use askanywhere_platform::capture::{ScreenImage, UnsupportedReason};
use askanywhere_platform::target_window::TargetWindow;
use askanywhere_platform::windows::screen_grab::grab_virtual_screen;
use askanywhere_platform::windows::screen_region_overlay::{self, RegionRequest, select_region};
use askanywhere_platform::windows::target_window_info;
use askanywhere_platform::windows::wic_image_encoder::{EncodeError, encode_area};
use tauri::{AppHandle, Manager, Runtime};

use crate::app_state::AppServices;
use crate::capture_flow;
use crate::hotkey_manager::{HotkeyManager, PressAction, WorkToken};
use crate::popup_frame_timing::elapsed_ms;
use crate::session_store::SessionStore;
use crate::{popup_recovery, popup_window};

/// Lets the tray menu or the popup finish disappearing before the screen is copied.
const SETTLE: Duration = Duration::from_millis(250);
/// Longest wait for a previous overlay to close before the screen is copied.
const OVERLAY_GONE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trigger {
    Hotkey,
    /// The tray item: no app to paste into (the taskbar is in front), so Copy only.
    Tray,
    /// The popup's button: the popup's own target app (none when the tray opened it).
    Popup(Option<TargetWindow>),
}

/// What the worker brings back to the main thread.
enum Outcome {
    Area {
        image: ScreenImage,
        grab_ms: f64,
        encode_ms: f64,
    },
    Cancelled,
    /// No area: the screen could not be grabbed or shown, or the area not encoded.
    Failed(&'static str),
}

/// The tray item: closes an open popup first (like a second hotkey press would), then
/// starts. Works while paused: the click is explicit.
pub fn start_from_tray<R: Runtime>(app: &AppHandle<R>) {
    let hotkeys = app.state::<HotkeyManager>();
    match hotkeys.on_press() {
        PressAction::Open(token) => start(app, token, Trigger::Tray),
        PressAction::Close => {
            popup_window::hide(app);
            if let PressAction::Open(token) = hotkeys.on_press() {
                start(app, token, Trigger::Tray);
            }
        }
        // Like the hotkey: only hide; a stuck run may still hold the keyboard guard.
        PressAction::ForceClose => {
            tracing::warn!("tray capture after a stuck run: hiding popup");
            popup_window::hide(app);
        }
        PressAction::Ignore => tracing::info!("screen capture ignored: capture or paste running"),
    }
}

/// The popup's button: closes session `id` like its × (refused while a selection is read or
/// a paste starts), then starts on the popup's target app. Works while paused: the click is
/// explicit.
pub fn start_from_popup<R: Runtime>(app: &AppHandle<R>, id: u64) -> Result<(), &'static str> {
    let target = app.state::<SessionStore>().unlocked_target(id)?;
    // A capture or paste still running would make the press below do nothing: keep the
    // popup (and its answer) rather than close it for no overlay.
    if app.state::<HotkeyManager>().is_busy() {
        return Err("busy");
    }
    if !popup_window::close_session(app, id, SessionEvent::Close) {
        return Err("busy");
    }
    match app.state::<HotkeyManager>().on_press() {
        PressAction::Open(token) => start(app, token, Trigger::Popup(target)),
        other => tracing::info!(?other, "screen capture from popup not started"),
    }
    Ok(())
}

/// A screen-area hotkey, tray or popup-button press opened a session (main thread); `token`
/// is its run.
pub fn start<R: Runtime>(app: &AppHandle<R>, token: WorkToken, trigger: Trigger) {
    let hotkey_at = Instant::now();
    let hotkeys = app.state::<HotkeyManager>();
    if !popup_recovery::ui_ready() {
        tracing::warn!("screen capture ignored: popup page not ready");
        hotkeys.end_work(token);
        hotkeys.end_session();
        return;
    }
    let settings = app
        .state::<AppServices>()
        .settings()
        .map(SettingsStore::get)
        .unwrap_or_default();
    // Settle first: the tray menu or the closed popup may still be on screen.
    let settle = trigger != Trigger::Hotkey;
    let target = match trigger {
        Trigger::Hotkey => target_window_info::foreground_target()
            .filter(|t| t.pid != std::process::id())
            .map(|mut t| {
                t.is_terminal = capture_flow::app_rule(&t, &settings).copy_only();
                t
            }),
        Trigger::Tray => None,
        // Already checked (terminal flag included) when the popup's session started.
        Trigger::Popup(target) => target,
    };
    let rule = target
        .as_ref()
        .map_or(AppRule::UNKNOWN, |t| capture_flow::app_rule(t, &settings));
    if target.is_some() && rule.blocked {
        // Password managers and the user's blocklist: no picture of them is taken either.
        let blocked = UnsupportedReason::Blocked;
        capture_flow::show_refusal(app, token, hotkey_at, target, rule, blocked);
        return;
    }
    let Some(seq) = popup_window::reserve(app, hotkey_at, target.as_ref().map(|t| t.hwnd)) else {
        hotkeys.end_work(token);
        return;
    };
    let pinned = target.as_ref().map_or_else(Vec::new, |t| {
        app_rules::pinned_commands(&t.exe_name, &settings.app_rules)
    });
    let request = app
        .state::<SessionStore>()
        .begin_selecting(seq, target, rule, pinned);
    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("screen-capture".into())
        .spawn(move || {
            let run = || select_and_encode(&worker_app, token, settle, &request);
            let outcome = catch_unwind(AssertUnwindSafe(run)).unwrap_or(Outcome::Failed("panic"));
            // Never left busy, whatever happened above.
            worker_app.state::<HotkeyManager>().end_work(token);
            let main_app = worker_app.clone();
            let posted = worker_app.run_on_main_thread(move || {
                askanywhere_platform::ffi_guard!((), { finish(&main_app, seq, outcome) })
            });
            if let Err(e) = posted {
                tracing::warn!(error = %e, "screen capture result not delivered");
            }
        });
    if spawned.is_err() {
        hotkeys.end_work(token);
        popup_window::close_session(app, seq, SessionEvent::Close);
    }
}

/// Worker: grab, overlay, encode. Ends work run `token` as soon as the screen is copied.
fn select_and_encode<R: Runtime>(
    app: &AppHandle<R>,
    token: WorkToken,
    settle: bool,
    request: &Arc<RegionRequest>,
) -> Outcome {
    if settle {
        std::thread::sleep(SETTLE);
    }
    // A quick close-and-press again: let the previous overlay go first, so the new frame
    // does not show it.
    if !screen_region_overlay::wait_closed(OVERLAY_GONE) {
        tracing::warn!("previous screen overlay still open");
    }
    if request.is_cancelled() {
        return Outcome::Cancelled;
    }
    let started = Instant::now();
    let grabbed = grab_virtual_screen();
    let grab_ms = elapsed_ms(started);
    app.state::<HotkeyManager>().end_work(token);
    let frame = match grabbed {
        Ok(frame) => frame,
        Err(e) => {
            tracing::warn!(error = %e, "screen grab failed");
            return Outcome::Failed("grab");
        }
    };
    let area = match select_region(frame, request) {
        Ok(Some(area)) => area,
        Ok(None) => return Outcome::Cancelled,
        Err(e) => {
            tracing::warn!(error = %e, "screen overlay failed");
            return Outcome::Failed("overlay");
        }
    };
    let started = Instant::now();
    match encode_area(&area) {
        Ok(encoded) => Outcome::Area {
            image: ScreenImage {
                upload: Arc::new(encoded.upload),
                thumbnail: Arc::new(encoded.thumbnail),
            },
            grab_ms,
            encode_ms: elapsed_ms(started),
        },
        Err(EncodeError::TooLarge) => Outcome::Failed("imageTooLarge"),
        Err(EncodeError::Wic(e)) => {
            tracing::warn!(error = %e, "screen area not encoded");
            Outcome::Failed("encode")
        }
    }
}

/// Main thread: the overlay ended. A session closed meanwhile (hotkey, Quit) drops it all.
fn finish<R: Runtime>(app: &AppHandle<R>, seq: u64, outcome: Outcome) {
    let sessions = app.state::<SessionStore>();
    let stored = match outcome {
        Outcome::Cancelled => {
            tracing::info!(seq, "screen area cancelled");
            popup_window::close_session(app, seq, SessionEvent::Close);
            return;
        }
        Outcome::Failed(detail) => {
            tracing::warn!(seq, detail, "no screen area");
            sessions.store_screen_failure(seq)
        }
        Outcome::Area {
            image,
            grab_ms,
            encode_ms,
        } => {
            let upload = &image.upload;
            tracing::info!(
                seq,
                width = upload.width(),
                height = upload.height(),
                bytes = upload.len(),
                format = upload.media_type().mime(),
                grab_ms,
                encode_ms,
                "screen area captured"
            );
            sessions.store_screen_capture(seq, image)
        }
    };
    // Latency is measured from here, not from the hotkey: the drag is the user's time.
    popup_window::restart_clock(app, seq);
    // Near the cursor, where the drag ended.
    if stored && popup_window::show_reserved(app, seq, None) {
        popup_window::activate(app, seq);
    }
}
