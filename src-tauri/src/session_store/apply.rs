//! Replace / Insert below / Copy of the open session's answer, and bringing a result back
//! when a paste could not run after the popup hid.

use askanywhere_core::SensitiveText;
use askanywhere_core::app_rules::AppRule;
use askanywhere_core::builtin_commands::DefaultAction;
use askanywhere_core::markdown_to_plain_text::{as_written, to_plain_text};
use askanywhere_core::providers::ChatRequest;
use askanywhere_core::session_state_table::{Effect, SessionEvent, SessionState};
use askanywhere_platform::capture::CaptureResult;
use askanywhere_platform::paste::PasteMode;
use askanywhere_platform::target_window::TargetWindow;
use serde::Deserialize;

use super::{Session, SessionStore, transition};

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ApplyAction {
    Replace,
    InsertBelow,
    Copy,
}

pub enum ApplyKind {
    Copy,
    Paste(PasteMode),
}

pub struct ApplyPlan {
    pub target: Option<TargetWindow>,
    pub kind: ApplyKind,
    /// Text to paste: a rewrite as written, a generated answer as plain text (Markdown
    /// stripped). Trailing newlines are always dropped, so a chat app's Enter is never pasted.
    pub text: SensitiveText,
    /// Replace became Copy: the user went back to the app, so the selection may differ.
    pub downgraded: bool,
    /// The session's result, to show it again if the paste cannot run after the popup hid.
    pub result: SessionResult,
}

/// A finished result, detached from its (closed) session.
pub struct SessionResult {
    rule: AppRule,
    capture: Option<CaptureResult>,
    selection: Option<SensitiveText>,
    truncated: bool,
    input_limit: usize,
    request: Option<ChatRequest>,
    answer: SensitiveText,
    default_action: DefaultAction,
    /// Picks the provider for Regenerate / follow-ups after the result comes back.
    command: Option<String>,
    rewrite: bool,
}

impl SessionStore {
    /// Claims the answer for Replace / Insert below / Copy. Errors are codes.
    pub fn begin_apply(&self, id: u64, action: ApplyAction) -> Result<ApplyPlan, &'static str> {
        let mut guard = self.inner.lock();
        let s = guard
            .as_mut()
            .filter(|s| s.id == id)
            .ok_or("sessionClosed")?;
        let text = if s.rewrite {
            as_written(s.answer.expose())
        } else {
            to_plain_text(s.answer.expose())
        };
        let text = SensitiveText::new(text.trim_end_matches(['\r', '\n']));
        if text.is_empty() {
            return Err("noAnswer");
        }
        let (kind, downgraded) = match action {
            ApplyAction::Copy => (ApplyKind::Copy, false),
            _ if !s.paste_allowed() => return Err("pasteNotAllowed"),
            ApplyAction::Replace if s.interacted => (ApplyKind::Copy, true),
            // Nothing selected: "below" has no anchor, so paste at the caret.
            ApplyAction::Replace | ApplyAction::InsertBelow
                if matches!(s.capture, Some(CaptureResult::Empty)) =>
            {
                (ApplyKind::Paste(PasteMode::Replace), false)
            }
            ApplyAction::Replace => (ApplyKind::Paste(PasteMode::Replace), false),
            ApplyAction::InsertBelow => {
                let newline = s.rule.newline_key;
                (ApplyKind::Paste(PasteMode::InsertBelow { newline }), false)
            }
        };
        if transition(s, SessionEvent::Apply) != Effect::StartApply {
            return Err("notReady");
        }
        Ok(ApplyPlan {
            target: s.target.clone(),
            kind,
            text,
            downgraded,
            result: SessionResult::of(s),
        })
    }

    /// The apply did not change anything: show the result again.
    pub fn apply_refused(&self, id: u64) {
        self.with(id, |s| transition(s, SessionEvent::ApplyRefused));
    }

    /// Session `id` (a fresh popup show) presents `result` again, ready to apply.
    pub fn restore_result(&self, id: u64, target: Option<TargetWindow>, result: SessionResult) {
        let mut session = Session::new(id, target, result.rule);
        session.state = SessionState::Done;
        session.capture = result.capture;
        session.selection = result.selection;
        session.truncated = result.truncated;
        session.input_limit = result.input_limit;
        session.request = result.request;
        session.answer = result.answer;
        session.default_action = result.default_action;
        session.command = result.command;
        session.rewrite = result.rewrite;
        // Aborts nothing: the popup was hidden, so no session (and no request) is open.
        self.inner.lock().replace(session);
    }
}

impl SessionResult {
    fn of(s: &Session) -> Self {
        Self {
            rule: s.rule,
            capture: s.capture.clone(),
            selection: s.selection.clone(),
            truncated: s.truncated,
            input_limit: s.input_limit,
            request: s.request.clone(),
            answer: s.answer.clone(),
            default_action: s.default_action,
            command: s.command.clone(),
            rewrite: s.rewrite,
        }
    }
}
