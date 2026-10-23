//! The history window: lists, searches, copies and deletes saved answers. Its capability
//! grants only the history commands; it cannot change settings.

use tauri::{AppHandle, Runtime};

use crate::tool_window::{self, ToolWindow};

pub const HISTORY_LABEL: &str = "history";

const SPEC: ToolWindow = ToolWindow {
    label: HISTORY_LABEL,
    page: "history.html",
    size: (720.0, 640.0),
    min_size: (480.0, 400.0),
};

/// Shows the history window, creating it if needed (never on the main thread).
pub fn open<R: Runtime>(app: &AppHandle<R>) {
    tool_window::open(app, &SPEC, None);
}
