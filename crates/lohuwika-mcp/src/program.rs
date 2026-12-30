// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Find another program: named by an environment variable, or in `PATH`.

use std::ffi::OsString;
use std::path::PathBuf;

/// The file that the variable `var` names for `program`; `None` if it is unset or empty.
///
/// # Errors
/// `<program> not found at <path> (<var>)` when there is no such file.
pub(crate) fn from_variable(
    program: &str,
    var: &str,
    value: Option<&OsString>,
) -> Option<Result<PathBuf, String>> {
    let p = PathBuf::from(value.filter(|v| !v.is_empty())?);
    Some(if p.is_file() {
        Ok(p)
    } else {
        Err(format!("{program} not found at {} ({var})", p.display()))
    })
}

/// The first file `name` in the folders of `path`.
pub(crate) fn in_path(name: &str, path: Option<&OsString>) -> Option<PathBuf> {
    path.into_iter()
        .flat_map(std::env::split_paths)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}
