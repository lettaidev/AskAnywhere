//! Single owner of global hotkey registration: the main hotkey and per-command hotkeys.
//!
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
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};

use askanywhere_core::session_state_table::SessionEvent;

use crate::session_store::SessionStore;
use crate::{capture_flow, popup_window};

/// Captures (≤ ~3.5 s) and pastes (≤ ~6.5 s incl. the 3 s restore ceiling) finish well
/// within this.
const STUCK_AFTER: Duration = Duration::from_secs(10);

/// Default main hotkey: Ctrl+Alt+Space (Ctrl+Shift+Space collides with Word/Excel/VS Code).
pub fn main_hotkey() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space)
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

pub struct HotkeyManager {
    paused: AtomicBool,
    session: Mutex<Session>,
    /// The main hotkey. Short locks only: the hotkey handler reads it on the main thread.
    main: Mutex<Shortcut>,
    /// Whether the main hotkey is registered with Windows right now.
    registered: AtomicBool,
    /// Serializes hotkey changes (registration runs on the main thread, outside `main`).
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
            main: Mutex::new(main_hotkey()),
            registered: AtomicBool::new(false),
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

    /// The main hotkey now.
    pub fn main(&self) -> Shortcut {
        *self.main.lock()
    }

    /// Whether the main hotkey works (registered; false while paused or owned elsewhere).
    pub fn is_registered(&self) -> bool {
        self.registered.load(Ordering::Acquire)
    }

    /// Sets the main hotkey before the first registration (saved setting at startup).
    pub fn set_initial(&self, shortcut: Shortcut) {
        *self.main.lock() = shortcut;
    }

    /// Makes `new` the main hotkey. While paused it is only remembered (registered on
    /// resume). Otherwise `register` must succeed before the old hotkey is released; false
    /// means `new` is owned by another app and the old hotkey stays.
    pub fn change_main(
        &self,
        new: Shortcut,
        register: impl FnOnce(Shortcut) -> bool,
        unregister: impl FnOnce(Shortcut),
    ) -> bool {
        let _changing = self.changing.lock();
        let old = self.main();
        if self.paused.load(Ordering::Acquire) {
            *self.main.lock() = new;
            return true;
        }
        if old == new && self.is_registered() {
            return true;
        }
        if !register(new) {
            return false;
        }
        if old != new && self.is_registered() {
            unregister(old);
        }
        *self.main.lock() = new;
        self.registered.store(true, Ordering::Release);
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

    /// Makes `wanted` (hotkey, command id) the command hotkeys: new ones are registered,
    /// dropped ones released, unchanged ones kept as they are. While paused they are only
    /// remembered (registered on resume). A hotkey equal to the main one is never registered.
    /// `wanted` is read while changes are serialized, so of two changes racing, the later
    /// saved list is the one that ends up registered.
    pub fn set_commands(
        &self,
        wanted: impl FnOnce() -> Vec<(Shortcut, String)>,
        register: impl Fn(Shortcut) -> bool,
        unregister: impl Fn(Shortcut),
    ) {
        let _changing = self.changing.lock();
        let wanted = wanted();
        let paused = self.paused.load(Ordering::Acquire);
        let main = self.main();
        let old = std::mem::take(&mut *self.commands.lock());
        for gone in old.iter().filter(|c| c.registered) {
            if !wanted
                .iter()
                .any(|(shortcut, _)| *shortcut == gone.shortcut)
            {
                unregister(gone.shortcut);
            }
        }
        let next = wanted
            .into_iter()
            .map(|(shortcut, command)| {
                let held = old.iter().any(|c| c.registered && c.shortcut == shortcut);
                let registered = !paused && shortcut != main && (held || register(shortcut));
                if !paused && !registered {
                    tracing::warn!("command hotkey not registered");
                }
                CommandHotkey {
                    shortcut,
                    command,
                    registered,
                }
            })
            .collect();
        *self.commands.lock() = next;
    }

    /// Registers all hotkeys unless paused. Failure (hotkey owned by another app) is logged,
    /// not fatal: the app keeps running and settings show it.
    pub fn register_all<R: Runtime>(&self, app: &AppHandle<R>) {
        if self.paused.load(Ordering::Acquire) {
            return;
        }
        let shortcuts = app.global_shortcut();
        let registered = match shortcuts.register(self.main()) {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(error = %e, "main hotkey registration failed");
                false
            }
        };
        self.registered.store(registered, Ordering::Release);
        // Registration waits for the main thread: never hold `commands` meanwhile, or a
        // command-hotkey press handled there (`command_for`) would deadlock.
        let main = self.main();
        let pending: Vec<Shortcut> = self
            .commands
            .lock()
            .iter()
            .filter(|c| !c.registered && c.shortcut != main)
            .map(|c| c.shortcut)
            .collect();
        let done: Vec<Shortcut> = pending
            .into_iter()
            .filter(|&shortcut| shortcuts.register(shortcut).is_ok())
            .collect();
        for command in self.commands.lock().iter_mut() {
            command.registered |= done.contains(&command.shortcut);
        }
    }

    /// Pause/resume all hotkeys (tray toggle, Quit). Call it off the main thread: it takes
    /// `changing` (registration waits for the main thread), so a pause cannot interleave with
    /// `change_main` or `set_commands`.
    pub fn set_paused<R: Runtime>(&self, app: &AppHandle<R>, paused: bool) {
        let _changing = self.changing.lock();
        self.apply_pause(app, paused);
    }

    /// Flips pause (tray), reading and changing it under one lock so two quick clicks
    /// always end where the user expects. Returns whether hotkeys are now paused.
    pub fn toggle_paused<R: Runtime>(&self, app: &AppHandle<R>) -> bool {
        let _changing = self.changing.lock();
        let paused = !self.is_paused();
        self.apply_pause(app, paused);
        paused
    }

    /// Caller holds `changing`.
    fn apply_pause<R: Runtime>(&self, app: &AppHandle<R>, paused: bool) {
        self.paused.store(paused, Ordering::Release);
        if paused {
            if let Err(e) = app.global_shortcut().unregister_all() {
                tracing::warn!(error = %e, "hotkey unregister failed");
            }
            self.registered.store(false, Ordering::Release);
            for command in self.commands.lock().iter_mut() {
                command.registered = false;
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
    let hotkeys = app.state::<HotkeyManager>();
    if event.state != ShortcutState::Pressed {
        return;
    }
    let command = if *shortcut == hotkeys.main() {
        None
    } else {
        match hotkeys.command_for(shortcut) {
            Some(command) => Some(command),
            None => return,
        }
    };
    match hotkeys.on_press() {
        PressAction::Open(token) => capture_flow::start(app, token, command),
        PressAction::Close => {
            tracing::info!("hotkey pressed while popup open: closing");
            // Never stuck: without a session (e.g. a failed show) the popup just hides.
            match app.state::<SessionStore>().current_id() {
                Some(id) => popup_window::close_session(app, id, SessionEvent::Hotkey),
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

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    use super::{HotkeyManager, PressAction, main_hotkey};

    fn open(action: PressAction) -> super::WorkToken {
        match action {
            PressAction::Open(token) => token,
            other => panic!("expected Open, got {other:?}"),
        }
    }

    #[test]
    fn busy_while_a_capture_or_paste_runs() {
        let manager = HotkeyManager::default();
        assert!(!manager.is_busy());
        let capture = open(manager.on_press());
        assert!(manager.is_busy());
        manager.end_work(capture);
        assert!(!manager.is_busy());
        let paste = manager.begin_work().unwrap();
        assert!(manager.is_busy());
        manager.end_work(paste);
        assert!(!manager.is_busy());
    }

    #[test]
    fn press_toggles_and_never_gets_stuck() {
        let manager = HotkeyManager::default();
        let capture = open(manager.on_press());
        manager.end_work(capture);
        // Popup open (even if it lost focus or its webview died): the next press closes it.
        assert_eq!(manager.on_press(), PressAction::Close);
        assert_eq!(manager.on_press(), PressAction::Close);
        manager.end_session();
        open(manager.on_press());
    }

    #[test]
    fn presses_during_capture_or_paste_are_ignored_until_done_or_stuck() {
        let manager = HotkeyManager::default();
        let start = Instant::now();
        let capture = open(manager.press_at(start));
        assert_eq!(manager.press_at(start), PressAction::Ignore);
        assert!(manager.begin_work().is_none(), "no paste while capturing");
        manager.end_work(capture);

        let paste = manager.begin_work().expect("paste starts");
        manager.end_session();
        assert_eq!(manager.press_at(Instant::now()), PressAction::Ignore);
        let later = Instant::now() + Duration::from_secs(11);
        let next = open(manager.press_at(later));

        // The stuck paste finishing late must not end the newer capture.
        assert!(!manager.is_current(paste));
        manager.end_work(paste);
        assert!(manager.is_current(next));
    }

    #[test]
    fn stuck_capture_with_open_popup_forces_close() {
        let manager = HotkeyManager::default();
        let start = Instant::now();
        let _stuck = open(manager.press_at(start));
        let later = start + Duration::from_secs(11);
        assert_eq!(manager.press_at(later), PressAction::ForceClose);
        // Afterwards the hotkey works normally again.
        manager.end_session();
        open(manager.press_at(later));
    }

    #[test]
    fn hotkey_change_keeps_the_old_one_until_the_new_one_registers() {
        use std::cell::RefCell;
        let manager = HotkeyManager::default();
        manager.registered.store(true, Ordering::Release);
        let (old, new) = (
            main_hotkey(),
            crate::hotkey_text::parse("Ctrl+Alt+K").unwrap(),
        );
        let released = RefCell::new(Vec::new());

        // Owned by another app: nothing changes, the old hotkey is not released.
        assert!(!manager.change_main(new, |_| false, |s| released.borrow_mut().push(s)));
        assert_eq!(manager.main(), old);
        assert!(released.borrow().is_empty());

        assert!(manager.change_main(new, |_| true, |s| released.borrow_mut().push(s)));
        assert_eq!(manager.main(), new);
        assert_eq!(*released.borrow(), [old]);
    }

    #[test]
    fn hotkey_change_while_paused_is_only_remembered() {
        let manager = HotkeyManager::default();
        manager.paused.store(true, Ordering::Release);
        let new = crate::hotkey_text::parse("Ctrl+Alt+K").unwrap();
        let registered = manager.change_main(
            new,
            |_| panic!("registered while paused"),
            |_| panic!("released while paused"),
        );
        assert!(registered);
        assert_eq!(manager.main(), new);
        assert!(manager.paused.load(Ordering::Acquire), "still paused");
        assert!(!manager.is_registered());
    }

    #[test]
    fn command_hotkeys_register_new_release_dropped_and_keep_the_rest() {
        use std::cell::RefCell;
        let manager = HotkeyManager::default();
        let key = |text| crate::hotkey_text::parse(text).unwrap();
        let (t, h, j) = (key("Ctrl+Alt+T"), key("Ctrl+Alt+H"), key("Ctrl+Alt+J"));
        let registered = RefCell::new(Vec::new());
        let released = RefCell::new(Vec::new());
        let register = |s| {
            registered.borrow_mut().push(s);
            s != j // Ctrl+Alt+J is owned by another app.
        };
        let release = |s| released.borrow_mut().push(s);

        let wanted = || vec![(t, "translate".into()), (j, "explain".into())];
        manager.set_commands(wanted, register, release);
        assert_eq!(manager.command_for(&t).as_deref(), Some("translate"));
        assert_eq!(manager.command_for(&j), None);
        assert!(!manager.command_hotkey_active("explain"));

        registered.borrow_mut().clear();
        let wanted = || vec![(t, "translate".into()), (h, "summarize".into())];
        manager.set_commands(wanted, register, release);
        // Ctrl+Alt+T is kept (not registered twice); nothing held was dropped.
        assert_eq!(*registered.borrow(), [h]);
        assert!(released.borrow().is_empty());

        manager.set_commands(|| vec![(h, "summarize".into())], register, release);
        assert_eq!(*released.borrow(), [t]);
        assert_eq!(manager.command_for(&t), None);
        // The main hotkey is never taken by a command.
        manager.set_commands(|| vec![(main_hotkey(), "x".into())], |_| true, |_| {});
        assert_eq!(manager.command_for(&main_hotkey()), None);
    }

    #[test]
    fn command_hotkeys_set_while_paused_are_only_remembered() {
        let manager = HotkeyManager::default();
        manager.paused.store(true, Ordering::Release);
        let t = crate::hotkey_text::parse("Ctrl+Alt+T").unwrap();
        manager.set_commands(
            || vec![(t, "translate".into())],
            |_| panic!("registered while paused"),
            |_| panic!("released while paused"),
        );
        assert_eq!(manager.command_for(&t), None);
        assert!(manager.is_paused());
    }

    #[test]
    fn reopen_only_when_closed() {
        let manager = HotkeyManager::default();
        assert!(manager.reopen());
        assert!(!manager.reopen());
        assert_eq!(manager.on_press(), PressAction::Close);
    }
}
