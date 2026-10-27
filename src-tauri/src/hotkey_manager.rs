//! Single owner of global hotkey registration: the main hotkey, the screen-area hotkey and
//! per-command hotkeys.
//!
//! - The screen-area hotkey follows the same session and busy rules; it gives way to the main
//!   and command hotkeys when they share a shortcut (shown inactive in Settings).
//! - Pressed-only: global-hotkey also emits Released, which must never act.
//! - A command hotkey acts like the main hotkey (same session and busy rules), then runs its
//!   command as soon as the selection is read; the blocklist applies as for any capture.
//! - Session rule: a press while the popup is open closes it, so the hotkey can never get
//!   stuck behind a popup that lost focus or a dead webview.
//! - Busy rule: presses while a capture or paste runs are ignored (both use the clipboard
//!   and keyboard). A run that is still "busy" after 5 s is treated as stuck and ignored.
//! - Pause flag: honored by every (re)registration, including a hotkey change.
//! - Hotkey change: the new hotkey is registered before the old one is released, so a
//!   hotkey owned by another app leaves the old one working.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutEvent, ShortcutState};

use askanywhere_core::session_state_table::SessionEvent;

use crate::screen_capture_flow::{self, Trigger};
use crate::session_store::SessionStore;
use crate::{capture_flow, popup_window};

/// Captures (≤ ~3.5 s) and pastes (≤ ~6.5 s incl. the 3 s restore ceiling) finish well
/// within this.
const STUCK_AFTER: Duration = Duration::from_secs(10);

/// Default main hotkey: Ctrl+Alt+Space (Ctrl+Shift+Space collides with Word/Excel/VS Code).
pub fn main_hotkey() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space)
}

/// Default screen-area hotkey: Ctrl+Alt+S ("S" for screen). On Polish and similar layouts
/// Ctrl+Alt is AltGr, so AltGr+S cannot type its letter while this is registered; those
/// users can pick another one in Settings.
pub fn screen_hotkey() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyS)
}

/// Identifies one capture or paste run, so a run that finishes after being declared stuck
/// cannot end (or disarm the key guard of) a newer run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkToken(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressAction {
    /// Open the popup and capture; the capture run holds the token.
    Open(WorkToken),
    Close,
    /// A capture or paste was stuck and has just been given up: hide the popup whatever
    /// its session state says, so it can never stay open for good.
    ForceClose,
    Ignore,
}

/// The two app-wide hotkeys: the main one (popup on the selection) and the screen-area one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HotkeySlot {
    Main,
    Screen,
}

/// One app-wide hotkey. Short locks only: the hotkey handler reads it on the main thread.
struct Slot {
    shortcut: Mutex<Shortcut>,
    /// Registered with Windows right now (false while paused or owned elsewhere).
    registered: AtomicBool,
}

impl Slot {
    fn new(shortcut: Shortcut) -> Self {
        Self {
            shortcut: Mutex::new(shortcut),
            registered: AtomicBool::new(false),
        }
    }

    fn get(&self) -> Shortcut {
        *self.shortcut.lock()
    }

    fn is_registered(&self) -> bool {
        self.registered.load(Ordering::Acquire)
    }
}

pub struct HotkeyManager {
    paused: AtomicBool,
    session: Mutex<Session>,
    main_slot: Slot,
    /// Never registered while it equals the main hotkey or a command hotkey (they win, so
    /// nothing set before the screen hotkey existed stops working).
    screen_slot: Slot,
    /// The screen hotkey was left out because the main or a command hotkey has it; it is
    /// registered once that command hotkey goes.
    screen_waiting: AtomicBool,
    /// Serializes hotkey changes (registration runs on the main thread, outside the slots).
    changing: Mutex<()>,
    /// Command hotkeys as settings want them, and whether each is registered.
    commands: Mutex<Vec<CommandHotkey>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CommandHotkey {
    shortcut: Shortcut,
    command: String,
    registered: bool,
}

impl Default for HotkeyManager {
    fn default() -> Self {
        Self {
            paused: AtomicBool::new(false),
            session: Mutex::default(),
            main_slot: Slot::new(main_hotkey()),
            screen_slot: Slot::new(screen_hotkey()),
            screen_waiting: AtomicBool::new(false),
            changing: Mutex::new(()),
            commands: Mutex::default(),
        }
    }
}

#[derive(Default)]
struct Session {
    popup_open: bool,
    /// The running capture or paste and when it started.
    busy: Option<(WorkToken, Instant)>,
    last_token: u64,
}

impl Session {
    fn claim(&mut self, now: Instant) -> WorkToken {
        self.last_token += 1;
        let token = WorkToken(self.last_token);
        self.busy = Some((token, now));
        token
    }
}

impl HotkeyManager {
    /// Decides what a main-hotkey press does. Opening also starts the capture run.
    pub fn on_press(&self) -> PressAction {
        self.press_at(Instant::now())
    }

    fn press_at(&self, now: Instant) -> PressAction {
        let mut session = self.session.lock();
        let mut was_stuck = false;
        if let Some((_, since)) = session.busy {
            if now.saturating_duration_since(since) < STUCK_AFTER {
                return PressAction::Ignore;
            }
            tracing::warn!("capture or paste still running after 10 s; hotkey accepted again");
            session.busy = None;
            was_stuck = true;
        }
        if session.popup_open {
            return if was_stuck {
                PressAction::ForceClose
            } else {
                PressAction::Close
            };
        }
        session.popup_open = true;
        PressAction::Open(session.claim(now))
    }

    /// Starts a paste run. `None` if a capture or paste is already running.
    pub fn begin_work(&self) -> Option<WorkToken> {
        let mut session = self.session.lock();
        if session.busy.is_some() {
            return None;
        }
        Some(session.claim(Instant::now()))
    }

    /// Whether `token`'s run is still the current one.
    pub fn is_current(&self, token: WorkToken) -> bool {
        self.session
            .lock()
            .busy
            .is_some_and(|(busy, _)| busy == token)
    }

    /// `token`'s run finished. A run that is no longer current changes nothing.
    pub fn end_work(&self, token: WorkToken) {
        let mut session = self.session.lock();
        if session.busy.is_some_and(|(busy, _)| busy == token) {
            session.busy = None;
        }
    }

    /// A capture or paste (clipboard restore included) is running and not yet stuck.
    pub fn is_busy(&self) -> bool {
        self.session
            .lock()
            .busy
            .is_some_and(|(_, since)| since.elapsed() < STUCK_AFTER)
    }

    /// The app opens the popup itself (a paste failed after the popup hid). False if a popup
    /// session is already open (the user opened a new one meanwhile).
    pub fn reopen(&self) -> bool {
        let mut session = self.session.lock();
        !std::mem::replace(&mut session.popup_open, true)
    }

    /// Called by every path that hides the popup.
    pub fn end_session(&self) {
        self.session.lock().popup_open = false;
    }

    fn slot(&self, slot: HotkeySlot) -> &Slot {
        match slot {
            HotkeySlot::Main => &self.main_slot,
            HotkeySlot::Screen => &self.screen_slot,
        }
    }

    /// The main hotkey now.
    pub fn main(&self) -> Shortcut {
        self.main_slot.get()
    }

    /// The screen-area hotkey now (it may be inactive, see `is_active`).
    pub fn screen(&self) -> Shortcut {
        self.screen_slot.get()
    }

    pub fn shortcut(&self, slot: HotkeySlot) -> Shortcut {
        self.slot(slot).get()
    }

    /// Whether the main hotkey works (registered; false while paused or owned elsewhere).
    pub fn is_registered(&self) -> bool {
        self.main_slot.is_registered()
    }

    /// Whether `slot`'s hotkey works right now.
    pub fn is_active(&self, slot: HotkeySlot) -> bool {
        self.slot(slot).is_registered()
    }

    /// Sets the main hotkey before the first registration (saved setting at startup).
    pub fn set_initial(&self, shortcut: Shortcut) {
        self.set_initial_slot(HotkeySlot::Main, shortcut);
    }

    /// Sets `slot`'s hotkey before the first registration.
    pub fn set_initial_slot(&self, slot: HotkeySlot, shortcut: Shortcut) {
        *self.slot(slot).shortcut.lock() = shortcut;
    }

    /// Makes `new` `slot`'s hotkey. While paused it is only remembered (registered on
    /// resume). Otherwise `register` must succeed before the old hotkey is released; false
    /// means `new` is owned by another app and the old hotkey stays. The caller has checked
    /// that `new` is not one of our other hotkeys.
    pub fn change(
        &self,
        slot: HotkeySlot,
        new: Shortcut,
        register: impl FnOnce(Shortcut) -> bool,
        unregister: impl FnOnce(Shortcut),
    ) -> bool {
        let _changing = self.changing.lock();
        let target = self.slot(slot);
        let old = target.get();
        if self.paused.load(Ordering::Acquire) {
            *target.shortcut.lock() = new;
            return true;
        }
        if old == new && target.is_registered() {
            return true;
        }
        if !register(new) {
            return false;
        }
        if old != new && target.is_registered() {
            unregister(old);
        }
        *target.shortcut.lock() = new;
        target.registered.store(true, Ordering::Release);
        true
    }

    /// Command of the registered command hotkey `shortcut`.
    pub fn command_for(&self, shortcut: &Shortcut) -> Option<String> {
        self.commands
            .lock()
            .iter()
            .find(|c| c.registered && c.shortcut == *shortcut)
            .map(|c| c.command.clone())
    }

    /// `shortcut` is one of the command hotkeys we hold.
    pub fn holds_command_hotkey(&self, shortcut: Shortcut) -> bool {
        self.commands
            .lock()
            .iter()
            .any(|c| c.registered && c.shortcut == shortcut)
    }

    /// Whether command `id`'s hotkey is registered.
    pub fn command_hotkey_active(&self, id: &str) -> bool {
        self.commands
            .lock()
            .iter()
            .any(|c| c.registered && c.command == id)
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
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
    let hotkeys = app.state::<HotkeyManager>();
    if event.state != ShortcutState::Pressed {
        return;
    }
    enum Pressed {
        Main,
        Screen,
        Command(String),
    }
    let pressed = if *shortcut == hotkeys.main() {
        Pressed::Main
    } else if hotkeys.is_active(HotkeySlot::Screen) && *shortcut == hotkeys.screen() {
        Pressed::Screen
    } else {
        match hotkeys.command_for(shortcut) {
            Some(command) => Pressed::Command(command),
            None => return,
        }
    };
    match hotkeys.on_press() {
        PressAction::Open(token) => match pressed {
            Pressed::Main => capture_flow::start(app, token, None),
            Pressed::Command(command) => capture_flow::start(app, token, Some(command)),
            Pressed::Screen => screen_capture_flow::start(app, token, Trigger::Hotkey),
        },
        PressAction::Close => {
            tracing::info!("hotkey pressed while popup open: closing");
            // Never stuck: without a session (e.g. a failed show) the popup just hides.
            match app.state::<SessionStore>().current_id() {
                Some(id) => {
                    popup_window::close_session(app, id, SessionEvent::Hotkey);
                }
                None => popup_window::hide(app),
            }
        }
        PressAction::ForceClose => {
            tracing::warn!("hotkey pressed after a stuck run: hiding popup");
            popup_window::hide(app);
        }
        PressAction::Ignore => tracing::info!("hotkey ignored: capture or paste running"),
    }
}

#[path = "hotkey_registration.rs"]
mod registration;

#[cfg(test)]
#[path = "hotkey_manager_tests.rs"]
mod tests;
