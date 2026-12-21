// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Room for samples that do not fit into the free RAM (LoHuWiKa#162, #165): packed blocks
//! ([`super::pack`]) appended to one temporary file. The file has no name the moment it exists
//! (Linux and other Unix systems) or goes with its handle (Windows), so nothing stays behind,
//! also after Ctrl+C or a crash.

use std::fs::File;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};

/// RAM that stays free for the system and other programs when packed blocks must stay in RAM
/// (temporary file full), in bytes.
const RESERVE: u64 = 1 << 30;

/// Share of the free room that the budget `auto` gives the results, in percent
/// (LoHuWiKa#194 R3). Chosen by measurement, see `tickets/archive/194-max-ram-budget/SUMMARY.md`.
pub(super) const AUTO_SHARE_PERCENT: u64 = 60;

/// Bytes of the RAM blocks of every table of this process: one budget per process
/// (LoHuWiKa#194 R6).
static IN_RAM: AtomicU64 = AtomicU64::new(0);

/// Bytes of results in RAM blocks, all tables of the process.
pub(super) fn results_in_ram() -> u64 {
    IN_RAM.load(Ordering::Relaxed)
}

/// Share of [`IN_RAM`] of one table; gives it back when dropped.
#[derive(Debug, Default)]
pub(super) struct RamUse(u64);

impl RamUse {
    pub(super) fn add(&mut self, bytes: u64) {
        self.0 += bytes;
        IN_RAM.fetch_add(bytes, Ordering::Relaxed);
    }

    pub(super) fn sub(&mut self, bytes: u64) {
        let bytes = bytes.min(self.0);
        self.0 -= bytes;
        IN_RAM.fetch_sub(bytes, Ordering::Relaxed);
    }

    /// Bytes of this table.
    pub(super) fn bytes(&self) -> u64 {
        self.0
    }
}

impl Drop for RamUse {
    fn drop(&mut self) {
        IN_RAM.fetch_sub(self.0, Ordering::Relaxed);
    }
}

/// Free RAM: the smallest of machine, cgroup v2 (Linux) and job object (Windows), in bytes.
/// `None`: unknown.
pub(super) fn free_room() -> Option<u64> {
    os::available()
}

/// RAM budget of the results: `max_ram`, or for `auto` (`None`) [`AUTO_SHARE_PERCENT`] of the
/// free room plus the results already in RAM. `None`: `auto` and the free room is unknown.
pub(super) fn budget(max_ram: Option<u64>) -> Option<u64> {
    match max_ram {
        Some(m) => Some(m),
        None => free_room().map(|free| auto_budget(free, results_in_ram())),
    }
}

/// [`AUTO_SHARE_PERCENT`] of `free + in_ram`. The results in RAM count as room: else the budget
/// would shrink while they fill the RAM.
pub(super) fn auto_budget(free: u64, in_ram: u64) -> u64 {
    let room = u128::from(free) + u128::from(in_ram);
    u64::try_from(room * u128::from(AUTO_SHARE_PERCENT) / 100).unwrap_or(u64::MAX)
}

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

/// [`free_room`] minus [`RESERVE`]: bytes packed blocks may still take in RAM when the
/// temporary file is full. `None`: unknown.
pub(super) fn free_above_reserve() -> Option<u64> {
    free_room().map(|free| free.saturating_sub(RESERVE))
}

fn temporary_name() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let k = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("lohuwika-{}-{k}.samples", std::process::id())
}

#[cfg(windows)]
#[allow(unsafe_code)] // free RAM of the system and of the job object
mod os {
    use core::ffi::c_void;
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::fs::{FileExt, OpenOptionsExt};
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
        fn QueryInformationJobObject(
            job: *mut c_void,
            class: i32,
            info: *mut c_void,
            length: u32,
            returned: *mut u32,
        ) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(process: *mut c_void, counters: *mut Counters, cb: u32) -> i32;
    }
    /// `JobObjectExtendedLimitInformation`.
    const EXTENDED_LIMITS: i32 = 9;
    /// `JobObjectMemoryUsageInformation` (Windows 10 and later).
    const MEMORY_USAGE: i32 = 28;
    const LIMIT_PROCESS_MEMORY: u32 = 0x100;
    const LIMIT_JOB_MEMORY: u32 = 0x200;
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

    /// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`.
    #[repr(C)]
    #[derive(Default)]
    struct JobLimits {
        process_time: i64,
        job_time: i64,
        flags: u32,
        min_working_set: usize,
        max_working_set: usize,
        process_count: u32,
        affinity: usize,
        priority: u32,
        scheduling: u32,
        io: [u64; 6],
        process_memory: usize,
        job_memory: usize,
        peak_process_memory: usize,
        peak_job_memory: usize,
    }

    /// `JOBOBJECT_MEMORY_USAGE_INFORMATION`.
    #[repr(C)]
    #[derive(Default)]
    struct JobUse {
        job_memory: u64,
        peak_job_memory: u64,
    }

    /// `PROCESS_MEMORY_COUNTERS_EX`.
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        sizes: [usize; 8],
        private: usize,
    }

    /// One class of `QueryInformationJobObject` for the job of this process (handle null:
    /// the innermost job). `None`: no job, or the call failed.
    fn job_info<T: Default>(class: i32) -> Option<T> {
        let mut info = T::default();
        let length = u32::try_from(size_of::<T>()).ok()?;
        // SAFETY: `info` is a writable `T` of `length` bytes, the layout of the class asked for;
        // a null job handle means the job of the calling process.
        let ok = unsafe {
            QueryInformationJobObject(
                std::ptr::null_mut(),
                class,
                std::ptr::addr_of_mut!(info).cast(),
                length,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(info)
    }

    /// Committed bytes of this process.
    fn own_commit() -> Option<u64> {
        let cb = u32::try_from(size_of::<Counters>()).ok()?;
        let mut c = Counters {
            cb,
            ..Counters::default()
        };
        // SAFETY: `c` is a writable `PROCESS_MEMORY_COUNTERS_EX` of `cb` bytes; the pseudo
        // handle of the current process needs no closing.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, cb) };
        (ok != 0).then_some(c.private as u64)
    }

    /// Free room under the memory limits of the job object of this process (LoHuWiKa#194 R2):
    /// process limit minus own committed bytes, job limit minus the committed bytes of the
    /// job (older Windows: of this process). `None`: no job or no memory limit.
    fn job_room() -> Option<u64> {
        let limits: JobLimits = job_info(EXTENDED_LIMITS)?;
        let mut room: Option<u64> = None;
        let mut take = |r: u64| room = Some(room.map_or(r, |old| old.min(r)));
        if limits.flags & LIMIT_PROCESS_MEMORY != 0 {
            let used = own_commit().unwrap_or(0);
            take((limits.process_memory as u64).saturating_sub(used));
        }
        if limits.flags & LIMIT_JOB_MEMORY != 0 {
            let used = job_info::<JobUse>(MEMORY_USAGE)
                .map(|u| u.job_memory)
                .or_else(own_commit)
                .unwrap_or(0);
            take((limits.job_memory as u64).saturating_sub(used));
        }
        room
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
        let machine = (unsafe { GlobalMemoryStatusEx(&mut s) } != 0).then_some(s.available)?;
        Some(job_room().map_or(machine, |job| machine.min(job)))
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

    /// LoHuWiKa#194 R3: 60 % of free room plus results in RAM; never an overflow.
    #[test]
    fn auto_budget_is_sixty_percent_of_the_room() {
        assert_eq!(auto_budget(10 << 30, 0), 6 << 30);
        assert_eq!(auto_budget(6 << 30, 4 << 30), 6 << 30);
        assert_eq!(auto_budget(0, 0), 0);
        assert_eq!(auto_budget(u64::MAX, u64::MAX), u64::MAX);
        assert_eq!(auto_budget(u64::MAX, 0), u64::MAX / 10 * 6 + 3);
    }

    #[test]
    fn ram_use_gives_back_its_bytes() {
        let mut a = RamUse::default();
        a.add(1000);
        a.sub(400);
        assert_eq!(a.bytes(), 600);
        // Never more back than it took.
        a.sub(5000);
        assert_eq!(a.bytes(), 0);
        a.add(7);
        drop(a);
    }

    #[test]
    #[cfg(any(windows, target_os = "linux"))]
    fn free_ram_is_known() {
        assert!(os::available().is_some_and(|b| b > 1 << 20));
    }
}
