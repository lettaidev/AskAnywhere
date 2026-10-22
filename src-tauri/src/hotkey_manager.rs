//! Single owner of global hotkey registration (main hotkey now, per-command hotkeys later).
//!
//! - Pressed-only: global-hotkey also emits Released, which must never act.
//! - Session rule: a press while the popup is open closes it, so the hotkey can never get
//!   stuck behind a popup that lost focus or a dead webview.
//! - Busy rule: presses while a capture or paste runs are ignored (both use the clipboard
//!   and keyboard). A run that is still "busy" after 5 s is treated as stuck and ignored.
//! - Pause flag: honored by every (re)registration.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};

use askanywhere_core::session_state_table::SessionEvent;

use crate::session_store::SessionStore;
use crate::{capture_flow, popup_window};

/// Captures (≤ ~3.5 s) and pastes (≤ ~6.5 s incl. the 3 s restore ceiling) finish well
/// within this.
const STUCK_AFTER: Duration = Duration::from_secs(10);

/// Default main hotkey: Ctrl+Alt+Space (Ctrl+Shift+Space collides with Word/Excel/VS Code).
pub fn main_hotkey() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space)
}

/// Identifies one capture or paste run, so a run that finishes after being declared stuck
/// cannot end (or disarm the key guard of) a newer run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkToken(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressAction {
    /// Open the popup and capture; the capture run holds the token.
    Open(WorkToken),
    Close,
    /// A capture or paste was stuck and has just been given up: hide the popup whatever
    /// its session state says, so it can never stay open for good.
    ForceClose,
    Ignore,
}

#[derive(Default)]
pub struct HotkeyManager {
    paused: AtomicBool,
    session: Mutex<Session>,
}

#[derive(Default)]
struct Session {
    popup_open: bool,
    /// The running capture or paste and when it started.
    busy: Option<(WorkToken, Instant)>,
    last_token: u64,
}

impl Session {
    fn claim(&mut self, now: Instant) -> WorkToken {
        self.last_token += 1;
        let token = WorkToken(self.last_token);
        self.busy = Some((token, now));
        token
    }
}

impl HotkeyManager {
    /// Decides what a main-hotkey press does. Opening also starts the capture run.
    pub fn on_press(&self) -> PressAction {
        self.press_at(Instant::now())
    }

    fn press_at(&self, now: Instant) -> PressAction {
        let mut session = self.session.lock();
        let mut was_stuck = false;
        if let Some((_, since)) = session.busy {
            if now.saturating_duration_since(since) < STUCK_AFTER {
                return PressAction::Ignore;
            }
            tracing::warn!("capture or paste still running after 10 s; hotkey accepted again");
            session.busy = None;
            was_stuck = true;
        }
        if session.popup_open {
            return if was_stuck {
                PressAction::ForceClose
            } else {
                PressAction::Close
            };
        }
        session.popup_open = true;
        PressAction::Open(session.claim(now))
    }

    /// Starts a paste run. `None` if a capture or paste is already running.
    pub fn begin_work(&self) -> Option<WorkToken> {
        let mut session = self.session.lock();
        if session.busy.is_some() {
            return None;
        }
        Some(session.claim(Instant::now()))
    }

    /// Whether `token`'s run is still the current one.
    pub fn is_current(&self, token: WorkToken) -> bool {
        self.session
            .lock()
            .busy
            .is_some_and(|(busy, _)| busy == token)
    }

    /// `token`'s run finished. A run that is no longer current changes nothing.
    pub fn end_work(&self, token: WorkToken) {
        let mut session = self.session.lock();
        if session.busy.is_some_and(|(busy, _)| busy == token) {
            session.busy = None;
        }
    }

    /// The app opens the popup itself (a paste failed after the popup hid). False if a popup
    /// session is already open (the user opened a new one meanwhile).
    pub fn reopen(&self) -> bool {
        let mut session = self.session.lock();
        !std::mem::replace(&mut session.popup_open, true)
    }

    /// Called by every path that hides the popup.
    pub fn end_session(&self) {
        self.session.lock().popup_open = false;
    }

    /// Registers all hotkeys unless paused. Failure (hotkey owned by another app) is logged,
    /// not fatal: the app keeps running and settings will surface it later.
    pub fn register_all<R: Runtime>(&self, app: &AppHandle<R>) {
        if self.paused.load(Ordering::Acquire) {
            return;
        }
        if let Err(e) = app.global_shortcut().register(main_hotkey()) {
            tracing::warn!(error = %e, "main hotkey registration failed");
        }
    }

    /// Pause/resume all hotkeys (tray toggle in a later phase).
    #[expect(dead_code, reason = "called by the tray pause toggle, not built yet")]
    pub fn set_paused<R: Runtime>(&self, app: &AppHandle<R>, paused: bool) {
        self.paused.store(paused, Ordering::Release);
        if paused {
            if let Err(e) = app.global_shortcut().unregister_all() {
                tracing::warn!(error = %e, "hotkey unregister failed");
            }
        } else {
            self.register_all(app);
        }
    }
}

/// Pressed events arrive inside global-hotkey's window procedure on the main thread
/// (Released may come from a helper thread and is dropped first), hence `ffi_guard!`.
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            askanywhere_platform::ffi_guard!((), { on_shortcut(app, shortcut, event) })
        })
        .build()
}

fn on_shortcut<R: Runtime>(app: &AppHandle<R>, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state != ShortcutState::Pressed || *shortcut != main_hotkey() {
        return;
    }
    match app.state::<HotkeyManager>().on_press() {
        PressAction::Open(token) => capture_flow::start(app, token),
        PressAction::Close => {
            tracing::info!("hotkey pressed while popup open: closing");
            // Never stuck: without a session (e.g. a failed show) the popup just hides.
            match app.state::<SessionStore>().current_id() {
                Some(id) => popup_window::close_session(app, id, SessionEvent::Hotkey),
                None => popup_window::hide(app),
            }
        }
        PressAction::ForceClose => {
            tracing::warn!("hotkey pressed after a stuck run: hiding popup");
            popup_window::hide(app);
        }
        PressAction::Ignore => tracing::info!("hotkey ignored: capture or paste running"),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{HotkeyManager, PressAction};

    fn open(action: PressAction) -> super::WorkToken {
        match action {
            PressAction::Open(token) => token,
            other => panic!("expected Open, got {other:?}"),
        }
    }

    #[test]
    fn press_toggles_and_never_gets_stuck() {
        let manager = HotkeyManager::default();
        let capture = open(manager.on_press());
        manager.end_work(capture);
        // Popup open (even if it lost focus or its webview died): the next press closes it.
        assert_eq!(manager.on_press(), PressAction::Close);
        assert_eq!(manager.on_press(), PressAction::Close);
        manager.end_session();
        open(manager.on_press());
    }

    #[test]
    fn presses_during_capture_or_paste_are_ignored_until_done_or_stuck() {
        let manager = HotkeyManager::default();
        let start = Instant::now();
        let capture = open(manager.press_at(start));
        assert_eq!(manager.press_at(start), PressAction::Ignore);
        assert!(manager.begin_work().is_none(), "no paste while capturing");
        manager.end_work(capture);

        let paste = manager.begin_work().expect("paste starts");
        manager.end_session();
        assert_eq!(manager.press_at(Instant::now()), PressAction::Ignore);
        let later = Instant::now() + Duration::from_secs(11);
        let next = open(manager.press_at(later));

        // The stuck paste finishing late must not end the newer capture.
        assert!(!manager.is_current(paste));
        manager.end_work(paste);
        assert!(manager.is_current(next));
    }

    #[test]
    fn stuck_capture_with_open_popup_forces_close() {
        let manager = HotkeyManager::default();
        let start = Instant::now();
        let _stuck = open(manager.press_at(start));
        let later = start + Duration::from_secs(11);
        assert_eq!(manager.press_at(later), PressAction::ForceClose);
        // Afterwards the hotkey works normally again.
        manager.end_session();
        open(manager.press_at(later));
    }

    #[test]
    fn reopen_only_when_closed() {
        let manager = HotkeyManager::default();
        assert!(manager.reopen());
        assert!(!manager.reopen());
        assert_eq!(manager.on_press(), PressAction::Close);
    }
}
