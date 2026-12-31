// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Path helpers that mirror the `std::filesystem` operations used by the
//! reference tool, on forward-slash strings (display form).

use std::path::{Path, PathBuf};

/// Lexical normalisation of a forward-slash path (no file system access):
/// removes `.` and empty segments and resolves `..` where possible.
pub fn lexically_normal(p: &str) -> String {
    let rooted = p.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => match parts.last() {
                Some(last) if *last != ".." => {
                    parts.pop();
                }
                _ if rooted => {}
                _ => parts.push(".."),
            },
            s => parts.push(s),
        }
    }
    let body = parts.join("/");
    match (rooted, body.is_empty()) {
        (true, _) => format!("/{body}"),
        (false, true) => ".".to_string(),
        (false, false) => body,
    }
}

/// `base / rel` in display form, lexically normalised, with forward slashes.
pub fn join_display(base: &str, rel: &str) -> String {
    let joined = if base.is_empty() {
        rel.to_string()
    } else {
        format!("{base}/{rel}")
    };
    crate::util::display_path(&lexically_normal(&joined.replace('\\', "/")))
}

/// Parent directory of a display path ("" when there is none).
pub fn parent_display(p: &str) -> String {
    let p = p.replace('\\', "/");
    let trimmed = p.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) => "/".to_string(),
        Some(i) => trimmed[..i].to_string(),
        None => String::new(),
    }
}

/// Parent directory of a file system path; "." when empty.
pub fn parent_dir(p: &str) -> String {
    match Path::new(p).parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_string_lossy().into_owned(),
        _ => ".".to_string(),
    }
}

/// A key for comparing paths: the canonical absolute path when it exists.
pub fn canonical_key(p: &str) -> String {
    match std::fs::canonicalize(p) {
        Ok(c) => c.to_string_lossy().replace('\\', "/"),
        Err(_) => match std::path::absolute(Path::new(p)) {
            Ok(a) => lexically_normal(&a.to_string_lossy().replace('\\', "/")),
            Err(_) => lexically_normal(&p.replace('\\', "/")),
        },
    }
}

/// `dir / rel` as a file system path.
pub fn fs_join(dir: &str, rel: &str) -> PathBuf {
    if dir.is_empty() {
        PathBuf::from(rel)
    } else {
        Path::new(dir).join(rel)
    }
}

/// True if the path names an existing regular file (links followed).
pub fn is_file(p: &Path) -> bool {
    p.is_file()
}

/// True if the path names an existing directory (links followed).
pub fn is_dir(p: &Path) -> bool {
    p.is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_paths() {
        assert_eq!(lexically_normal("a/./b/../c"), "a/c");
        assert_eq!(lexically_normal("./x"), "x");
        assert_eq!(lexically_normal("../x"), "../x");
        assert_eq!(lexically_normal(""), ".");
        assert_eq!(join_display("tests/a", "../b/c.toml"), "tests/b/c.toml");
        assert_eq!(join_display("", "x.toml"), "x.toml");
        assert_eq!(parent_display("tests/a/library.toml"), "tests/a");
        assert_eq!(parent_display("library.toml"), "");
    }

    #[test]
    fn dot_dot_does_not_remove_a_leading_dot_dot_or_the_root() {
        for (path, want) in [
            ("a/../..", ".."),
            ("../../a", "../../a"),
            ("/../x", "/x"),
            ("/..", "/"),
            ("a//b/", "a/b"),
        ] {
            assert_eq!(lexically_normal(path), want, "{path}");
        }
        assert_eq!(parent_display("/x"), "/");
    }
}
