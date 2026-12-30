// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Who runs the server at the other end of a KiCad socket (LoHuWiKa#351). The check asks the
//! system about the connected socket or pipe, so nobody can swap the path between a check and the
//! connection. The names are public: every local user can create `/tmp/kicad/api.sock` or the pipe
//! before KiCad does.
//!
//! System calls without a safe interface in the standard library: marked module with `unsafe`.
#![allow(unsafe_code)]

/// User of the program that listens at the other end of `s`.
///
/// # Errors
/// Error of the system.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn user(s: &std::os::unix::net::UnixStream) -> std::io::Result<u32> {
    use std::os::fd::AsRawFd;
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the descriptor is open as long as `s` lives; `cred` and `size` are valid for
    // writes, and `size` is the size of `cred`.
    let r = unsafe {
        libc::getsockopt(
            s.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            std::ptr::from_mut(&mut cred).cast(),
            &mut size,
        )
    };
    if r != 0 {
        return Err(std::io::Error::last_os_error());
    }
    if size as usize != std::mem::size_of::<libc::ucred>() {
        return Err(std::io::Error::other("unknown answer to SO_PEERCRED"));
    }
    Ok(cred.uid)
}

/// User of the program that listens at the other end of `s`.
///
/// # Errors
/// Error of the system.
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
pub(crate) fn user(s: &std::os::unix::net::UnixStream) -> std::io::Result<u32> {
    use std::os::fd::AsRawFd;
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: the descriptor is open as long as `s` lives; both numbers are valid for writes.
    let r = unsafe { libc::getpeereid(s.as_raw_fd(), &mut uid, &mut gid) };
    if r == 0 {
        Ok(uid)
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Whether the server of the open named pipe is a program of the current user. A server that the
/// system does not show is none.
#[cfg(windows)]
pub(crate) fn is_own_server(pipe: &std::fs::File) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        EqualSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// `TOKEN_USER` with its SID behind it, aligned.
    fn user_of(process: HANDLE) -> Option<Vec<u64>> {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: `process` is a process handle of the caller, `token` is valid for writes.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
            return None;
        }
        // A SID has at most 68 bytes.
        let mut data = vec![0_u64; 32];
        let size = (data.len() * 8) as u32;
        let mut used = 0;
        // SAFETY: `token` is open; `data` has `size` bytes and is aligned for `TOKEN_USER`.
        let ok = unsafe {
            GetTokenInformation(token, TokenUser, data.as_mut_ptr().cast(), size, &mut used)
        };
        // SAFETY: opened above, closed once.
        unsafe { CloseHandle(token) };
        (ok != 0).then_some(data)
    }

    let mut pid = 0;
    // SAFETY: the pipe handle is open as long as `pipe` lives, `pid` is valid for writes.
    if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle().cast(), &mut pid) } == 0 {
        return false;
    }
    // SAFETY: no pointers; a null handle is checked.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return false;
    }
    let server = user_of(process);
    // SAFETY: opened above, closed once.
    unsafe { CloseHandle(process) };
    // SAFETY: the pseudo handle of this process is always valid and needs no close.
    let own = user_of(unsafe { GetCurrentProcess() });
    let (Some(server), Some(own)) = (server, own) else {
        return false;
    };
    // SAFETY: both buffers hold a `TOKEN_USER` written by the system; its SID points into the
    // same buffer, which lives until the end of the function and was not moved.
    unsafe {
        let sid = |data: &Vec<u64>| (*data.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        EqualSid(sid(&server), sid(&own)) != 0
    }
}

#[cfg(all(test, windows))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A pipe of this process is own, one of a system service is not.
    #[test]
    fn pipes_of_other_users_are_told_apart() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
        use windows_sys::Win32::System::Pipes::CreateNamedPipeW;
        let open = |name: &str| {
            let mut o = std::fs::OpenOptions::new();
            o.read(true).write(true).open(name)
        };
        let name = format!(r"\\.\pipe\lohuwika-mcp-351-{}", std::process::id());
        let wide: Vec<u16> = std::ffi::OsStr::new(&name)
            .encode_wide()
            .chain([0])
            .collect();
        // SAFETY: `wide` ends with 0 and lives during the call; no security attributes.
        let server = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                0,
                1,
                64,
                64,
                0,
                std::ptr::null(),
            )
        };
        assert!(server != INVALID_HANDLE_VALUE);
        assert!(is_own_server(&open(&name).unwrap()));
        // SAFETY: opened above, closed once.
        unsafe { CloseHandle(server) };
        // The service control manager runs as the system account.
        let foreign = [r"\\.\pipe\ntsvcs", r"\\.\pipe\lsass", r"\\.\pipe\wkssvc"];
        let pipes: Vec<_> = foreign.iter().filter_map(|n| open(n).ok()).collect();
        assert!(!pipes.is_empty(), "no pipe of a service can be opened");
        for p in &pipes {
            assert!(!is_own_server(p));
        }
    }
}
