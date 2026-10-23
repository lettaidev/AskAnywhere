//! API keys in Windows Credential Manager (generic credentials), saved for this machine only
//! (`CRED_PERSIST_LOCAL_MACHINE`: never roams with the user profile). Names come from
//! `askanywhere_core::providers::api_key_name`.

use std::io;

use secrecy::{ExposeSecret, SecretString};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW,
    CredEnumerateW, CredFree, CredReadW, CredWriteW,
};
use windows::core::{HSTRING, PWSTR, w};
use zeroize::Zeroize;

pub fn save(name: &str, secret: &SecretString) -> io::Result<()> {
    let target = HSTRING::from(name);
    let mut blob = secret.expose_secret().as_bytes().to_vec();
    let credential = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_ptr().cast_mut()),
        CredentialBlobSize: u32::try_from(blob.len()).map_err(|_| io::ErrorKind::InvalidInput)?,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(w!("AskAnywhere").as_ptr().cast_mut()),
        ..Default::default()
    };
    // SAFETY: every pointer in `credential` points into `target`, `blob` or a static string,
    // all alive for the call; CredWriteW only reads them.
    let written = unsafe { CredWriteW(&credential, 0) };
    blob.zeroize();
    written.map_err(io::Error::from)
}

/// The saved secret, or `None` if there is none.
pub fn load(name: &str) -> io::Result<Option<SecretString>> {
    let target = HSTRING::from(name);
    let mut credential: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `target` is NUL-terminated; on success `credential` is a CredReadW allocation,
    // released by CredFree below.
    if let Err(e) = unsafe { CredReadW(&target, CRED_TYPE_GENERIC, None, &mut credential) } {
        return if e.code() == ERROR_NOT_FOUND.to_hresult() {
            Ok(None)
        } else {
            Err(e.into())
        };
    }
    // SAFETY: CredReadW succeeded, so `credential` is valid and its blob holds
    // `CredentialBlobSize` bytes (or is null when empty).
    let bytes = unsafe {
        let c = &*credential;
        let bytes = if c.CredentialBlob.is_null() {
            Vec::new()
        } else {
            let size = c.CredentialBlobSize as usize;
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, size).to_vec();
            std::ptr::write_bytes(c.CredentialBlob, 0, size);
            bytes
        };
        CredFree(credential.cast());
        bytes
    };
    let secret = String::from_utf8(bytes).map_err(|e| {
        e.into_bytes().zeroize();
        io::Error::from(io::ErrorKind::InvalidData)
    })?;
    Ok(Some(SecretString::from(secret)))
}

/// Removes the secret; not having one is fine.
pub fn delete(name: &str) -> io::Result<()> {
    let target = HSTRING::from(name);
    // SAFETY: `target` is NUL-terminated and outlives the call.
    match unsafe { CredDeleteW(&target, CRED_TYPE_GENERIC, None) } {
        Err(e) if e.code() != ERROR_NOT_FOUND.to_hresult() => Err(e.into()),
        _ => Ok(()),
    }
}

/// Removes every generic credential whose name starts with `prefix`; returns how many.
pub fn delete_all(prefix: &str) -> io::Result<usize> {
    let filter = HSTRING::from(format!("{prefix}*"));
    let mut count = 0u32;
    let mut list: *mut *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `filter` is NUL-terminated; on success `list` is a CredEnumerateW allocation of
    // `count` credential pointers, released by CredFree below.
    if let Err(e) = unsafe { CredEnumerateW(&filter, None, &mut count, &mut list) } {
        return if e.code() == ERROR_NOT_FOUND.to_hresult() {
            Ok(0)
        } else {
            Err(e.into())
        };
    }
    // SAFETY: CredEnumerateW succeeded: `list` holds `count` valid credentials. Only the
    // names are copied; the secrets are wiped before the list is freed.
    let names: Vec<String> = unsafe {
        let names = std::slice::from_raw_parts(list, count as usize)
            .iter()
            .filter_map(|&c| {
                let c = &*c;
                if !c.CredentialBlob.is_null() {
                    std::ptr::write_bytes(c.CredentialBlob, 0, c.CredentialBlobSize as usize);
                }
                (c.Type == CRED_TYPE_GENERIC).then(|| c.TargetName.to_string().ok())?
            })
            .collect();
        CredFree(list.cast());
        names
    };
    // The filter is a wildcard pattern; check the prefix exactly. One failure does not stop
    // the rest; the first error is returned.
    let (mut deleted, mut first_error) = (0, None);
    for name in names.iter().filter(|n| n.starts_with(prefix)) {
        match delete(name) {
            Ok(()) => deleted += 1,
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    first_error.map_or(Ok(deleted), Err)
}

#[cfg(test)]
mod tests {
    use secrecy::{ExposeSecret, SecretString};

    use super::{delete, delete_all, load, save};

    /// Writes to the real Credential Manager (and removes the entry again):
    /// `cargo test -p askanywhere-platform -- --ignored credential`.
    #[test]
    #[ignore]
    fn credential_round_trip() {
        let name = format!("AskAnywhere/test/{}", std::process::id());
        assert!(load(&name).unwrap().is_none());
        save(&name, &SecretString::from("sk-tèst".to_owned())).unwrap();
        assert_eq!(load(&name).unwrap().unwrap().expose_secret(), "sk-tèst");
        save(&name, &SecretString::from("second".to_owned())).unwrap();
        assert_eq!(load(&name).unwrap().unwrap().expose_secret(), "second");
        delete(&name).unwrap();
        assert!(load(&name).unwrap().is_none());
        delete(&name).unwrap();
    }

    /// Real Credential Manager: `cargo test -p askanywhere-platform -- --ignored credential`.
    #[test]
    #[ignore]
    fn credential_delete_all_by_prefix() {
        let prefix = format!("AskAnywhere/test-all/{}/", std::process::id());
        let other = format!("AskAnywhere/test-other/{}", std::process::id());
        for name in [format!("{prefix}a"), format!("{prefix}b/c"), other.clone()] {
            save(&name, &SecretString::from("x".to_owned())).unwrap();
        }
        assert_eq!(delete_all(&prefix).unwrap(), 2);
        assert!(load(&format!("{prefix}a")).unwrap().is_none());
        assert!(load(&other).unwrap().is_some());
        assert_eq!(delete_all(&prefix).unwrap(), 0);
        delete(&other).unwrap();
    }
}
