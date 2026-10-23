//! Apps with a window on screen, for the settings window's app picker (per-app rules,
//! blocklist). Only exe and friendly names are reported, never window titles.

use std::collections::HashSet;

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW,
    IsWindowVisible, WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

use crate::windows::target_window_info::{class_name, store_app_pid, window_thread_process};
use crate::windows::{app_display_name, process_info};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningApp {
    /// e.g. `Zalo.exe`.
    pub exe_name: String,
    /// e.g. `Zalo` (see `app_display_name`).
    pub app_name: String,
}

/// Apps with a visible top-level window (one entry per exe, ours excluded), sorted by name.
pub fn running_apps() -> Vec<RunningApp> {
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: `collect` matches WNDENUMPROC; the pointer in LPARAM outlives the call, which
    // runs the callback synchronously on this thread.
    let _ = unsafe {
        EnumWindows(
            Some(collect),
            LPARAM(std::ptr::from_mut(&mut windows) as isize),
        )
    };
    let own = std::process::id();
    let mut pids = Vec::new();
    for window in windows {
        let Some((_, pid)) = window_thread_process(window) else {
            continue;
        };
        let pid = if class_name(window) == "ApplicationFrameWindow" {
            store_app_pid(window).unwrap_or(pid)
        } else {
            pid
        };
        if pid != own && !pids.contains(&pid) {
            pids.push(pid);
        }
    }
    let mut seen = HashSet::new();
    let mut apps: Vec<RunningApp> = pids
        .into_iter()
        .filter_map(|pid| process_info::open(pid)?.exe_path())
        .filter_map(|path| {
            let exe_name = process_info::exe_file_name(&path);
            seen.insert(exe_name.to_ascii_lowercase())
                .then(|| RunningApp {
                    app_name: app_display_name::friendly_name(&path),
                    exe_name,
                })
        })
        .collect();
    apps.sort_by_key(|app| app.app_name.to_lowercase());
    apps
}

/// Keeps visible, unowned, non-tool windows that have a title (its text is not read).
unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
    crate::ffi_guard!(BOOL(1), {
        // SAFETY: plain queries on a window handle Windows just passed in.
        let listed = unsafe {
            IsWindowVisible(window).as_bool()
                && GetWindow(window, GW_OWNER).is_err()
                && GetWindowLongPtrW(window, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize == 0
                && GetWindowTextLengthW(window) > 0
        };
        if listed {
            // SAFETY: `list` is the `Vec<HWND>` passed by `running_apps`, alive for the call.
            unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
        }
        BOOL(1)
    })
}

#[cfg(test)]
mod tests {
    use super::running_apps;

    #[test]
    fn listing_has_unique_named_entries() {
        let apps = running_apps();
        let mut names: Vec<String> = apps.iter().map(|a| a.exe_name.to_lowercase()).collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
        assert!(
            apps.iter()
                .all(|a| a.exe_name.to_lowercase().ends_with(".exe"))
        );
    }
}
