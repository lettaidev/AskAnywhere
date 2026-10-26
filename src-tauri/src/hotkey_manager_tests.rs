use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::{HotkeyManager, HotkeySlot, PressAction, main_hotkey, screen_hotkey};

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
    manager.main_slot.registered.store(true, Ordering::Release);
    let (old, new) = (
        main_hotkey(),
        crate::hotkey_text::parse("Ctrl+Alt+K").unwrap(),
    );
    let released = RefCell::new(Vec::new());

    // Owned by another app: nothing changes, the old hotkey is not released.
    assert!(!manager.change(
        HotkeySlot::Main,
        new,
        |_| false,
        |s| released.borrow_mut().push(s)
    ));
    assert_eq!(manager.main(), old);
    assert!(released.borrow().is_empty());

    assert!(manager.change(
        HotkeySlot::Main,
        new,
        |_| true,
        |s| released.borrow_mut().push(s)
    ));
    assert_eq!(manager.main(), new);
    assert_eq!(*released.borrow(), [old]);
}

#[test]
fn hotkey_change_while_paused_is_only_remembered() {
    let manager = HotkeyManager::default();
    manager.paused.store(true, Ordering::Release);
    let new = crate::hotkey_text::parse("Ctrl+Alt+K").unwrap();
    let registered = manager.change(
        HotkeySlot::Main,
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

#[test]
fn screen_hotkey_change_keeps_the_old_one_until_the_new_one_registers() {
    use std::cell::RefCell;
    let manager = HotkeyManager::default();
    manager
        .screen_slot
        .registered
        .store(true, Ordering::Release);
    let new = crate::hotkey_text::parse("Ctrl+Alt+Shift+K").unwrap();
    let released = RefCell::new(Vec::new());
    let release = |s| released.borrow_mut().push(s);

    assert!(!manager.change(HotkeySlot::Screen, new, |_| false, release));
    assert_eq!(manager.screen(), screen_hotkey());
    assert!(released.borrow().is_empty());

    assert!(manager.change(HotkeySlot::Screen, new, |_| true, release));
    assert_eq!(manager.screen(), new);
    assert_eq!(*released.borrow(), [screen_hotkey()]);
    assert_eq!(
        manager.main(),
        main_hotkey(),
        "the main hotkey is untouched"
    );
}

#[test]
fn a_command_hotkey_wins_over_the_screen_hotkey_until_it_goes() {
    use std::cell::RefCell;
    let manager = HotkeyManager::default();
    manager
        .screen_slot
        .registered
        .store(true, Ordering::Release);
    let screen = screen_hotkey();
    let registered = RefCell::new(Vec::new());
    let released = RefCell::new(Vec::new());
    let register = |s| {
        registered.borrow_mut().push(s);
        true
    };
    let release = |s| released.borrow_mut().push(s);

    // A command hotkey with the same keys (it may predate the screen hotkey) takes them.
    manager.set_commands(|| vec![(screen, "explain".into())], register, release);
    assert_eq!(*released.borrow(), [screen]);
    assert!(!manager.is_active(HotkeySlot::Screen));
    assert_eq!(manager.command_for(&screen).as_deref(), Some("explain"));

    // That command hotkey goes: the screen hotkey gets its keys back.
    manager.set_commands(Vec::new, register, release);
    assert!(manager.is_active(HotkeySlot::Screen));
    assert_eq!(registered.borrow().last(), Some(&screen));
}

#[test]
fn pause_turns_the_screen_hotkey_off_and_changes_are_only_remembered() {
    let manager = HotkeyManager::default();
    manager.paused.store(true, Ordering::Release);
    let new = crate::hotkey_text::parse("Ctrl+Alt+Shift+K").unwrap();
    let changed = manager.change(
        HotkeySlot::Screen,
        new,
        |_| panic!("registered while paused"),
        |_| panic!("released while paused"),
    );
    assert!(changed);
    assert_eq!(manager.screen(), new);
    assert!(!manager.is_active(HotkeySlot::Screen));
}

#[test]
fn screen_hotkey_equal_to_the_main_one_waits_until_the_main_one_moves() {
    use std::cell::RefCell;
    let manager = HotkeyManager::default();
    manager.set_initial_slot(HotkeySlot::Screen, main_hotkey());
    let registered = RefCell::new(Vec::new());
    let register = |s| {
        registered.borrow_mut().push(s);
        true
    };
    manager.register_screen_if_free(register);
    assert!(!manager.is_active(HotkeySlot::Screen));
    assert!(registered.borrow().is_empty());

    // The main hotkey moves (e.g. an import); the next sync gives the screen hotkey its keys.
    manager.set_initial(crate::hotkey_text::parse("Ctrl+Alt+K").unwrap());
    manager.set_commands(Vec::new, register, |_| {});
    assert!(manager.is_active(HotkeySlot::Screen));
    assert_eq!(*registered.borrow(), [main_hotkey()]);
}
