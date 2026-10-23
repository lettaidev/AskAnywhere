//! Friendly app names ("Microsoft Word", "Visual Studio Code") from the executable's version
//! info (`FileDescription`), cached per exe path. Window titles are never used: they can
//! hold document names, chat partners or URLs.

use std::collections::HashMap;
use std::sync::LazyLock;

use parking_lot::Mutex;
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::core::{HSTRING, PCWSTR, Param, w};

use crate::windows::process_info::exe_file_name;

/// Longer descriptions are not names; the exe name is used instead.
const MAX_NAME_CHARS: usize = 60;
/// The cache starts over when it holds this many paths.
const MAX_CACHED: usize = 256;
/// Version-info blocks larger than this are not read.
const MAX_VERSION_INFO_BYTES: u32 = 1 << 20;
/// US English, Unicode / Western code pages: tried when the file lists no translation.
const FALLBACK_TRANSLATIONS: [(u16, u16); 2] = [(0x0409, 0x04B0), (0x0409, 0x04E4)];

static CACHE: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);

/// Friendly name for the executable at `exe_path`; the exe name without `.exe` when it has
/// no usable description. Empty for an empty path.
pub fn friendly_name(exe_path: &str) -> String {
    if exe_path.is_empty() {
        return String::new();
    }
    if let Some(name) = CACHE.lock().get(exe_path) {
        return name.clone();
    }
    let name = file_description(exe_path)
        .filter(|d| d.chars().count() <= MAX_NAME_CHARS)
        .unwrap_or_else(|| exe_stem(&exe_file_name(exe_path)));
    let mut cache = CACHE.lock();
    if cache.len() >= MAX_CACHED {
        cache.clear();
    }
    cache.insert(exe_path.to_owned(), name.clone());
    name
}

/// `Zalo.exe` → `Zalo`.
pub fn exe_stem(exe_name: &str) -> String {
    let cut = exe_name.len().checked_sub(4).filter(|&dot| {
        exe_name.is_char_boundary(dot) && exe_name[dot..].eq_ignore_ascii_case(".exe")
    });
    cut.map_or(exe_name, |dot| &exe_name[..dot]).to_owned()
}

fn file_description(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    // SAFETY: plain query; returns 0 on failure.
    let size = unsafe { GetFileVersionInfoSizeW(&path, None) };
    if size == 0 || size > MAX_VERSION_INFO_BYTES {
        return None;
    }
    // u16 storage: the block holds UTF-16 strings, so values are 2-byte aligned.
    let mut block = vec![0u16; (size as usize).div_ceil(2)];
    // SAFETY: `block` holds at least `size` bytes, the length the call is told.
    unsafe { GetFileVersionInfoW(&path, None, size, block.as_mut_ptr().cast()) }.ok()?;
    // (language, code page) pairs the file lists, then the usual ones.
    let mut translations: Vec<(u16, u16)> =
        query(&mut block, w!("\\VarFileInfo\\Translation"), true)
            .unwrap_or_default()
            .chunks_exact(2)
            .map(|pair| (pair[0], pair[1]))
            .collect();
    translations.extend(FALLBACK_TRANSLATIONS);
    translations.into_iter().find_map(|(language, code_page)| {
        let key = format!("\\StringFileInfo\\{language:04x}{code_page:04x}\\FileDescription");
        let text = query(&mut block, &HSTRING::from(key), false)?;
        let text = String::from_utf16_lossy(&text);
        let text = text.trim_end_matches('\0').trim();
        (!text.is_empty()).then(|| text.to_owned())
    })
}

/// Value `key` of the version-info `block` as UTF-16 words, never reaching past the block.
/// `len_in_bytes`: binary values report their length in bytes, strings in characters.
fn query(block: &mut [u16], key: impl Param<PCWSTR>, len_in_bytes: bool) -> Option<Vec<u16>> {
    let mut ptr = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `block` is a version-info block filled by GetFileVersionInfoW and lent
    // mutably (the call may update it); the result points into it and is bounds-checked.
    let ok = unsafe {
        VerQueryValueW(
            block.as_mut_ptr().cast_const().cast(),
            key,
            &mut ptr,
            &mut len,
        )
    };
    if !ok.as_bool() || ptr.is_null() {
        return None;
    }
    let offset = (ptr as usize).checked_sub(block.as_ptr() as usize)?;
    if offset % 2 != 0 {
        return None;
    }
    let first = offset / 2;
    let words = if len_in_bytes {
        len as usize / 2
    } else {
        len as usize
    };
    let last = first.checked_add(words)?.min(block.len());
    block.get(first..last).map(<[u16]>::to_vec)
}

#[cfg(test)]
mod tests {
    use super::{exe_stem, friendly_name};

    #[test]
    fn exe_stem_drops_the_extension_only() {
        assert_eq!(exe_stem("WINWORD.EXE"), "WINWORD");
        assert_eq!(exe_stem("Zalo.exe"), "Zalo");
        assert_eq!(exe_stem("tool"), "tool");
        assert_eq!(exe_stem(".exe"), "");
    }

    #[test]
    fn system_executable_has_a_description_and_unknown_paths_fall_back() {
        let notepad = friendly_name("C:\\Windows\\System32\\notepad.exe");
        assert!(!notepad.is_empty() && notepad != "notepad", "{notepad}");
        assert_eq!(friendly_name("C:\\nowhere\\Missing App.exe"), "Missing App");
        assert_eq!(friendly_name(""), "");
    }
}
