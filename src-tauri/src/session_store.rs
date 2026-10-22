//! The open popup session: target app, captured text, conversation and answer. Every state
//! change goes through the core state table. The session lives only while the popup is
//! open (`clear` runs on every hide); its id is the popup's show sequence, so events and IPC
//! calls of an older session are dropped. Requests: `runs`; Replace/Insert/Copy: `apply`.
//! Errors are codes the popup translates.

mod apply;
mod runs;

use askanywhere_core::SensitiveText;
use askanywhere_core::app_rules::AppRule;
use askanywhere_core::builtin_commands::DefaultAction;
use askanywhere_core::providers::ChatRequest;
use askanywhere_core::session_state_table::{self as table, Effect, SessionEvent, SessionState};
use askanywhere_core::text_limits;
use askanywhere_platform::capture::{CaptureResult, CaptureStrategy, UnsupportedReason};
use askanywhere_platform::platform_types::WindowHandle;
use askanywhere_platform::target_window::TargetWindow;
use askanywhere_platform::windows::capture_orchestrator::CaptureOrchestrator;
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
    /// `None` while capturing.
    pub capture: Option<CaptureResult>,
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
    /// The answer rewrites the user's text (fix, shorter, translate…): paste it as written.
    pub rewrite: bool,
    /// Current request; pieces of older ones are dropped.
    pub run: u64,
    task: Option<JoinHandle<()>>,
    /// The user went back to the target app since the popup opened.
    pub interacted: bool,
}

impl Session {
    fn new(id: u64, target: Option<TargetWindow>, rule: AppRule) -> Self {
        Self {
            id,
            state: SessionState::Capturing,
            target,
            rule,
            capture: None,
            selection: None,
            truncated: false,
            input_limit: 0,
            request: None,
            answer: SensitiveText::default(),
            error: None,
            default_action: DefaultAction::Replace,
            command: None,
            rewrite: false,
            run: 0,
            task: None,
            interacted: false,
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

    /// Replace / Insert below may paste into the target app.
    pub fn paste_allowed(&self) -> bool {
        self.target.as_ref().is_some_and(|t| !t.elevated)
            && !self.rule.copy_only()
            && matches!(
                self.capture,
                Some(CaptureResult::Selected { .. } | CaptureResult::Empty)
            )
    }

    fn cancel_request(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

impl SessionStore {
    /// Prepares capture helpers in the background (UI Automation client).
    pub fn warm_up(&self) {
        self.orchestrator.warm_up();
    }

    /// Captures the selection in `target`; blocks, so only call it from a worker thread.
    pub fn capture(&self, target: &TargetWindow, strategy: CaptureStrategy) -> CaptureResult {
        self.orchestrator.capture(target, strategy)
    }

    /// Session `id` starts capturing from `target`.
    pub fn begin(&self, id: u64, target: Option<TargetWindow>, rule: AppRule) {
        let old = self.inner.lock().replace(Session::new(id, target, rule));
        if let Some(mut old) = old {
            old.cancel_request();
        }
    }

    /// Stores session `id`'s capture result, the selection cut to `max_chars`. False if that
    /// session is gone.
    pub fn store_capture(&self, id: u64, result: CaptureResult, max_chars: usize) -> bool {
        self.with(id, |s| {
            if let CaptureResult::Selected { text, .. } = &result {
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
