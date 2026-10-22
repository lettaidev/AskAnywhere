//! Keyboard injection for capture and paste.
//!
//! Each action goes out as one `SendInput` array, so the user's own key presses cannot
//! interleave with it. Before injecting, callers wait for the user's physical keys to be
//! released (a held Alt would turn Ctrl+C into Ctrl+Alt+C).

use std::time::Duration;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput,
    VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RCONTROL, VK_RIGHT, VK_RMENU,
    VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_UP,
};

use super::wait_until;

/// Unassigned key injected between a modifier's press and release, so releasing a lone
/// Alt or Win does not open the menu bar, Office KeyTips or the Start menu.
const VK_MASK: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
const MODIFIERS: [VIRTUAL_KEY; 5] = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN];

pub fn letter(ch: u8) -> VIRTUAL_KEY {
    VIRTUAL_KEY(u16::from(ch.to_ascii_uppercase()))
}

/// Physical (async) state of `vk`.
pub fn is_down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: plain query; the high bit (sign) means "currently down".
    let state = unsafe { GetAsyncKeyState(i32::from(vk.0)) };
    state < 0
}

/// Waits until Ctrl, Alt, Shift and Win are all up. Returns false on timeout.
pub fn wait_modifiers_released(timeout: Duration) -> bool {
    wait_until(timeout, || !MODIFIERS.into_iter().any(is_down))
}

/// Waits until no keyboard key is held (mouse buttons are ignored). False on timeout.
pub fn wait_all_keys_up(timeout: Duration) -> bool {
    wait_until(timeout, || {
        (0x07u16..=0xFE).all(|vk| !is_down(VIRTUAL_KEY(vk)))
    })
}

/// Injects key-ups for modifiers the user still holds; Alt/Win releases are masked.
pub fn release_held_modifiers() -> bool {
    let mut inputs = Vec::new();
    for vk in [VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT] {
        if is_down(vk) {
            inputs.push(key(vk, true));
        }
    }
    for vk in [VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN] {
        if is_down(vk) {
            inputs.extend([key(VK_MASK, false), key(VK_MASK, true), key(vk, true)]);
        }
    }
    inputs.is_empty() || send(&inputs)
}

/// Press `modifiers` in order, tap `key`, release `modifiers` in reverse order.
pub fn chord(modifiers: &[VIRTUAL_KEY], vk: VIRTUAL_KEY) -> Vec<INPUT> {
    let mut inputs: Vec<INPUT> = modifiers.iter().map(|&m| key(m, false)).collect();
    inputs.extend([key(vk, false), key(vk, true)]);
    inputs.extend(modifiers.iter().rev().map(|&m| key(m, true)));
    inputs
}

/// Sends `inputs` as one uninterruptible batch. True if every event was inserted
/// (Windows blocks input into higher-integrity windows without an error code).
pub fn send(inputs: &[INPUT]) -> bool {
    // SAFETY: `inputs` is a valid slice of fully initialised INPUT structs.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    // Apps that read scan codes (games, some Electron shortcuts) need a real one.
    // SAFETY: plain table lookup.
    let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Keys whose scan code needs the E0 prefix; without it arrows act like numpad keys.
fn is_extended(vk: VIRTUAL_KEY) -> bool {
    matches!(
        vk,
        VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_INSERT
            | VK_DELETE
            | VK_RCONTROL
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    )
}
