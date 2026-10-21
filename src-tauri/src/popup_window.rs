//! Popup lifecycle: show near the cursor without stealing focus, verified activation,
//! hide + give focus back, and timing instrumentation (durations only).

use std::time::Instant;

use askanywhere_platform::platform_types::WindowHandle;
use askanywhere_platform::windows::{foreground_window, webview_visibility};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

use crate::hotkey_manager::HotkeyManager;
use crate::latency_stats::LatencyStats;
use crate::main_thread_watchdog::{self as watchdog, Step};
use crate::popup_placement::popup_position;

pub const POPUP_LABEL: &str = "popup";

/// Payload of the `popup-shown` event.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PopupShown {
    seq: u64,
    focused: bool,
}

pub struct PopupState {
    process_start: Instant,
    inner: Mutex<PopupSession>,
}

#[derive(Default)]
struct PopupSession {
    seq: u64,
    /// Show sequence + hotkey time, consumed by the first-frame report.
    pending_frame: Option<(u64, Instant)>,
    previous_foreground: Option<WindowHandle>,
    startup_reported: bool,
    latency: LatencyStats,
}

impl PopupState {
    pub fn new(process_start: Instant) -> Self {
        Self {
            process_start,
            inner: Mutex::default(),
        }
    }
}

/// Hotkey path (main thread). If the popup cannot be shown, everything is undone so the
/// session ends and no hidden window is left holding focus.
pub fn show<R: Runtime>(app: &AppHandle<R>) {
    let hotkey_at = Instant::now();
    let Some((window, handle)) = popup(app) else {
        app.state::<HotkeyManager>().end_session();
        return;
    };
    let previous = foreground_window::current_foreground().filter(|&fg| fg != handle);
    set_webview_hidden(&window, false);
    let _step = watchdog::enter(Step::ShowWindow);
    if let Err(e) = foreground_window::show_without_activation(handle, popup_position(app, &window))
    {
        tracing::warn!(error = %e, "popup show failed");
        hide(app);
        return;
    }
    let _step = watchdog::enter(Step::Activate);
    let outcome = foreground_window::activate_and_verify(handle);

    let state = app.state::<PopupState>();
    let seq = {
        let mut session = state.inner.lock();
        session.seq += 1;
        session.pending_frame = Some((session.seq, hotkey_at));
        session.previous_foreground = previous;
        session.seq
    };
    tracing::info!(
        seq,
        ?outcome,
        show_ms = elapsed_ms(hotkey_at),
        "popup shown"
    );
    let payload = PopupShown {
        seq,
        focused: outcome.is_focused(),
    };
    let _step = watchdog::enter(Step::Emit);
    if let Err(e) = app.emit_to(POPUP_LABEL, "popup-shown", payload) {
        tracing::warn!(error = %e, "popup-shown emit failed");
    }
}

/// Hides the popup, returns focus to the app that had it, and ends the session.
/// Every hide path (Esc, hotkey toggle, Alt+F4, failed show) goes through here.
pub fn hide<R: Runtime>(app: &AppHandle<R>) {
    let previous = app
        .state::<PopupState>()
        .inner
        .lock()
        .previous_foreground
        .take();
    // Give focus back while the popup still owns the foreground (and so the right to pass
    // it on); after SW_HIDE Windows would pick the next window itself.
    // Step guards drop in reverse order at the end of the function (back to the caller's step).
    let _step = watchdog::enter(Step::RestoreFocus);
    if let Some(previous) = previous
        && !foreground_window::restore_foreground(previous)
    {
        tracing::debug!("previous foreground window not restored");
    }
    if let Some((window, handle)) = popup(app) {
        let _step = watchdog::enter(Step::HideWindow);
        foreground_window::hide(handle);
        set_webview_hidden(&window, true);
    }
    // UI drops its state (prompt text) so a warm popup never shows previous content.
    let _step = watchdog::enter(Step::Emit);
    if let Err(e) = app.emit_to(POPUP_LABEL, "popup-hidden", ()) {
        tracing::debug!(error = %e, "popup-hidden emit failed");
    }
    app.state::<HotkeyManager>().end_session();
    tracing::info!("popup hidden");
}

/// The popup reports its first painted frame. `seq == 0` is the initial page load
/// (startup measurement); otherwise the hotkey → visible latency for that show.
pub fn frame_presented<R: Runtime>(app: &AppHandle<R>, seq: u64, webview_focused: bool) {
    let state = app.state::<PopupState>();
    let mut session = state.inner.lock();
    if seq == 0 {
        if !session.startup_reported {
            session.startup_reported = true;
            tracing::info!(startup_ms = elapsed_ms(state.process_start), "popup ready");
        }
        return;
    }
    let Some((pending_seq, hotkey_at)) = session.pending_frame else {
        return;
    };
    if pending_seq != seq {
        return;
    }
    session.pending_frame = None;
    let latency_ms = elapsed_ms(hotkey_at);
    tracing::info!(seq, latency_ms, webview_focused, "popup first frame");
    if let Some(s) = session.latency.record(latency_ms) {
        tracing::info!(
            count = s.count,
            p50_ms = s.p50_ms,
            p95_ms = s.p95_ms,
            max_ms = s.max_ms,
            "popup latency summary"
        );
    }
}

/// Initial state at startup: hidden popup with WebView2 invisible + memory target LOW.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    if let Some((window, _)) = popup(app) {
        set_webview_hidden(&window, true);
    }
}

fn popup<R: Runtime>(app: &AppHandle<R>) -> Option<(WebviewWindow<R>, WindowHandle)> {
    let window = app.get_webview_window(POPUP_LABEL)?;
    match window.hwnd() {
        Ok(hwnd) => Some((window, WindowHandle::from_raw(hwnd.0 as isize))),
        Err(e) => {
            tracing::warn!(error = %e, "popup window handle unavailable");
            None
        }
    }
}

fn set_webview_hidden<R: Runtime>(window: &WebviewWindow<R>, hidden: bool) {
    // On the main thread `with_webview` runs the closure inline, inside this step.
    let _step = watchdog::enter(Step::WebviewVisibility);
    let result = window.with_webview(move |webview| {
        askanywhere_platform::ffi_guard!((), {
            if let Err(e) = webview_visibility::set_webview_hidden(&webview.controller(), hidden) {
                tracing::warn!(error = %e, hidden, "WebView2 hidden-state hints not fully applied");
            }
        })
    });
    if let Err(e) = result {
        tracing::debug!(error = %e, "with_webview failed");
    }
}

fn elapsed_ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}
