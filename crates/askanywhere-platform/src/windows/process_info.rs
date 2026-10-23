//! Queries about other processes: identity (start time, exe name), privilege level, parent.

use std::sync::OnceLock;

use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{Owned, PWSTR};

/// A process opened for limited queries; the handle is closed on drop.
pub struct OpenedProcess(Owned<HANDLE>);

pub fn open(pid: u32) -> Option<OpenedProcess> {
    // SAFETY: plain call; the handle it returns is wrapped below.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    // SAFETY: `handle` is a fresh process handle owned by nobody else; closed on drop.
    Some(OpenedProcess(unsafe { Owned::new(handle) }))
}

impl OpenedProcess {
    /// Creation time (FILETIME ticks): with the pid, identifies this process instance.
    pub fn start_time(&self) -> Option<u64> {
        let (mut created, mut exited, mut kernel, mut user) = Default::default();
        // SAFETY: all out-pointers are valid FILETIMEs on this stack frame.
        unsafe { GetProcessTimes(*self.0, &mut created, &mut exited, &mut kernel, &mut user) }
            .ok()?;
        let FILETIME {
            dwLowDateTime: low,
            dwHighDateTime: high,
        } = created;
        Some(u64::from(high) << 32 | u64::from(low))
    }

    /// Executable file name without its directory, e.g. `WINWORD.EXE`.
    pub fn exe_name(&self) -> Option<String> {
        self.exe_path().as_deref().map(exe_file_name)
    }

    /// Full path of the executable.
    pub fn exe_path(&self) -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        // SAFETY: `buf` holds `len` u16s; the call writes at most that many.
        unsafe {
            QueryFullProcessImageNameW(
                *self.0,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        }
        .ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    /// Runs at a higher integrity level than this process (then Windows blocks our input
    /// and UI Automation into it). Unknown levels count as higher.
    pub fn runs_above_us(&self) -> bool {
        integrity_level(*self.0)
            .is_none_or(|level| own_integrity_level().is_none_or(|own| level > own))
    }
}

/// File name part of an executable path.
pub fn exe_file_name(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or(path).to_owned()
}

/// Parent, grandparent, … of `pid` (up to `depth` levels), from one process snapshot.
pub fn ancestors(pid: u32, depth: usize) -> Vec<u32> {
    let parents = parent_table();
    let mut chain = Vec::with_capacity(depth);
    let mut current = pid;
    while chain.len() < depth {
        match parents.iter().find(|(child, _)| *child == current) {
            // Pid 0/4 are the idle/system processes; a repeated pid means a reused id loop.
            Some(&(_, parent)) if parent > 4 && parent != pid && !chain.contains(&parent) => {
                chain.push(parent);
                current = parent;
            }
            _ => break,
        }
    }
    chain
}

/// (pid, parent pid) of every running process.
fn parent_table() -> Vec<(u32, u32)> {
    let mut table = Vec::new();
    // SAFETY: snapshot handle closed by `Owned`; entry is a sized PROCESSENTRY32W.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return table;
        };
        let snapshot = Owned::new(snapshot);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(*snapshot, &mut entry).is_ok();
        while more {
            table.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(*snapshot, &mut entry).is_ok();
        }
    }
    table
}

/// Mandatory integrity level RID (e.g. 0x2000 medium, 0x3000 high) of a process.
fn integrity_level(process: HANDLE) -> Option<u32> {
    let mut token = HANDLE::default();
    // SAFETY: `token` is closed by `Owned` below.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    // SAFETY: `token` was just opened and is owned by nobody else.
    let token = unsafe { Owned::new(token) };
    // u64 storage keeps the TOKEN_MANDATORY_LABEL properly aligned.
    let mut buf = [0u64; 16];
    let mut len = 0;
    // SAFETY: `buf` is large enough for the label plus its SID (checked by the call).
    unsafe {
        GetTokenInformation(
            *token,
            TokenIntegrityLevel,
            Some(buf.as_mut_ptr().cast()),
            size_of_val(&buf) as u32,
            &mut len,
        )
        .ok()?;
        let label = &*buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let count = *GetSidSubAuthorityCount(label.Label.Sid);
        Some(*GetSidSubAuthority(
            label.Label.Sid,
            u32::from(count.checked_sub(1)?),
        ))
    }
}

fn own_integrity_level() -> Option<u32> {
    static OWN: OnceLock<Option<u32>> = OnceLock::new();
    // SAFETY: pseudo-handle of the current process; needs no closing.
    *OWN.get_or_init(|| integrity_level(unsafe { GetCurrentProcess() }))
}

#[cfg(test)]
mod tests {
    use super::{ancestors, open};

    #[test]
    fn own_process_is_identified_and_not_above_itself() {
        let me = open(std::process::id()).expect("open own process");
        assert!(me.start_time().is_some_and(|t| t > 0));
        assert!(me.exe_name().is_some_and(|name| name.ends_with(".exe")));
        assert!(!me.runs_above_us());
        assert!(!ancestors(std::process::id(), 3).is_empty());
    }
}
