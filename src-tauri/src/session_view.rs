//! What the popup shows for the open session (returned by the `session_view` command), and
//! the status names shared by the view and the log (no user text in the names).

use askanywhere_core::SensitiveText;
use askanywhere_core::builtin_commands::DefaultAction;
use askanywhere_core::providers::ProviderError;
use askanywhere_core::session_state_table::SessionState;
use askanywhere_platform::capture::{CaptureMethod, CaptureResult, UnsupportedReason};
use serde::Serialize;

use crate::session_store::Session;

/// Why a request failed: a provider error or an app-side reason.
#[derive(Debug, Clone)]
pub struct SessionError {
    /// `noProvider`, `keyUnavailable`, or a `ProviderError::code`.
    pub code: &'static str,
    pub status: Option<u16>,
    /// The provider's own message: shown, never logged.
    pub detail: Option<SensitiveText>,
}

impl SessionError {
    pub fn app(code: &'static str) -> Self {
        Self {
            code,
            status: None,
            detail: None,
        }
    }
}

impl From<ProviderError> for SessionError {
    fn from(error: ProviderError) -> Self {
        let code = error.code();
        match error {
            ProviderError::Http { status, detail, .. } => Self {
                code,
                status: Some(status),
                detail,
            },
            _ => Self::app(code),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorView {
    code: &'static str,
    status: Option<u16>,
    detail: Option<String>,
}

impl From<&SessionError> for ErrorView {
    fn from(error: &SessionError) -> Self {
        Self {
            code: error.code,
            status: error.status,
            detail: error.detail.as_ref().map(|d| d.expose().to_owned()),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    session_id: u64,
    /// `none`, `capturing`, `selecting`, `ready`, `streaming`, `done`, `failed`, `stopped`,
    /// `applying`.
    state: &'static str,
    /// `capturing`, `selected`, `empty`, `screen` (a screen area) or `unsupported`.
    capture: &'static str,
    /// Capture method (`uia`/`clipboard`) or unsupported reason.
    capture_detail: Option<&'static str>,
    selection: Option<String>,
    /// Preview of the screen area (`data:image/jpeg;base64,…`), only for screen sessions.
    image: Option<String>,
    /// The selection was longer than the input limit and was cut.
    truncated: bool,
    /// That limit, in characters.
    input_limit: usize,
    /// Commands and prompts are off (password managers, password fields).
    locked: bool,
    /// Replace / Insert below allowed (not in terminals, elevated or missing targets).
    paste_allowed: bool,
    /// The user went back to the app: Replace will copy instead.
    interacted: bool,
    /// Why Replace is off for this answer (`objectInSelection`, `multiLineInCell`,
    /// `screenArea`).
    replace_blocked: Option<&'static str>,
    /// Why Insert below is off (`insertInCell`).
    insert_blocked: Option<&'static str>,
    /// Commands shown first for this app (ids, in the user's order of pinning).
    pinned: Vec<String>,
    run: u64,
    answer: String,
    error: Option<ErrorView>,
    /// What Enter does on a finished answer: `replace`, `insertBelow` or `copy`.
    default_action: &'static str,
}

impl SessionView {
    pub(crate) fn of(session: Option<&Session>) -> Self {
        let Some(s) = session else {
            return Self {
                session_id: 0,
                state: "none",
                capture: "capturing",
                capture_detail: None,
                selection: None,
                image: None,
                truncated: false,
                input_limit: 0,
                locked: true,
                paste_allowed: false,
                interacted: false,
                replace_blocked: None,
                insert_blocked: None,
                pinned: Vec::new(),
                run: 0,
                answer: String::new(),
                error: None,
                default_action: "copy",
            };
        };
        let (capture, capture_detail) = s.capture.as_ref().map_or(("capturing", None), describe);
        let paste_allowed = s.paste_allowed();
        // A failed answer is partial: Enter copies it; pasting it takes an explicit click.
        let failed = s.state == SessionState::Failed;
        let (replace_blocked, insert_blocked) = if paste_allowed {
            if s.is_screen() {
                // Insert pastes at the caret, so the caret paste's rules apply to it.
                (Some("screenArea"), s.replace_refusal())
            } else {
                (s.replace_refusal(), s.insert_refusal())
            }
        } else {
            (None, None)
        };
        // A screen area: Enter copies; Insert (at the caret) takes an explicit choice, since
        // nothing was selected in the app.
        let pastes = paste_allowed && !failed && !s.is_screen();
        let default_action = match s.default_action {
            DefaultAction::Replace if pastes && replace_blocked.is_none() => "replace",
            DefaultAction::InsertBelow if pastes && insert_blocked.is_none() => "insertBelow",
            _ => "copy",
        };
        Self {
            session_id: s.id,
            state: state_name(s.state),
            capture,
            capture_detail,
            selection: s.selection.as_ref().map(|t| t.expose().to_owned()),
            image: s
                .screen_image()
                .map(|image| image.thumbnail.data_url().as_str().to_owned()),
            truncated: s.truncated,
            input_limit: s.input_limit,
            locked: s.locked(),
            paste_allowed,
            interacted: s.interacted,
            replace_blocked,
            insert_blocked,
            pinned: s.pinned.clone(),
            run: s.run,
            answer: s.answer.expose().to_owned(),
            error: s.error.as_ref().map(ErrorView::from),
            default_action,
        }
    }
}

pub fn state_name(state: SessionState) -> &'static str {
    match state {
        SessionState::Capturing => "capturing",
        SessionState::Selecting => "selecting",
        SessionState::Ready => "ready",
        SessionState::Streaming => "streaming",
        SessionState::Done => "done",
        SessionState::Failed => "failed",
        SessionState::Stopped => "stopped",
        SessionState::Applying => "applying",
    }
}

/// Capture status and detail names.
pub fn describe(result: &CaptureResult) -> (&'static str, Option<&'static str>) {
    match result {
        CaptureResult::Selected { method, .. } => (
            "selected",
            Some(match method {
                CaptureMethod::Uia => "uia",
                CaptureMethod::Clipboard => "clipboard",
            }),
        ),
        CaptureResult::Empty => ("empty", None),
        CaptureResult::ScreenArea(_) => ("screen", None),
        CaptureResult::Unsupported(reason) => (
            "unsupported",
            Some(match reason {
                UnsupportedReason::NoTarget => "noTarget",
                UnsupportedReason::Blocked => "blocked",
                UnsupportedReason::Elevated => "elevated",
                UnsupportedReason::PasswordField => "passwordField",
                UnsupportedReason::ClipboardUnsafe => "clipboardUnsafe",
                UnsupportedReason::ScreenUnavailable => "screenUnavailable",
            }),
        ),
    }
}
