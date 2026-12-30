// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Find and run `kicad-cli` with a time limit (LoHuWiKa#024). On timeout the whole process
//! group is killed (Unix), so no child of `kicad-cli` keeps running.

use crate::program;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Text when no `kicad-cli` is found.
pub const NOT_FOUND: &str = "kicad-cli not found: install KiCad 10 or set KICAD_CLI";
/// Most bytes kept of standard output and of standard error each.
const MAX_OUTPUT: u64 = 1024 * 1024;

/// File name of `kicad-cli` on this system.
#[must_use]
pub fn file_name() -> String {
    format!("kicad-cli{}", std::env::consts::EXE_SUFFIX)
}

/// Pick `kicad-cli`: `KICAD_CLI` if set (`kicad_cli`), else the path KiCad names
/// (`from_kicad`, absolute and existing), else `kicad-cli` in `path`. The result is absolute: a
/// relative value counts from the current folder, and the run has another one.
///
/// # Errors
/// [`NOT_FOUND`], or `kicad-cli not found at <path> (KICAD_CLI)` for a wrong `KICAD_CLI`.
///
/// ```
/// use lohuwika_mcp::kicad_cli::{find, NOT_FOUND};
/// use std::ffi::OsString;
/// assert_eq!(find(None, None, None).unwrap_err(), NOT_FOUND);
/// assert_eq!(
///     find(Some(&OsString::from("/no/such/kicad-cli")), None, None).unwrap_err(),
///     "kicad-cli not found at /no/such/kicad-cli (KICAD_CLI)"
/// );
/// ```
pub fn find(
    kicad_cli: Option<&OsString>,
    from_kicad: Option<&Path>,
    path: Option<&OsString>,
) -> Result<PathBuf, String> {
    if let Some(named) = program::from_variable("kicad-cli", "KICAD_CLI", kicad_cli) {
        return named.and_then(|p| absolute(&p));
    }
    if let Some(p) = from_kicad.filter(|p| p.is_absolute() && p.is_file()) {
        return Ok(p.to_owned());
    }
    program::in_path(&file_name(), path)
        .ok_or_else(|| NOT_FOUND.to_owned())
        .and_then(|p| absolute(&p))
}

fn absolute(p: &Path) -> Result<PathBuf, String> {
    std::path::absolute(p).map_err(|e| format!("cannot find the folder of {}: {e}", p.display()))
}

/// Result of a finished run.
#[derive(Debug)]
pub struct Outcome {
    /// Exit status.
    pub status: ExitStatus,
    /// Standard output (lossy UTF-8, at most 1 MiB).
    pub stdout: String,
    /// Standard error (lossy UTF-8, at most 1 MiB).
    pub stderr: String,
}

/// Failure of a run.
#[derive(Debug)]
pub enum RunError {
    /// The program could not be started.
    Start(String),
    /// Not finished within the time limit; the process (group) was killed.
    Timeout,
    /// The system cannot tell whether the program ended; the process (group) was killed.
    Wait(String),
}

fn reader<R: Read + Send + 'static>(r: Option<R>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    if let Some(r) = r {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = r.take(MAX_OUTPUT).read_to_end(&mut buf);
            let _ = tx.send(buf);
        });
    }
    rx
}

/// Run `bin args` in `cwd` with standard input closed. Never runs longer than `limit`.
///
/// # Errors
/// [`RunError`].
pub fn run(bin: &Path, args: &[&OsStr], cwd: &Path, limit: Duration) -> Result<Outcome, RunError> {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| RunError::Start(format!("cannot start kicad-cli {}: {e}", bin.display())))?;
    let end = Instant::now() + limit;
    let out = reader(child.stdout.take());
    let err = reader(child.stderr.take());
    if let Err(e) = wait(|| ended(&mut child), end) {
        kill_all(&mut child);
        let _ = child.wait();
        return Err(e);
    }
    // Children left behind by kicad-cli must not keep the pipes (and us) waiting.
    kill_group(&child);
    let status = child.wait().map_err(|e| wait_error(&e))?;
    let left = end.saturating_duration_since(Instant::now()) + Duration::from_secs(1);
    let text = |rx: &mpsc::Receiver<Vec<u8>>| {
        rx.recv_timeout(left)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    };
    Ok(Outcome {
        status,
        stdout: text(&out),
        stderr: text(&err),
    })
}

/// Ask `poll` until it has the result or `end` is reached.
fn wait<T>(
    mut poll: impl FnMut() -> std::io::Result<Option<T>>,
    end: Instant,
) -> Result<T, RunError> {
    loop {
        match poll() {
            Ok(Some(s)) => return Ok(s),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => return Err(RunError::Timeout),
            Err(e) => return Err(wait_error(&e)),
        }
    }
}

fn wait_error(e: &std::io::Error) -> RunError {
    RunError::Wait(format!("cannot wait for kicad-cli: {e}"))
}

/// Whether the child ended. It is not reaped yet: its process id, which is also the id of its
/// group, cannot belong to another program before `kill_group`.
#[cfg(target_os = "linux")]
fn ended(child: &mut std::process::Child) -> std::io::Result<Option<()>> {
    use nix::sys::wait::{waitid, Id, WaitPidFlag, WaitStatus};
    let pid = i32::try_from(child.id()).map_err(std::io::Error::other)?;
    let flags = WaitPidFlag::WEXITED | WaitPidFlag::WNOHANG | WaitPidFlag::WNOWAIT;
    let s = waitid(Id::Pid(nix::unistd::Pid::from_raw(pid)), flags)?;
    Ok((s != WaitStatus::StillAlive).then_some(()))
}

/// Whether the child ended. `nix` has no `waitid` for every other system: reaped here.
#[cfg(not(target_os = "linux"))]
fn ended(child: &mut std::process::Child) -> std::io::Result<Option<()>> {
    Ok(child.try_wait()?.map(|_| ()))
}

fn kill_all(child: &mut std::process::Child) {
    kill_group(child);
    let _ = child.kill();
}

#[cfg(unix)]
fn kill_group(child: &std::process::Child) {
    use nix::sys::signal::{killpg, Signal};
    use nix::unistd::Pid;
    if let Ok(pid) = i32::try_from(child.id()) {
        // The group id is the pid of the child (`process_group(0)`). ESRCH: already gone.
        let _ = killpg(Pid::from_raw(pid), Signal::SIGKILL);
    }
}

/// Windows: no process group; only the child itself is killed.
#[cfg(not(unix))]
fn kill_group(_child: &std::process::Child) {}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::checks::TempDir;
    use crate::test_script::{is_gone, script};

    fn temp() -> TempDir {
        TempDir::new(&std::env::temp_dir()).unwrap()
    }

    #[test]
    fn output_and_exit_code_are_returned() {
        let d = temp();
        let s = script(&d.0.join("ok"), "echo out; echo err >&2; exit 3");
        let o = run(&s, &[], Path::new("/"), Duration::from_secs(10)).unwrap();
        assert_eq!(o.status.code(), Some(3));
        assert_eq!((o.stdout.as_str(), o.stderr.as_str()), ("out\n", "err\n"));
    }

    #[test]
    fn timeout_kills_the_whole_group() {
        let d = temp();
        let pids = d.0.join("pids");
        let s = script(
            &d.0.join("hang"),
            &format!("sleep 30 & echo $! > {}; wait", pids.display()),
        );
        let t = Instant::now();
        let r = run(&s, &[], Path::new("/"), Duration::from_millis(500));
        assert!(matches!(r, Err(RunError::Timeout)), "{r:?}");
        assert!(t.elapsed() < Duration::from_secs(5));
        let pid: i32 = std::fs::read_to_string(&pids)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let mut gone = false;
        for _ in 0..100 {
            gone = is_gone(pid);
            if gone {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(gone, "sleep {pid} still runs");
    }

    /// LoHuWiKa#356: the helper of the test above sees a running program as running.
    #[test]
    fn a_running_program_is_not_gone() {
        let mut c = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = i32::try_from(c.id()).unwrap();
        assert!(!is_gone(pid));
        c.kill().unwrap();
        c.wait().unwrap();
        assert!(is_gone(pid));
    }

    /// LoHuWiKa#356: a program left behind by a finished run is killed too.
    #[test]
    fn a_finished_run_leaves_no_program_behind() {
        let d = temp();
        let pids = d.0.join("pids");
        let s = script(
            &d.0.join("leaves"),
            &format!("sleep 30 & echo $! > {}; exit 4", pids.display()),
        );
        let o = run(&s, &[], Path::new("/"), Duration::from_secs(10)).unwrap();
        assert_eq!(o.status.code(), Some(4));
        let pid = std::fs::read_to_string(&pids).unwrap();
        let pid = pid.trim().parse().unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while !is_gone(pid) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(is_gone(pid), "sleep {pid} still runs");
    }

    // LoHuWiKa#340: 50 scripts are written and started at once while 4 threads start
    // programs. A write descriptor of this process would give `Text file busy` (TC-022-2).
    #[test]
    fn scripts_start_while_other_threads_spawn() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let stop = Arc::new(AtomicBool::new(false));
        let spawners: Vec<_> = (0..4)
            .map(|_| {
                let stop = Arc::clone(&stop);
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        Command::new("true").status().unwrap();
                    }
                })
            })
            .collect();
        let d = temp();
        let mut failures = Vec::new();
        for i in 0..50 {
            let s = script(&d.0.join(format!("busy-{i}")), "exit 0");
            match run(&s, &[], Path::new("/"), Duration::from_secs(10)) {
                Ok(o) if o.status.success() => {}
                other => failures.push(format!("script {i}: {other:?}")),
            }
        }
        stop.store(true, Ordering::Relaxed);
        for t in spawners {
            t.join().unwrap();
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// LoHuWiKa#352: an error of the system is no timeout.
    #[test]
    fn a_failing_wait_is_no_timeout() {
        let later = Instant::now() + Duration::from_secs(10);
        let r = wait(
            || Err::<Option<()>, _>(std::io::Error::other("no child")),
            later,
        );
        match r {
            Err(RunError::Wait(t)) => assert_eq!(t, "cannot wait for kicad-cli: no child"),
            other => panic!("{other:?}"),
        }
        let r = wait(|| Ok(None::<()>), Instant::now());
        assert!(matches!(r, Err(RunError::Timeout)), "{r:?}");
        let mut asked = 0;
        let r = wait(
            || {
                asked += 1;
                Ok((asked == 3).then_some(7))
            },
            later,
        );
        assert!(matches!(r, Ok(7)), "{r:?}");
    }

    #[test]
    fn missing_program_is_a_start_error() {
        let r = run(
            Path::new("/no/such/kicad-cli"),
            &[],
            Path::new("/"),
            Duration::from_secs(1),
        );
        match r {
            Err(RunError::Start(t)) => assert!(
                t.starts_with("cannot start kicad-cli /no/such/kicad-cli: "),
                "{t}"
            ),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn find_order() {
        let d = temp();
        let a = script(&d.0.join("kicad-cli"), "exit 0");
        let dir = a.parent().unwrap().as_os_str().to_owned();
        assert_eq!(find(None, None, Some(&dir)).unwrap(), a);
        // KiCad's own path wins over PATH, KICAD_CLI over both.
        let b = script(&d.0.join("other-cli"), "exit 0");
        assert_eq!(find(None, Some(&b), Some(&dir)).unwrap(), b);
        assert_eq!(
            find(Some(&a.clone().into_os_string()), Some(&b), None).unwrap(),
            a
        );
        // A relative or missing path from KiCad is ignored.
        assert_eq!(
            find(None, Some(Path::new("kicad-cli")), None).unwrap_err(),
            NOT_FOUND
        );
        assert_eq!(
            find(Some(&OsString::new()), Some(Path::new("/no/such")), None).unwrap_err(),
            NOT_FOUND
        );
    }
}
