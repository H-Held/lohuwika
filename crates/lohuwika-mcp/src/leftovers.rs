// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Programs and temporary folders of tool calls that run while the server ends (LoHuWiKa#375).
//! Ctrl+C ends the process without dropping anything, so they are listed here.

use crate::lock;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// A program that a tool waits for.
#[derive(Debug)]
pub(crate) struct Program {
    /// The program, and whether its exit status was read: from then on its process id may belong to
    /// another program.
    child: Mutex<(Child, bool)>,
    /// It leads a process group of its own (Unix).
    group: bool,
}

impl Program {
    /// Whether it ended. On Linux it is not reaped yet: its process id, which is also the id of its
    /// group, cannot belong to another program before [`Self::finish`].
    pub(crate) fn ended(&self) -> std::io::Result<Option<()>> {
        ended(&mut lock(&self.child).0)
    }

    /// Exit status of a program that ended. Children that it left behind in its group are killed.
    pub(crate) fn finish(&self) -> std::io::Result<ExitStatus> {
        let mut c = lock(&self.child);
        if self.group && !c.1 {
            kill_group(&c.0);
        }
        let status = c.0.wait()?;
        c.1 = true;
        Ok(status)
    }

    /// Kill it, with its group. Nothing happens after [`Self::finish`].
    pub(crate) fn kill(&self) {
        let mut c = lock(&self.child);
        if c.1 {
            return;
        }
        if self.group {
            kill_group(&c.0);
        }
        let _ = c.0.kill();
        let _ = c.0.wait();
        c.1 = true;
    }
}

#[cfg(target_os = "linux")]
fn ended(child: &mut Child) -> std::io::Result<Option<()>> {
    use nix::sys::wait::{waitid, Id, WaitPidFlag, WaitStatus};
    let pid = i32::try_from(child.id()).map_err(std::io::Error::other)?;
    let flags = WaitPidFlag::WEXITED | WaitPidFlag::WNOHANG | WaitPidFlag::WNOWAIT;
    let s = waitid(Id::Pid(nix::unistd::Pid::from_raw(pid)), flags)?;
    Ok((s != WaitStatus::StillAlive).then_some(()))
}

/// `nix` has no `waitid` for every other system: reaped here.
#[cfg(not(target_os = "linux"))]
fn ended(child: &mut Child) -> std::io::Result<Option<()>> {
    Ok(child.try_wait()?.map(|_| ()))
}

#[cfg(unix)]
fn kill_group(child: &Child) {
    use nix::sys::signal::{killpg, Signal};
    use nix::unistd::Pid;
    if let Ok(pid) = i32::try_from(child.id()) {
        // The group id is the pid of the child (`process_group(0)`). ESRCH: already gone.
        let _ = killpg(Pid::from_raw(pid), Signal::SIGKILL);
    }
}

/// Windows: no process group; only the child itself is killed.
#[cfg(not(unix))]
fn kill_group(_child: &Child) {}

/// What would be left behind now.
#[derive(Debug)]
struct Leftovers {
    /// The server ends: nothing new starts.
    ending: bool,
    programs: Vec<Weak<Program>>,
    folders: Vec<PathBuf>,
}

impl Leftovers {
    const fn new() -> Self {
        Self {
            ending: false,
            programs: Vec::new(),
            folders: Vec::new(),
        }
    }

    fn program(&mut self, child: Child, group: bool) -> Arc<Program> {
        let p = Arc::new(Program {
            child: Mutex::new((child, false)),
            group,
        });
        if self.ending {
            p.kill();
        }
        self.programs.retain(|p| p.strong_count() > 0);
        self.programs.push(Arc::downgrade(&p));
        p
    }

    fn end(&mut self) {
        self.ending = true;
        for p in self.programs.drain(..).filter_map(|p| p.upgrade()) {
            p.kill();
        }
        for f in self.folders.drain(..) {
            // A killed child of a program may need a moment to end.
            for _ in 0..20 {
                let _ = std::fs::remove_dir_all(&f);
                if !f.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

static ALL: Mutex<Leftovers> = Mutex::new(Leftovers::new());

/// List `child` until the [`Program`] is dropped. `group`: started with a process group of its own.
pub(crate) fn program(child: Child, group: bool) -> Arc<Program> {
    lock(&ALL).program(child, group)
}

/// List the folder `path`, which `create` makes.
///
/// # Errors
/// Those of `create`, and an error when the server ends.
pub(crate) fn folder(
    path: &Path,
    create: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut all = lock(&ALL);
    if all.ending {
        return Err(std::io::Error::other("the server ends"));
    }
    create()?;
    all.folders.push(path.to_owned());
    Ok(())
}

/// The folder `path` is removed: take it off the list.
pub(crate) fn forget_folder(path: &Path) {
    lock(&ALL).folders.retain(|f| f != path);
}

/// The server ends: kill the programs, remove the folders. Nothing new starts after it.
pub(crate) fn end_all() {
    lock(&ALL).end();
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;
    use std::process::Command;

    /// LoHuWiKa#375 C3: the result of a program that ended stays; a running one is killed.
    #[test]
    fn only_running_programs_are_killed() {
        let mut all = Leftovers::new();
        let start = |c: &str| Command::new("/bin/sh").args(["-c", c]).spawn().unwrap();
        let done = all.program(start("exit 3"), false);
        assert_eq!(done.finish().unwrap().code(), Some(3));
        let running = all.program(start("exec sleep 20"), false);
        assert_eq!(running.ended().unwrap(), None);
        all.end();
        assert_eq!(done.finish().unwrap().code(), Some(3));
        assert_eq!(running.finish().unwrap().signal(), Some(9));
        // Started while the server ends.
        let late = all.program(start("exec sleep 20"), false);
        assert_eq!(late.finish().unwrap().signal(), Some(9));
    }

    #[test]
    fn listed_folders_are_removed_and_no_others() {
        let d = crate::checks::TempDir::new(&std::env::temp_dir()).unwrap();
        let (a, b) = (d.0.join("a"), d.0.join("b"));
        for f in [&a, &b] {
            std::fs::create_dir(f).unwrap();
            std::fs::write(f.join("x"), "x").unwrap();
        }
        let mut all = Leftovers::new();
        all.folders.push(a.clone());
        all.end();
        assert!(!a.exists() && b.join("x").exists());
    }
}
