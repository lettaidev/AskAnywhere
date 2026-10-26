//! Screen-area sessions: the overlay is up (`Selecting`, the popup hidden), then the chosen
//! area, or the reason there is none, becomes the session's capture.

use std::sync::Arc;

use askanywhere_core::app_rules::AppRule;
use askanywhere_core::session_state_table::{SessionEvent, SessionState};
use askanywhere_platform::capture::{CaptureResult, ScreenImage, UnsupportedReason};
use askanywhere_platform::target_window::TargetWindow;
use askanywhere_platform::windows::screen_region_overlay::RegionRequest;

use super::{Session, SessionStore, transition};

impl SessionStore {
    /// Session `id` starts with the screen-area overlay. The returned request cancels that
    /// overlay; the session keeps it and cancels it on every way it ends.
    pub fn begin_selecting(
        &self,
        id: u64,
        target: Option<TargetWindow>,
        rule: AppRule,
        pinned: Vec<String>,
    ) -> Arc<RegionRequest> {
        let request = Arc::new(RegionRequest::default());
        let mut session = Session::new(id, target, rule, pinned);
        session.state = SessionState::Selecting;
        session.region = Some(Arc::clone(&request));
        if let Some(mut old) = self.inner.lock().replace(session) {
            old.cancel_request();
        }
        request
    }

    /// Stores the chosen area. False if session `id` is gone or no longer selecting.
    pub fn store_screen_capture(&self, id: u64, image: ScreenImage) -> bool {
        self.store_screen(id, CaptureResult::ScreenArea(image))
    }

    /// No area (the screen could not be grabbed or encoded): the popup still opens, like
    /// with no target app.
    pub fn store_screen_failure(&self, id: u64) -> bool {
        let unavailable = UnsupportedReason::ScreenUnavailable;
        self.store_screen(id, CaptureResult::Unsupported(unavailable))
    }

    fn store_screen(&self, id: u64, result: CaptureResult) -> bool {
        self.with(id, |s| {
            if s.state != SessionState::Selecting {
                return false;
            }
            // Insert pastes at the caret: in a spreadsheet, assume a selected cell.
            s.grid_cell = s.in_spreadsheet();
            s.capture = Some(result);
            s.region = None;
            transition(s, SessionEvent::CaptureFinished);
            true
        })
        .unwrap_or(false)
    }
}

impl Session {
    /// The input is a screen area, not text.
    pub fn is_screen(&self) -> bool {
        self.screen_image().is_some()
    }

    /// The session came from the screen hotkey or tray: an area, or none (screen
    /// unavailable).
    pub fn opened_by_screen_capture(&self) -> bool {
        matches!(
            self.capture,
            Some(
                CaptureResult::ScreenArea(_)
                    | CaptureResult::Unsupported(UnsupportedReason::ScreenUnavailable)
            )
        )
    }

    pub fn screen_image(&self) -> Option<&ScreenImage> {
        match &self.capture {
            Some(CaptureResult::ScreenArea(image)) => Some(image),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "screen_tests.rs"]
mod tests;
