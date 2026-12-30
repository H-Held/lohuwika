// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Shell scripts as test programs. Used by the tests here and by the unit tests of `src/`.

use std::path::{Path, PathBuf};

/// Write an executable script from a child process (TC-022-2). A write descriptor of this
/// process would be inherited by a child that another test thread forks at that moment, and
/// starting the script would then fail with ETXTBSY ("Text file busy", execve(2)).
pub fn write_script(path: &Path, text: &str) {
    use std::io::Write as _;
    let mut c = std::process::Command::new("/bin/sh")
        .args(["-c", "cat > \"$0\" && chmod 755 \"$0\""])
        .arg(path)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(
        c.wait().unwrap().success(),
        "cannot write {}",
        path.display()
    );
}

/// Shell script `path` with `body`. Returns its path.
pub fn script(path: &Path, body: &str) -> PathBuf {
    write_script(path, &format!("#!/bin/sh\n{body}\n"));
    path.to_owned()
}

/// Whether the process is gone or a zombie (reaped by init soon after). Without `/proc` a
/// zombie still counts as running.
pub fn is_gone(pid: i32) -> bool {
    if Path::new("/proc/self/stat").exists() {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        return stat.is_empty() || stat.contains(") Z");
    }
    nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None) == Err(nix::errno::Errno::ESRCH)
}
