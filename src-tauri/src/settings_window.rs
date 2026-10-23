//! The settings window. Tabs General / AI / Commands / Apps / Privacy / Advanced / About. Its
//! own capability file grants it the provider, preference, hotkey, command-list, app-rule
//! and export/import commands; it never sees session or history text.

use tauri::{AppHandle, Emitter, Runtime};

use crate::tool_window::{self, ToolWindow};

pub const SETTINGS_LABEL: &str = "settings";

const SPEC: ToolWindow = ToolWindow {
    label: SETTINGS_LABEL,
    page: "settings.html",
    size: (640.0, 680.0),
    min_size: (480.0, 480.0),
};

/// Shows the settings window, creating it if needed (never on the main thread).
pub fn open<R: Runtime>(app: &AppHandle<R>) {
    tool_window::open(app, &SPEC, None);
}

/// Shows the settings window on its About tab.
pub fn open_about<R: Runtime>(app: &AppHandle<R>) {
    let existed = tauri::Manager::get_webview_window(app, SETTINGS_LABEL).is_some();
    if let Some(window) = tool_window::open(app, &SPEC, Some("about"))
        && existed
    {
        let _ = window.emit_to(SETTINGS_LABEL, "settings:show-tab", "about");
    }
}
