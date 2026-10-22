//! Keeps the user's typing out of the target app while a capture runs.
//!
//! Between the hotkey and the popup taking focus, the target app keeps keyboard focus (it
//! must, to receive our Ctrl+C). A low-level keyboard hook swallows the user's physical key
//! presses in that window, so a quick "1" never replaces the selection. Modifiers and
//! injected keys (our own Ctrl+C) pass through. The guard disarms itself after
//! [`MAX_ARMED`] even if `disarm` never comes, so the keyboard can never stay blocked.
//!
//! `arm`/`disarm` must run on the main thread: the hook is called on the thread that
//! installed it, through that thread's message loop.

use std::cell::Cell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};

/// Longer than the slowest capture (~3.5 s), short enough that a missed `disarm` cannot
/// lock the keyboard for long.
const MAX_ARMED: Duration = Duration::from_secs(5);

thread_local! {
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    static ARMED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    static SWALLOWED: Cell<u32> = const { Cell::new(0) };
    /// Keys whose press was swallowed, so their release is swallowed too.
    static HELD: Cell<[u64; 4]> = const { Cell::new([0; 4]) };
}

/// Starts swallowing physical key presses. Returns false if the hook could not be set.
pub fn arm() -> bool {
    ARMED_AT.set(Some(Instant::now()));
    SWALLOWED.set(0);
    HELD.set([0; 4]);
    if HOOK.get().is_some() {
        return true;
    }
    // SAFETY: the hook procedure is a plain function in this module; the module handle of
    // the running exe stays valid for the process lifetime.
    let hook = unsafe {
        GetModuleHandleW(None).and_then(|module| {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(module.into()), 0)
        })
    };
    match hook {
        Ok(hook) => {
            HOOK.set(Some(hook));
            true
        }
        Err(e) => {
            tracing::warn!(error = %e, "capture key guard not installed");
            false
        }
    }
}

/// Stops the guard. Returns how many key presses were swallowed.
pub fn disarm() -> u32 {
    if let Some(hook) = HOOK.take() {
        // SAFETY: `hook` was returned by SetWindowsHookExW on this thread.
        if let Err(e) = unsafe { UnhookWindowsHookEx(hook) } {
            tracing::warn!(error = %e, "capture key guard not removed");
        }
    }
    ARMED_AT.set(None);
    SWALLOWED.take()
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let swallow = crate::ffi_guard!(false, {
        // SAFETY: for HC_ACTION, lparam points to a KBDLLHOOKSTRUCT valid during this call.
        code == HC_ACTION as i32
            && should_swallow(wparam.0 as u32, unsafe {
                &*(lparam.0 as *const KBDLLHOOKSTRUCT)
            })
    });
    if swallow {
        LRESULT(1)
    } else {
        // SAFETY: forwards the unchanged hook arguments.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
}

fn should_swallow(message: u32, event: &KBDLLHOOKSTRUCT) -> bool {
    let armed = ARMED_AT.get().is_some_and(|at| at.elapsed() < MAX_ARMED);
    if !armed || event.flags.0 & LLKHF_INJECTED.0 != 0 || is_modifier(event.vkCode) {
        return false;
    }
    let vk = (event.vkCode & 0xFF) as usize;
    let (word, bit) = (vk / 64, 1u64 << (vk % 64));
    let mut held = HELD.get();
    let swallow = if message == WM_KEYDOWN || message == WM_SYSKEYDOWN {
        held[word] |= bit;
        SWALLOWED.set(SWALLOWED.get().saturating_add(1));
        true
    } else {
        let was_held = held[word] & bit != 0;
        held[word] &= !bit;
        was_held
    };
    HELD.set(held);
    swallow
}

/// Shift, Ctrl, Alt (generic + left/right) and Win.
fn is_modifier(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::UI::WindowsAndMessaging::{
        KBDLLHOOKSTRUCT, KBDLLHOOKSTRUCT_FLAGS, LLKHF_INJECTED, WM_KEYDOWN, WM_KEYUP,
    };

    use super::{ARMED_AT, SWALLOWED, should_swallow};

    fn key(vk: u32, injected: bool) -> KBDLLHOOKSTRUCT {
        KBDLLHOOKSTRUCT {
            vkCode: vk,
            flags: if injected {
                LLKHF_INJECTED
            } else {
                KBDLLHOOKSTRUCT_FLAGS(0)
            },
            ..Default::default()
        }
    }

    // Exercises the decision logic only; no hook is installed (tests run without a message
    // loop, where a real low-level hook would stall the system's keyboard input).
    #[test]
    fn swallows_typed_keys_but_not_modifiers_or_injected_keys() {
        ARMED_AT.set(Some(Instant::now()));
        SWALLOWED.set(0);
        let one = 0x31;
        assert!(should_swallow(WM_KEYDOWN, &key(one, false)));
        assert!(
            should_swallow(WM_KEYUP, &key(one, false)),
            "release of a swallowed key"
        );
        assert!(
            !should_swallow(WM_KEYUP, &key(0x32, false)),
            "release of a key pressed earlier"
        );
        assert!(!should_swallow(WM_KEYDOWN, &key(0xA2, false)), "left Ctrl");
        assert!(
            !should_swallow(WM_KEYDOWN, &key(b'C'.into(), true)),
            "our own Ctrl+C"
        );
        assert_eq!(SWALLOWED.get(), 1);

        ARMED_AT.set(Some(Instant::now() - Duration::from_secs(6)));
        assert!(
            !should_swallow(WM_KEYDOWN, &key(one, false)),
            "self-disarmed"
        );
        ARMED_AT.set(None);
        assert!(!should_swallow(WM_KEYDOWN, &key(one, false)), "not armed");
    }
}
