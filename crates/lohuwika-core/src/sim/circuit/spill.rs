// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Room for samples that do not fit into the free RAM (LoHuWiKa#162, #165): packed blocks
//! ([`super::pack`]) appended to one temporary file. The file has no name the moment it exists
//! (Linux and other Unix systems) or goes with its handle (Windows), so nothing stays behind,
//! also after Ctrl+C or a crash.

use std::fs::File;
use std::io;

/// RAM that stays free for the system and other programs, in bytes.
const RESERVE: u64 = 1 << 30;

/// Temporary file of packed blocks; only this value writes and reads it.
#[derive(Debug)]
pub(super) struct SpillFile {
    file: File,
    len: u64,
}

impl SpillFile {
    /// A new empty file in the temporary folder: `TMPDIR`, on Linux else `/var/tmp` (`/tmp`
    /// is often in RAM itself), on Windows `TEMP`. `None`: not possible here.
    pub(super) fn new() -> Option<Self> {
        let file = os::create(&folder())?;
        Some(Self { file, len: 0 })
    }

    /// Append `bytes`; their offset, or `None` when the disk is full or failed (the file
    /// keeps its earlier content).
    pub(super) fn append(&mut self, bytes: &[u8]) -> Option<u64> {
        let at = self.len;
        if os::write_at(&self.file, bytes, at).is_err() {
            let _ = self.file.set_len(at);
            return None;
        }
        self.len += bytes.len() as u64;
        Some(at)
    }

    /// Fill `out` from offset `at`.
    pub(super) fn read(&self, at: u64, out: &mut [u8]) -> io::Result<()> {
        os::read_at(&self.file, out, at)
    }

    /// Cut the file to `len` bytes: a temporary file someone else shortened (tests only).
    #[cfg(test)]
    pub(super) fn cut(&self, len: u64) {
        self.file.set_len(len).expect("set_len");
    }
}

fn folder() -> std::path::PathBuf {
    if let Some(d) = std::env::var_os("TMPDIR") {
        return d.into();
    }
    if cfg!(target_os = "linux") && std::path::Path::new("/var/tmp").is_dir() {
        return "/var/tmp".into();
    }
    std::env::temp_dir()
}

/// Bytes the samples may still take in RAM. `None`: unknown.
pub(super) fn free_ram() -> Option<u64> {
    os::available().map(|free| free.saturating_sub(RESERVE))
}

fn temporary_name() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let k = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("lohuwika-{}-{k}.samples", std::process::id())
}

#[cfg(windows)]
#[allow(unsafe_code)] // free RAM of the system
mod os {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::fs::{FileExt, OpenOptionsExt};
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    }
    const TEMPORARY: u32 = 0x100;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;

    #[repr(C)]
    #[derive(Default)]
    struct MemoryStatus {
        length: u32,
        load: u32,
        total: u64,
        available: u64,
        rest: [u64; 5],
    }

    pub(super) fn create(folder: &Path) -> Option<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .share_mode(0)
            .attributes(TEMPORARY)
            .custom_flags(DELETE_ON_CLOSE)
            .open(folder.join(super::temporary_name()))
            .ok()
    }

    pub(super) fn write_at(file: &File, mut bytes: &[u8], mut at: u64) -> io::Result<()> {
        while !bytes.is_empty() {
            let n = file.seek_write(bytes, at)?;
            if n == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            bytes = &bytes[n..];
            at += n as u64;
        }
        Ok(())
    }

    pub(super) fn read_at(file: &File, mut out: &mut [u8], mut at: u64) -> io::Result<()> {
        while !out.is_empty() {
            let n = file.seek_read(out, at)?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            out = &mut out[n..];
            at += n as u64;
        }
        Ok(())
    }

    pub(super) fn available() -> Option<u64> {
        let mut s = MemoryStatus {
            length: size_of::<MemoryStatus>() as u32,
            ..MemoryStatus::default()
        };
        // SAFETY: `s` has the size its first field says.
        (unsafe { GlobalMemoryStatusEx(&mut s) } != 0).then_some(s.available)
    }
}

#[cfg(unix)]
mod os {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::unix::fs::FileExt;
    use std::path::Path;

    pub(super) fn create(folder: &Path) -> Option<File> {
        let path = folder.join(super::temporary_name());
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .ok()?;
        // The open file lives on without its name.
        std::fs::remove_file(&path).ok()?;
        Some(file)
    }

    pub(super) fn write_at(file: &File, bytes: &[u8], at: u64) -> io::Result<()> {
        file.write_all_at(bytes, at)
    }

    pub(super) fn read_at(file: &File, out: &mut [u8], at: u64) -> io::Result<()> {
        file.read_exact_at(out, at)
    }

    /// Free RAM of the machine, or of the control group (container) if that is less.
    #[cfg(target_os = "linux")]
    pub(super) fn available() -> Option<u64> {
        let number = |text: &str, key: &str| -> Option<u64> {
            let line = text.lines().find(|l| l.starts_with(key))?;
            line.split_whitespace().nth(1)?.parse().ok()
        };
        let read = |p: &str| std::fs::read_to_string(p).ok();
        let machine = number(&read("/proc/meminfo")?, "MemAvailable:")? * 1024;
        // Free room of one cgroup (v2) with a limit.
        let group = |dir: &str| -> Option<u64> {
            let limit: u64 = read(&format!("{dir}/memory.max"))?.trim().parse().ok()?;
            let used: u64 = read(&format!("{dir}/memory.current"))?
                .trim()
                .parse()
                .ok()?;
            // Pages of files can be dropped at any time.
            let stat = read(&format!("{dir}/memory.stat")).unwrap_or_default();
            let files = number(&stat, "file ").unwrap_or(0);
            Some(limit.saturating_sub(used.saturating_sub(files)))
        };
        // The own cgroup and every parent: a container sees its own as the root, a systemd
        // scope or a job of a batch system sits further down (LoHuWiKa#165).
        let own = read("/proc/self/cgroup")
            .and_then(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("0::").map(str::to_owned))
            })
            .unwrap_or_default();
        let mut dir = format!("/sys/fs/cgroup{}", own.trim_end_matches('/'));
        let mut free = machine;
        loop {
            if let Some(g) = group(&dir) {
                free = free.min(g);
            }
            match dir.rfind('/') {
                Some(k) if k >= "/sys/fs/cgroup".len() => dir.truncate(k),
                _ => break,
            }
        }
        Some(free)
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn available() -> Option<u64> {
        None
    }
}

#[cfg(not(any(windows, unix)))]
mod os {
    use std::fs::File;
    use std::io;
    use std::path::Path;
    pub(super) fn create(_folder: &Path) -> Option<File> {
        None
    }
    pub(super) fn write_at(_file: &File, _bytes: &[u8], _at: u64) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(super) fn read_at(_file: &File, _out: &mut [u8], _at: u64) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub(super) fn available() -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-165-1: replaces `file_pages_keep_rows_and_refuse_more_than_their_size` and
    // `impossible_sizes_give_no_pages`, removed with the mapped pages (LoHuWiKa#165).
    #[test]
    #[cfg(any(windows, unix))]
    fn spill_file_gives_back_what_was_appended() {
        let mut f = SpillFile::new().expect("temporary file");
        let a = f.append(&[1, 2, 3]).expect("append");
        let b = f.append(&[4, 5]).expect("append");
        assert_eq!((a, b), (0, 3));
        let mut out = [0_u8; 2];
        f.read(3, &mut out).expect("read");
        assert_eq!(out, [4, 5]);
        let mut out = [0_u8; 3];
        f.read(0, &mut out).expect("read");
        assert_eq!(out, [1, 2, 3]);
        // Nothing to read past the end.
        let mut far = [0_u8; 4];
        assert!(f.read(3, &mut far).is_err());
    }

    #[test]
    #[cfg(any(windows, target_os = "linux"))]
    fn free_ram_is_known() {
        assert!(os::available().is_some_and(|b| b > 1 << 20));
    }
}
