//! The app window the user invoked AskAnywhere from.

use crate::platform_types::WindowHandle;

/// Identity and traits of the foreground window at hotkey time.
///
/// Identity is hwnd + pid + process start time: a window handle or pid alone may be reused
/// by another app between capture and paste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetWindow {
    pub hwnd: WindowHandle,
    /// Process owning `hwnd`.
    pub pid: u32,
    /// Process creation time (FILETIME ticks); 0 if it could not be read.
    pub process_start: u64,
    /// Process showing the content: `pid`, except for Store apps whose frame window belongs
    /// to `ApplicationFrameHost.exe` while the app runs in its own process.
    pub content_pid: u32,
    /// Executable file name of the content process, e.g. `WINWORD.EXE`. Used for built-in
    /// app rules; not logged.
    pub exe_name: String,
    /// Friendly app name for the AI context and the settings window ("Microsoft Word"):
    /// the exe's version-info description, else the exe name without `.exe`. Never a window
    /// title (titles can hold document names or URLs).
    pub app_name: String,
    /// A console window (Windows Terminal or classic console): Enter or a multi-line paste
    /// runs commands there, so results are Copy-only.
    pub is_terminal: bool,
    /// Child window with keyboard focus inside the target, if Windows reports one.
    pub focus: Option<WindowHandle>,
    /// Runs at a higher integrity level than AskAnywhere (e.g. "Run as administrator"), or
    /// its level could not be read. Windows then blocks our input and UI Automation.
    pub elevated: bool,
    /// The focused child is a classic Win32 password edit box.
    pub password_edit: bool,
}
