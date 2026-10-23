//! Builds a [`TargetWindow`] from the foreground window and re-checks its identity later.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    ES_PASSWORD, FindWindowExW, GUITHREADINFO, GWL_STYLE, GetClassNameW, GetForegroundWindow,
    GetGUIThreadInfo, GetWindowLongPtrW, GetWindowThreadProcessId, IsWindow,
};
use windows::core::w;

use crate::platform_types::WindowHandle;
use crate::target_window::TargetWindow;
use crate::windows::{app_display_name, process_info};

/// Console windows (Windows Terminal, classic console), whatever process hosts them. Ctrl+C
/// there interrupts the running program; Enter or a multi-line paste runs commands.
const TERMINAL_CLASSES: &[&str] = &["CASCADIA_HOSTING_WINDOW_CLASS", "ConsoleWindowClass"];

fn is_terminal_class(window_class: &str) -> bool {
    TERMINAL_CLASSES
        .iter()
        .any(|class| class.eq_ignore_ascii_case(window_class))
}

pub(crate) fn hwnd(window: WindowHandle) -> HWND {
    HWND(window.raw() as *mut core::ffi::c_void)
}

fn handle(hwnd: HWND) -> WindowHandle {
    WindowHandle::from_raw(hwnd.0 as isize)
}

/// The current foreground window as a target, or `None` when there is none.
pub fn foreground_target() -> Option<TargetWindow> {
    // SAFETY: no arguments; returns a possibly-null handle.
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() {
        return None;
    }
    let (thread, pid) = window_thread_process(fg)?;
    let class = class_name(fg);
    let content_pid = (class == "ApplicationFrameWindow")
        .then(|| store_app_pid(fg))
        .flatten()
        .unwrap_or(pid);
    // Identity (start time) is the window owner's; rules and privileges are the content's.
    let process = process_info::open(content_pid);
    let exe_path = process
        .as_ref()
        .and_then(|p| p.exe_path())
        .unwrap_or_default();
    let focus = focused_child(thread);
    Some(TargetWindow {
        hwnd: handle(fg),
        pid,
        process_start: process_info::open(pid)
            .and_then(|p| p.start_time())
            .unwrap_or(0),
        content_pid,
        exe_name: process_info::exe_file_name(&exe_path),
        app_name: app_display_name::friendly_name(&exe_path),
        is_terminal: is_terminal_class(&class),
        focus: focus.map(handle),
        elevated: process.as_ref().is_none_or(|p| p.runs_above_us()),
        password_edit: focus.is_some_and(is_password_edit),
    })
}

/// Whether `target` is still the same window in the same process instance.
pub fn is_still_same(target: &TargetWindow) -> bool {
    let h = hwnd(target.hwnd);
    // SAFETY: IsWindow validates a possibly-stale handle.
    if !unsafe { IsWindow(Some(h)) }.as_bool() {
        return false;
    }
    let start = process_info::open(target.pid).and_then(|p| p.start_time());
    window_thread_process(h).is_some_and(|(_, pid)| pid == target.pid)
        && start.unwrap_or(0) == target.process_start
}

/// `target` is the foreground window and, if a focused child was recorded at capture,
/// that child still has keyboard focus.
pub fn is_in_front(target: &TargetWindow) -> bool {
    let h = hwnd(target.hwnd);
    // SAFETY: no arguments; returns a possibly-null handle.
    if unsafe { GetForegroundWindow() } != h {
        return false;
    }
    target.focus.is_none_or(|focus| {
        window_thread_process(h)
            .and_then(|(thread, _)| focused_child(thread))
            .map(handle)
            == Some(focus)
    })
}

/// Pid of the process owning `window` (0 if unknown).
pub fn window_pid(window: HWND) -> u32 {
    window_thread_process(window).map_or(0, |(_, pid)| pid)
}

/// GUI thread id of `target` (for caret/focus queries), or `None` if the window is gone.
pub fn window_thread(target: WindowHandle) -> Option<u32> {
    window_thread_process(hwnd(target)).map(|(thread, _)| thread)
}

/// Whether `pid` is the target (window or content process) or a descendant of it, up to
/// 3 levels: WebView2/Electron hosts touch the clipboard from helper processes.
pub fn belongs_to_target(pid: u32, target: &TargetWindow) -> bool {
    let is_target = |p: u32| p == target.pid || p == target.content_pid;
    pid != 0 && (is_target(pid) || process_info::ancestors(pid, 3).into_iter().any(is_target))
}

/// Store (UWP) apps: the frame window belongs to `ApplicationFrameHost.exe`; the app's own
/// process owns the `CoreWindow` child.
pub(crate) fn store_app_pid(frame: HWND) -> Option<u32> {
    // SAFETY: plain query on a live top-level window; returns null if there is no child.
    let core =
        unsafe { FindWindowExW(Some(frame), None, w!("Windows.UI.Core.CoreWindow"), None) }.ok()?;
    Some(window_pid(core)).filter(|&pid| pid != 0)
}

pub(crate) fn class_name(window: HWND) -> String {
    let mut class = [0u16; 128];
    // SAFETY: plain query on a possibly-stale handle; failure yields 0.
    let len = unsafe { GetClassNameW(window, &mut class) }.max(0) as usize;
    String::from_utf16_lossy(&class[..len])
}

pub(crate) fn window_thread_process(window: HWND) -> Option<(u32, u32)> {
    let mut pid = 0;
    // SAFETY: plain query; `pid` outlives the call.
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (thread != 0 && pid != 0).then_some((thread, pid))
}

fn focused_child(thread: u32) -> Option<HWND> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid, sized GUITHREADINFO.
    unsafe { GetGUIThreadInfo(thread, &mut info) }.ok()?;
    (!info.hwndFocus.is_invalid()).then_some(info.hwndFocus)
}

/// Classic Win32 edit (incl. WinForms) with `ES_PASSWORD`. The style bit means something
/// else for other classes, so the class name is checked first.
fn is_password_edit(window: HWND) -> bool {
    let class = class_name(window).to_ascii_uppercase();
    let is_edit = class == "EDIT" || class.starts_with("WINDOWSFORMS10.EDIT");
    // SAFETY: plain query on a possibly-stale handle; failure yields 0.
    is_edit && unsafe { GetWindowLongPtrW(window, GWL_STYLE) } & ES_PASSWORD as isize != 0
}
