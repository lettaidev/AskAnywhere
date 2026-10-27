//! The open popup session: target app, captured text, conversation and answer. Every state
//! change goes through the core state table. The session lives only while the popup is
//! open (`clear` runs on every hide); its id is the popup's show sequence, so events and IPC
//! calls of an older session are dropped. Requests: `runs`; Replace/Insert/Copy: `apply`.
//! Errors are codes the popup translates.

mod apply;
mod runs;
mod screen;

use askanywhere_core::SensitiveText;
use askanywhere_core::app_rules::{self, AppRule};
use askanywhere_core::builtin_commands::DefaultAction;
use askanywhere_core::providers::ChatRequest;
use askanywhere_core::session_state_table::{self as table, Effect, SessionEvent, SessionState};
use askanywhere_core::text_limits;
use std::sync::Arc;

use askanywhere_platform::capture::{CaptureResult, CaptureStrategy, Captured, UnsupportedReason};
use askanywhere_platform::platform_types::WindowHandle;
use askanywhere_platform::target_window::TargetWindow;
use askanywhere_platform::windows::capture_orchestrator::CaptureOrchestrator;
use askanywhere_platform::windows::screen_region_overlay::RegionRequest;
use parking_lot::Mutex;
use tauri::async_runtime::JoinHandle;

pub use apply::{ApplyAction, ApplyKind, ApplyPlan, SessionResult};
pub use runs::RunKind;

use crate::session_view::{SessionError, SessionView};

#[derive(Default)]
pub struct SessionStore {
    orchestrator: CaptureOrchestrator,
    inner: Mutex<Option<Session>>,
}

pub(crate) struct Session {
    pub id: u64,
    pub state: SessionState,
    pub target: Option<TargetWindow>,
    pub rule: AppRule,
    /// Commands the popup shows first for this app (ids).
    pub pinned: Vec<String>,
    /// `None` while capturing.
    pub capture: Option<CaptureResult>,
    /// Focus was on a grid cell not being edited (Excel "Ready" mode), or in a spreadsheet
    /// where that could not be told.
    pub grid_cell: bool,
    /// The full selection (before the input limit cut it) holds an embedded object.
    pub has_object: bool,
    /// The full selection ends with a line break (a paragraph mark in Word).
    pub ends_with_break: bool,
    /// Captured text, cut to the input limit.
    pub selection: Option<SensitiveText>,
    pub truncated: bool,
    /// The limit the selection was cut to (characters).
    pub input_limit: usize,
    /// Conversation for the current answer (without it).
    pub request: Option<ChatRequest>,
    pub answer: SensitiveText,
    pub error: Option<SessionError>,
    pub default_action: DefaultAction,
    /// Command that started the conversation (`None`: typed prompt); picks the provider.
    pub command: Option<String>,
    /// The typed prompt or follow-up question of the current answer (history).
    pub prompt: Option<SensitiveText>,
    /// The answer rewrites the user's text (fix, shorter, translate…): paste it as written.
    pub rewrite: bool,
    /// Current request; pieces of older ones are dropped.
    pub run: u64,
    task: Option<JoinHandle<()>>,
    /// The user went back to the target app since the popup opened.
    pub interacted: bool,
    /// The screen-area overlay of this session (while it may be up): ending the session
    /// cancels it, so no overlay outlives its session.
    region: Option<Arc<RegionRequest>>,
}

impl Session {
    fn new(id: u64, target: Option<TargetWindow>, rule: AppRule, pinned: Vec<String>) -> Self {
        Self {
            id,
            state: SessionState::Capturing,
            target,
            rule,
            pinned,
            capture: None,
            grid_cell: false,
            has_object: false,
            ends_with_break: false,
            selection: None,
            truncated: false,
            input_limit: 0,
            request: None,
            answer: SensitiveText::default(),
            error: None,
            default_action: DefaultAction::Replace,
            command: None,
            prompt: None,
            rewrite: false,
            run: 0,
            task: None,
            interacted: false,
            region: None,
        }
    }

    /// Nothing may be read from or sent for this app (password managers, password fields).
    pub fn locked(&self) -> bool {
        matches!(
            self.capture,
            None | Some(CaptureResult::Unsupported(
                UnsupportedReason::Blocked | UnsupportedReason::PasswordField
            ))
        )
    }

    /// Replace / Insert below may paste into the target app (a screen area: never into a
    /// password field, which the capture did not check).
    pub fn paste_allowed(&self) -> bool {
        self.target
            .as_ref()
            .is_some_and(|t| !(t.elevated || (self.is_screen() && t.password_edit)))
            && !self.rule.copy_only()
            && matches!(
                self.capture,
                Some(
                    CaptureResult::Selected { .. }
                        | CaptureResult::Empty
                        | CaptureResult::ScreenArea(_)
                )
            )
    }

    /// The target app is a spreadsheet (Excel and the like).
    fn in_spreadsheet(&self) -> bool {
        self.target
            .as_ref()
            .is_some_and(|t| app_rules::builtin_app_presets::is_spreadsheet(&t.exe_name))
    }

    fn cancel_request(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        if let Some(region) = &self.region {
            region.cancel();
        }
    }
}

impl SessionStore {
    /// Prepares capture helpers in the background (UI Automation client).
    pub fn warm_up(&self) {
        self.orchestrator.warm_up();
    }

    /// Captures the selection in `target`; blocks, so only call it from a worker thread.
    pub fn capture(&self, target: &TargetWindow, strategy: CaptureStrategy) -> Captured {
        self.orchestrator.capture(target, strategy)
    }

    /// Session `id` starts capturing from `target`, with its app's rule and pinned commands.
    pub fn begin(&self, id: u64, target: Option<TargetWindow>, rule: AppRule, pinned: Vec<String>) {
        let old = self
            .inner
            .lock()
            .replace(Session::new(id, target, rule, pinned));
        if let Some(mut old) = old {
            old.cancel_request();
        }
    }

    /// Stores session `id`'s capture result, the selection cut to `max_chars`. False if that
    /// session is gone.
    pub fn store_capture(&self, id: u64, captured: impl Into<Captured>, max_chars: usize) -> bool {
        let Captured { result, grid_cell } = captured.into();
        self.with(id, |s| {
            // Unknown (UI Automation did not answer): in a spreadsheet, assume a selected
            // cell, so a multi-line paste can never fill the neighbouring cells.
            s.grid_cell = grid_cell.unwrap_or_else(|| s.in_spreadsheet());
            if let CaptureResult::Selected { text, .. } = &result {
                // Checked on the whole selection: the part cut off is still replaced.
                s.has_object = text.expose().contains(apply::OBJECT_MARK);
                s.ends_with_break = text.expose().ends_with(['\r', '\n']);
                let (text, truncated) = text_limits::limit_input(text.clone(), max_chars);
                s.selection = Some(text);
                s.truncated = truncated;
                s.input_limit = max_chars;
            }
            s.capture = Some(result);
            transition(s, SessionEvent::CaptureFinished);
        })
        .is_some()
    }

    /// Ends the session and cancels its request (every hide path).
    pub fn clear(&self) {
        if let Some(mut session) = self.inner.lock().take() {
            session.cancel_request();
        }
    }

    pub fn current_id(&self) -> Option<u64> {
        self.inner.lock().as_ref().map(|s| s.id)
    }

    /// Session `id`'s target app (`Ok(None)`: it has none, e.g. opened from the tray), for a
    /// screen area started from its popup. Refused when it is locked (nothing read yet, or
    /// the app is off limits).
    pub fn unlocked_target(&self, id: u64) -> Result<Option<TargetWindow>, &'static str> {
        self.with(id, |s| {
            if s.locked() {
                Err("sessionLocked")
            } else {
                Ok(s.target.clone())
            }
        })
        .unwrap_or(Err("sessionClosed"))
    }

    /// Hotkey, Close, Stop, Blur for session `id`. `None` if `id` is not the open session.
    pub fn event(&self, id: u64, event: SessionEvent, close_on_blur: bool) -> Option<Effect> {
        self.with(id, |s| {
            let (next, effect) = table::next(s.state, event, close_on_blur);
            if let Some(next) = next {
                s.state = next;
            }
            if matches!(effect, Effect::StopRequest | Effect::Close) {
                s.cancel_request();
            }
            effect
        })
    }

    /// A window came to the foreground: if it is the target, remember it.
    pub fn foreground_changed(&self, window: WindowHandle) {
        if let Some(s) = self.inner.lock().as_mut()
            && s.target.as_ref().is_some_and(|t| t.hwnd == window)
            && transition(s, SessionEvent::TargetFocused) == Effect::MarkInteracted
        {
            s.interacted = true;
            tracing::info!(session = s.id, "target app focused while popup open");
        }
    }

    pub fn view(&self) -> SessionView {
        SessionView::of(self.inner.lock().as_ref())
    }

    fn with<T>(&self, id: u64, f: impl FnOnce(&mut Session) -> T) -> Option<T> {
        self.inner.lock().as_mut().filter(|s| s.id == id).map(f)
    }
}

/// Moves `session` per the table (never closes here: closing is the hide path's job).
fn transition(session: &mut Session, event: SessionEvent) -> Effect {
    let (next, effect) = table::next(session.state, event, false);
    if let Some(next) = next {
        session.state = next;
    }
    effect
}

#[cfg(test)]
#[path = "session_store_tests.rs"]
mod tests;
