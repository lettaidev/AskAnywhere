//! The Windows display language, for text drawn outside the webviews (tray menu).

use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// Primary language id of Vietnamese (`LANG_VIETNAMESE`).
const LANG_VIETNAMESE: u16 = 0x2a;

/// Whether Windows shows its interface in Vietnamese.
pub fn is_vietnamese() -> bool {
    // SAFETY: no arguments, no failure mode.
    let language = unsafe { GetUserDefaultUILanguage() };
    language & 0x3ff == LANG_VIETNAMESE
}
