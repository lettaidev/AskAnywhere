//! Registration with Windows: command hotkeys, the screen-area hotkey's precedence, startup
//! registration and pause. Every change is serialized by `changing`; registration itself
//! waits for the main thread, so no lock a hotkey press needs is held meanwhile.

use std::sync::atomic::Ordering;

use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use super::{CommandHotkey, HotkeyManager};

impl HotkeyManager {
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
        // A command hotkey wins over the screen hotkey (it may predate it): the screen one
        // gives the shortcut up and waits until that command hotkey goes.
        let screen = self.screen();
        if self.screen_slot.is_registered() && wanted.iter().any(|(s, _)| *s == screen) {
            unregister(screen);
            self.screen_slot.registered.store(false, Ordering::Release);
            self.screen_waiting.store(true, Ordering::Release);
            tracing::warn!("screen hotkey released: a command hotkey has it");
        }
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
        if !paused && self.screen_waiting.load(Ordering::Acquire) {
            self.register_screen_if_free(&register);
        }
    }

    /// Registers the screen hotkey unless it is already registered or the main or a command
    /// hotkey has it (they win; it then waits for that command hotkey to go).
    pub(super) fn register_screen_if_free(&self, register: impl Fn(Shortcut) -> bool) {
        let screen = self.screen();
        // Never hold `commands` while registering (registration waits for the main thread).
        let taken =
            screen == self.main() || self.commands.lock().iter().any(|c| c.shortcut == screen);
        self.screen_waiting.store(taken, Ordering::Release);
        if taken {
            tracing::warn!("screen hotkey not registered: another of our hotkeys has it");
        } else if !self.screen_slot.is_registered() {
            let registered = register(screen);
            if !registered {
                tracing::warn!("screen hotkey registration failed");
            }
            self.screen_slot
                .registered
                .store(registered, Ordering::Release);
        }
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
        self.main_slot
            .registered
            .store(registered, Ordering::Release);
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
        self.register_screen_if_free(|shortcut| shortcuts.register(shortcut).is_ok());
    }

    /// Pause/resume all hotkeys (tray toggle, Quit). Call it off the main thread: it takes
    /// `changing` (registration waits for the main thread), so a pause cannot interleave with
    /// `change` or `set_commands`.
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
            self.main_slot.registered.store(false, Ordering::Release);
            self.screen_slot.registered.store(false, Ordering::Release);
            for command in self.commands.lock().iter_mut() {
                command.registered = false;
            }
        } else {
            self.register_all(app);
        }
    }
}
