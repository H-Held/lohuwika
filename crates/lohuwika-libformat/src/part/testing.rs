// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Helpers of the part checker tests: a valid part, changed, then checked.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::diag::{Diagnostics, Severity};

/// The smallest valid part: two pins `p` and `n`, parameter `resistance`, one test.
pub(crate) const PART: &str = include_str!("../../../../library/tests/valid/part_minimal.toml");

/// `PART` with `from` replaced once by `to`.
pub(crate) fn changed(from: &str, to: &str) -> String {
    changed_in(PART, from, to)
}

/// The part `base` with `from` replaced once by `to`.
pub(crate) fn changed_in(base: &str, from: &str, to: &str) -> String {
    let text = base.replace("\r\n", "\n");
    assert!(text.contains(from), "{from:?} is not in the part");
    text.replacen(from, to, 1)
}

/// `PART` with `tail` at its end.
pub(crate) fn with(tail: &str) -> String {
    format!("{}\n{tail}", PART.replace("\r\n", "\n"))
}

/// `(code, message)` of every error of the part `text`.
pub(crate) fn errors(text: &str) -> Vec<(String, String)> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("lohuwika-part-{}-{n}.toml", std::process::id());
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, text).expect("write part");
    let mut d = Diagnostics::new();
    super::check_part_file(&path.to_string_lossy(), "part.toml", &mut d);
    std::fs::remove_file(&path).expect("remove part");
    d.items()
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| (i.code.to_string(), i.message.clone()))
        .collect()
}

/// The part `text` has exactly this error.
#[track_caller]
pub(crate) fn one_error(text: &str, code: &str, message: &str) {
    assert_eq!(errors(text), [(code.to_string(), message.to_string())]);
}

#[track_caller]
pub(crate) fn valid(text: &str) {
    assert_eq!(errors(text), []);
}
