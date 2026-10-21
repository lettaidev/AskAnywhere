//! Single owner of global hotkey registration (main hotkey now, per-command hotkeys later).
//!
//! - Pressed-only: global-hotkey also emits Released, which must never act.
//! - Session rule: a press while the popup is open closes it, so the hotkey can never get
//!   stuck behind a popup that lost focus or a dead webview. (Presses while a capture or
//!   paste is running will be ignored once those exist.)
//! - Pause flag: honored by every (re)registration.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};

use crate::popup_window;

/// Default main hotkey: Ctrl+Alt+Space (Ctrl+Shift+Space collides with Word/Excel/VS Code).
pub fn main_hotkey() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressAction {
    Open,
    Close,
}

#[derive(Default)]
pub struct HotkeyManager {
    paused: AtomicBool,
    popup_open: AtomicBool,
}

impl HotkeyManager {
    /// Decides what a main-hotkey press does and claims the session when opening.
    pub fn on_press(&self) -> PressAction {
        match self
            .popup_open
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => PressAction::Open,
            Err(_) => PressAction::Close,
        }
    }

    /// Called by every path that hides the popup.
    pub fn end_session(&self) {
        self.popup_open.store(false, Ordering::Release);
    }

    /// Registers all hotkeys unless paused. Failure (hotkey owned by another app) is logged,
    /// not fatal: the app keeps running and settings will surface it later.
    pub fn register_all<R: Runtime>(&self, app: &AppHandle<R>) {
        if self.paused.load(Ordering::Acquire) {
            return;
        }
        if let Err(e) = app.global_shortcut().register(main_hotkey()) {
            tracing::warn!(error = %e, "main hotkey registration failed");
        }
    }

    /// Pause/resume all hotkeys (tray toggle in a later phase).
    #[expect(dead_code, reason = "called by the tray pause toggle, not built yet")]
    pub fn set_paused<R: Runtime>(&self, app: &AppHandle<R>, paused: bool) {
        self.paused.store(paused, Ordering::Release);
        if paused {
            if let Err(e) = app.global_shortcut().unregister_all() {
                tracing::warn!(error = %e, "hotkey unregister failed");
            }
        } else {
            self.register_all(app);
        }
    }
}

/// Pressed events arrive inside global-hotkey's window procedure on the main thread
/// (Released may come from a helper thread and is dropped first), hence `ffi_guard!`.
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            askanywhere_platform::ffi_guard!((), { on_shortcut(app, shortcut, event) })
        })
        .build()
}

fn on_shortcut<R: Runtime>(app: &AppHandle<R>, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state != ShortcutState::Pressed || *shortcut != main_hotkey() {
        return;
    }
    match app.state::<HotkeyManager>().on_press() {
        PressAction::Open => popup_window::show(app),
        PressAction::Close => {
            tracing::info!("hotkey pressed while popup open: closing");
            popup_window::hide(app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{HotkeyManager, PressAction};

    #[test]
    fn press_toggles_and_never_gets_stuck() {
        let manager = HotkeyManager::default();
        assert_eq!(manager.on_press(), PressAction::Open);
        // Popup open (even if it lost focus or its webview died): the next press closes it.
        assert_eq!(manager.on_press(), PressAction::Close);
        assert_eq!(manager.on_press(), PressAction::Close);
        manager.end_session();
        assert_eq!(manager.on_press(), PressAction::Open);
    }
}
