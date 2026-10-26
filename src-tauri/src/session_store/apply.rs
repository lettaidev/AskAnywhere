//! Replace / Insert below / Copy of the open session's answer, and bringing a result back
//! when a paste could not run after the popup hid.

use askanywhere_core::SensitiveText;
use askanywhere_core::app_rules::{AppRule, PasteFormat, RiskClass};
use askanywhere_core::builtin_commands::DefaultAction;
use askanywhere_core::markdown_to_plain_text::{as_written, to_plain_text};
use askanywhere_core::markdown_to_sanitized_html::{inline_single_paragraph, to_sanitized_html};
use askanywhere_core::providers::{ChatRequest, Role};
use askanywhere_core::session_state_table::{Effect, SessionEvent, SessionState};
use askanywhere_platform::capture::CaptureResult;
use askanywhere_platform::paste::PasteMode;
use askanywhere_platform::target_window::TargetWindow;
use serde::Deserialize;

use super::{Session, SessionStore, transition};

/// What Word and Outlook put in plain text for a picture, chart or other embedded object.
pub(super) const OBJECT_MARK: char = '\u{FFFC}';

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
    /// stripped). Trailing newlines are dropped, so a chat app's Enter is never pasted; a
    /// Replace of a selection that ended a paragraph ends with one line break again.
    pub text: SensitiveText,
    /// Sanitized HTML next to `text`, for apps whose rule pastes rich text (generated answers
    /// only: rewrites paste as written).
    pub html: Option<SensitiveText>,
    /// Replace became Copy: the user went back to the app, so the selection may differ.
    pub downgraded: bool,
    /// The session's result, to show it again if the paste cannot run after the popup hid.
    pub result: SessionResult,
}

/// A finished result, detached from its (closed) session.
pub struct SessionResult {
    rule: AppRule,
    pinned: Vec<String>,
    capture: Option<CaptureResult>,
    grid_cell: bool,
    has_object: bool,
    ends_with_break: bool,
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
        let mut text = s.paste_text();
        if text.is_empty() {
            return Err("noAnswer");
        }
        let nothing_selected = matches!(
            s.capture,
            Some(CaptureResult::Empty | CaptureResult::ScreenArea(_))
        );
        let (kind, downgraded) = match action {
            ApplyAction::Copy => (ApplyKind::Copy, false),
            _ if !s.paste_allowed() => return Err("pasteNotAllowed"),
            // A screen area is not text in the app: there is nothing to replace.
            ApplyAction::Replace if s.is_screen() => return Err("replaceNotForScreen"),
            ApplyAction::Replace if s.interacted => (ApplyKind::Copy, true),
            // Nothing selected: "below" has no anchor, so paste at the caret.
            ApplyAction::Replace | ApplyAction::InsertBelow if nothing_selected => {
                refuse(s.replace_refusal())?;
                (ApplyKind::Paste(PasteMode::Replace), false)
            }
            ApplyAction::Replace => {
                refuse(s.replace_refusal())?;
                if s.ends_paragraph() {
                    text = SensitiveText::new(format!("{}\r\n", text.expose()));
                }
                (ApplyKind::Paste(PasteMode::Replace), false)
            }
            ApplyAction::InsertBelow => {
                refuse(s.insert_refusal())?;
                let newline = s.rule.newline_key;
                (ApplyKind::Paste(PasteMode::InsertBelow { newline }), false)
            }
        };
        let rich = s.rule.paste_format == PasteFormat::Rich && !s.rewrite;
        let html = match &kind {
            ApplyKind::Paste(mode) if rich => Some(s.rich_text(*mode)),
            _ => None,
        };
        if transition(s, SessionEvent::Apply) != Effect::StartApply {
            return Err("notReady");
        }
        Ok(ApplyPlan {
            target: s.target.clone(),
            kind,
            text,
            html,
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
        let mut session = Session::new(id, target, result.rule, result.pinned);
        session.state = SessionState::Done;
        session.capture = result.capture;
        session.grid_cell = result.grid_cell;
        session.has_object = result.has_object;
        session.ends_with_break = result.ends_with_break;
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

impl Session {
    /// The answer as it would be pasted: a rewrite as written, a generated answer as plain
    /// text, without trailing line breaks.
    pub fn paste_text(&self) -> SensitiveText {
        let text = if self.rewrite {
            as_written(self.answer.expose())
        } else {
            to_plain_text(self.answer.expose())
        };
        SensitiveText::new(text.trim_end_matches(['\r', '\n']))
    }

    /// Why Replace (or a paste at the caret) must not run, if it must not.
    pub fn replace_refusal(&self) -> Option<&'static str> {
        if self.has_object {
            // Pasting over the selection would delete the picture or object in it.
            return Some("objectInSelection");
        }
        if !self.grid_cell {
            return None;
        }
        let text = self.paste_text();
        if text.expose().contains(['\n', '\r', '\t']) {
            return Some("multiLineInCell");
        }
        // A selected cell takes pasted text as typed: "=…" would become a formula.
        looks_like_formula(text.expose()).then_some("formulaInCell")
    }

    /// Why Insert below must not run, if it must not.
    pub fn insert_refusal(&self) -> Option<&'static str> {
        // Right + new line on a selected cell moves to other cells instead of a new line.
        self.grid_cell.then_some("insertInCell")
    }

    /// The selection ended with a paragraph mark (Word selects it with a whole paragraph):
    /// the replacement must end with one too, or the next paragraph is joined to it. Not in
    /// chat apps (a line break there is an unwanted empty line) or grid cells.
    fn ends_paragraph(&self) -> bool {
        self.ends_with_break && self.rule.risk_class != RiskClass::Chat && !self.grid_cell
    }

    /// Sanitized HTML of the answer; links survive only if the user's own text has them. A
    /// one-paragraph answer replacing text inside a paragraph is pasted without its own
    /// paragraph, so the paragraph is not split.
    fn rich_text(&self, mode: PasteMode) -> SensitiveText {
        let mut inputs: Vec<&str> = self.selection.iter().map(SensitiveText::expose).collect();
        if let Some(request) = &self.request {
            inputs.extend(
                request
                    .messages
                    .iter()
                    .filter(|m| m.role == Role::User)
                    .map(|m| m.content.expose()),
            );
        }
        let html = to_sanitized_html(self.answer.expose(), &inputs);
        let inline = mode == PasteMode::Replace && !self.ends_paragraph();
        SensitiveText::new(if inline {
            inline_single_paragraph(&html).to_owned()
        } else {
            html
        })
    }
}

/// Text a spreadsheet would read as a formula (a plain number such as "-5" is fine).
fn looks_like_formula(text: &str) -> bool {
    let text = text.trim();
    text.starts_with(['=', '+', '-', '@']) && text.parse::<f64>().is_err()
}

fn refuse(refusal: Option<&'static str>) -> Result<(), &'static str> {
    refusal.map_or(Ok(()), Err)
}

impl SessionResult {
    fn of(s: &Session) -> Self {
        Self {
            rule: s.rule,
            pinned: s.pinned.clone(),
            capture: s.capture.clone(),
            grid_cell: s.grid_cell,
            has_object: s.has_object,
            ends_with_break: s.ends_with_break,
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
