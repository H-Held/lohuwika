// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Helpers of the unit tests.
#![allow(clippy::unwrap_used)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// Write the program `text` to `path` and make it executable, so that it can be started at once.
///
/// LoHuWiKa#340, as emu#103: a `cp` child writes the program, not this process. A write
/// descriptor of this process is inherited by every child that another test thread forks,
/// until that child calls `exec`. Starting the program in that window fails with `ETXTBSY`
/// ("Text file busy"). Writing to another name and renaming does not help: the open
/// descriptor belongs to the same file. TC-340-1 in docs/TEST_CHANGES.md.
pub(crate) fn write_program(path: &Path, text: &str) {
    let name = path.file_name().unwrap().to_string_lossy();
    let source = path.with_file_name(format!(".{name}.source"));
    std::fs::write(&source, text).unwrap();
    let status = Command::new("cp").arg(&source).arg(path).status().unwrap();
    assert!(status.success(), "cp {}: {status}", path.display());
    std::fs::remove_file(&source).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}
