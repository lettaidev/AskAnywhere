//! Popup lifecycle: show near the caret/cursor without stealing focus (the target app keeps
//! focus while its selection is captured), then verified activation; hide + give focus back.

use std::time::Instant;

use askanywhere_platform::platform_types::WindowHandle;
use askanywhere_platform::windows::{foreground_window, frameless_window, webview_visibility};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

use askanywhere_core::session_state_table::{Effect, SessionEvent};

use crate::app_state::AppServices;
use crate::hotkey_manager::HotkeyManager;
use crate::main_thread_watchdog::{self as watchdog, Step};
use crate::popup_frame_timing::{FrameTiming, elapsed_ms};
use crate::popup_placement::popup_position;
use crate::session_store::SessionStore;

pub const POPUP_LABEL: &str = "popup";

/// Payload of the `popup-capturing` event (popup visible, selection being read).
#[derive(Clone, Serialize)]
struct PopupCapturing {
    seq: u64,
}

/// Payload of the `popup-shown` event (popup ready for input).
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PopupShown {
    seq: u64,
    focused: bool,
}

#[derive(Default)]
pub struct PopupState {
    inner: Mutex<PopupSession>,
}

#[derive(Default)]
struct PopupSession {
    seq: u64,
    hotkey_at: Option<Instant>,
    previous_foreground: Option<WindowHandle>,
}

/// Shows the popup at `anchor` (else near the cursor) without activating it; `previous`
/// gets the foreground back on hide. Returns the show sequence, or `None` if the popup
/// could not be shown (everything is undone and the session ends).
pub fn show_inactive<R: Runtime>(
    app: &AppHandle<R>,
    hotkey_at: Instant,
    previous: Option<WindowHandle>,
    anchor: Option<(i32, i32)>,
) -> Option<u64> {
    let seq = reserve(app, hotkey_at, previous)?;
    show_reserved(app, seq, anchor).then_some(seq)
}

/// Starts show `seq` without showing anything yet (the screen-area overlay comes first);
/// `previous` gets the foreground back on hide. `None` if there is no popup window (the
/// session ends).
pub fn reserve<R: Runtime>(
    app: &AppHandle<R>,
    hotkey_at: Instant,
    previous: Option<WindowHandle>,
) -> Option<u64> {
    let Some((_, handle)) = popup(app) else {
        app.state::<HotkeyManager>().end_session();
        return None;
    };
    let state = app.state::<PopupState>();
    let mut session = state.inner.lock();
    session.seq += 1;
    session.hotkey_at = Some(hotkey_at);
    session.previous_foreground = previous.filter(|&fg| fg != handle);
    Some(session.seq)
}

/// Show `seq`'s latency is measured from now (the screen area was just chosen: the drag
/// before it is the user's time, not ours).
pub fn restart_clock<R: Runtime>(app: &AppHandle<R>, seq: u64) {
    let state = app.state::<PopupState>();
    let mut session = state.inner.lock();
    if session.seq == seq {
        session.hotkey_at = Some(Instant::now());
    }
}

/// Shows reserved show `seq` at `anchor` (else near the cursor) without activating it.
/// False if it was hidden or re-shown meanwhile, or could not be shown (then everything is
/// undone and the session ends).
pub fn show_reserved<R: Runtime>(app: &AppHandle<R>, seq: u64, anchor: Option<(i32, i32)>) -> bool {
    let Some((window, handle)) = popup(app) else {
        hide(app);
        return false;
    };
    let state = app.state::<PopupState>();
    let hotkey_at = {
        let session = state.inner.lock();
        if session.seq != seq {
            return false;
        }
        session.hotkey_at
    };
    set_webview_hidden(&window, false);
    let _step = watchdog::enter(Step::ShowWindow);
    let position = popup_position(app, &window, anchor);
    if let Err(e) = foreground_window::show_without_activation(handle, position) {
        tracing::warn!(error = %e, "popup show failed");
        hide(app);
        return false;
    }
    let visible_ms = hotkey_at.map(elapsed_ms);
    tracing::info!(seq, visible_ms, "popup visible");
    let _step = watchdog::enter(Step::Emit);
    if let Err(e) = app.emit_to(POPUP_LABEL, "popup-capturing", PopupCapturing { seq }) {
        tracing::warn!(error = %e, "popup-capturing emit failed");
    }
    true
}

/// Gives show `seq` keyboard focus (after the capture) and tells the UI it is ready.
/// Does nothing if the popup was hidden or re-shown meanwhile.
pub fn activate<R: Runtime>(app: &AppHandle<R>, seq: u64) {
    let Some((_, handle)) = popup(app) else {
        return;
    };
    let state = app.state::<PopupState>();
    let hotkey_at = {
        let session = state.inner.lock();
        if session.seq != seq {
            return;
        }
        session.hotkey_at
    };
    let _step = watchdog::enter(Step::Activate);
    let outcome = foreground_window::activate_and_verify(handle);
    if let Some(hotkey_at) = hotkey_at {
        app.state::<FrameTiming>().expect_frame(seq, hotkey_at);
        let show_ms = elapsed_ms(hotkey_at);
        tracing::info!(seq, ?outcome, show_ms, "popup shown");
    }
    let payload = PopupShown {
        seq,
        focused: outcome.is_focused(),
    };
    let _step = watchdog::enter(Step::Emit);
    if let Err(e) = app.emit_to(POPUP_LABEL, "popup-shown", payload) {
        tracing::warn!(error = %e, "popup-shown emit failed");
    }
}

/// Hides the popup, returns focus to the app that had it, drops the captured selection and
/// ends the session. Every hide path (Esc, hotkey toggle, Alt+F4, failed show, paste) goes
/// through here.
pub fn hide<R: Runtime>(app: &AppHandle<R>) {
    hide_with(app, true);
}

/// `restore_focus` false: the user already clicked elsewhere (blur), so focus stays there.
fn hide_with<R: Runtime>(app: &AppHandle<R>, restore_focus: bool) {
    let previous = app
        .state::<PopupState>()
        .inner
        .lock()
        .previous_foreground
        .take()
        .filter(|_| restore_focus);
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
    app.state::<SessionStore>().clear();
    // UI drops its state (prompt text) so a warm popup never shows previous content.
    let _step = watchdog::enter(Step::Emit);
    if let Err(e) = app.emit_to(POPUP_LABEL, "popup-hidden", ()) {
        tracing::debug!(error = %e, "popup-hidden emit failed");
    }
    app.state::<HotkeyManager>().end_session();
    tracing::info!("popup hidden");
}

/// Closes session `id` if the state table agrees (`event`: Close, Hotkey or Blur); e.g. Esc
/// is ignored while the selection is read or a paste starts. True if it closed.
pub fn close_session<R: Runtime>(app: &AppHandle<R>, id: u64, event: SessionEvent) -> bool {
    let close_on_blur = app.state::<AppServices>().close_on_blur();
    let effect = app.state::<SessionStore>().event(id, event, close_on_blur);
    let close = effect == Some(Effect::Close);
    if close {
        hide_with(app, event != SessionEvent::Blur);
    }
    close
}

/// Initial state (startup, rebuild): hidden popup with WebView2 invisible + memory target
/// LOW, and the browser's own shortcuts off (F5/Ctrl+R reload, Ctrl+P print, Ctrl+F find,
/// zoom), so only the popup keymap acts on keys.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    if let Some((window, handle)) = popup(app) {
        if let Err(e) = frameless_window::prepare(handle) {
            tracing::warn!(error = %e, "popup frame not refreshed");
        }
        set_webview_hidden(&window, true);
        let result = window.with_webview(|webview| {
            askanywhere_platform::ffi_guard!((), {
                if let Err(e) = webview_visibility::disable_browser_shortcuts(&webview.controller())
                {
                    tracing::warn!(error = %e, "WebView2 browser shortcuts still on");
                }
            })
        });
        if let Err(e) = result {
            tracing::debug!(error = %e, "with_webview failed");
        }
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
