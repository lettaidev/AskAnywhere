//! Windows DPAPI (`CryptProtectData`), user scope: only the same Windows account on this PC
//! can decrypt. Used for the local answer history.

use std::io;

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use zeroize::Zeroize;

/// Extra secret mixed into every blob, so other programs running as the user cannot decrypt
/// our data with a plain `CryptUnprotectData` call by accident.
const ENTROPY: &[u8] = b"AskAnywhere local history v1";

/// Encrypts `plain` for the current Windows user.
pub fn protect(plain: &[u8]) -> io::Result<Vec<u8>> {
    let input = blob(plain)?;
    let entropy = blob(ENTROPY)?;
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the input blobs point into live slices for the call; `output` receives a
    // LocalAlloc buffer that `take` copies and frees.
    unsafe {
        CryptProtectData(
            &input,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: filled by the successful call above.
    Ok(unsafe { take(output, false) })
}

/// Decrypts what [`protect`] produced for this user; an error for anything else.
pub fn unprotect(sealed: &[u8]) -> io::Result<Vec<u8>> {
    let input = blob(sealed)?;
    let entropy = blob(ENTROPY)?;
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `protect`.
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: filled by the successful call above; the plain text is wiped before freeing.
    Ok(unsafe { take(output, true) })
}

fn blob(bytes: &[u8]) -> io::Result<CRYPT_INTEGER_BLOB> {
    let len = u32::try_from(bytes.len()).map_err(|_| io::Error::other("too large"))?;
    Ok(CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: bytes.as_ptr().cast_mut(),
    })
}

/// Copies a DPAPI output blob and frees it (wiping it first when it held plain text).
///
/// # Safety
/// `output` must come from a successful `CryptProtectData`/`CryptUnprotectData` call.
unsafe fn take(output: CRYPT_INTEGER_BLOB, wipe: bool) -> Vec<u8> {
    if output.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: DPAPI allocated `cbData` bytes at `pbData`.
    let data = unsafe { std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize) };
    let copy = data.to_vec();
    if wipe {
        data.zeroize();
    }
    // SAFETY: the buffer was LocalAlloc'ed by DPAPI and is not used after this.
    unsafe { LocalFree(Some(HLOCAL(output.pbData.cast()))) };
    copy
}

#[cfg(test)]
mod tests {
    use super::{protect, unprotect};

    #[test]
    fn round_trip_for_this_user_and_nothing_else_decrypts() {
        let sealed = protect("xin chào".as_bytes()).unwrap();
        assert!(!sealed.windows(3).any(|w| w == b"xin"));
        assert_eq!(unprotect(&sealed).unwrap(), "xin chào".as_bytes());
        assert!(unprotect(b"not a dpapi blob").is_err());
        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 1;
        assert!(unprotect(&tampered).is_err());
        assert_eq!(unprotect(&protect(b"").unwrap()).unwrap(), b"");
    }
}
