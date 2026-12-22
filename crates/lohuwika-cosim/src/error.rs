// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Errors of a co-simulation run: codes E1020 to E1029 (`docs/api/cosim.md`).

/// Error of a co-simulation run, shown as `error <code>: <text>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CosimError {
    pub code: &'static str,
    pub text: String,
}

impl CosimError {
    #[must_use]
    pub fn new(code: &'static str, text: impl Into<String>) -> Self {
        Self {
            code,
            text: text.into(),
        }
    }

    /// The run stopped after it started: the samples up to `t_acc` are valid and are
    /// written with the line `# stopped at <t> s`.
    #[must_use]
    pub fn keeps_samples(&self) -> bool {
        matches!(self.code, "E1022" | "E1023" | "E1028" | "E1013")
    }
}

impl std::fmt::Display for CosimError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "error {}: {}", self.code, self.text)
    }
}

/// Text of `e` on one line: Windows breaks long texts itself, for example the German one of
/// error 10053 (LoHuWiKa#244). A text without line break stays as it is.
pub(crate) fn io_text(e: &std::io::Error) -> String {
    let text = e.to_string();
    if text.contains(['\r', '\n']) {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::io_text;
    use std::io::Error;

    // 244 C1.
    #[test]
    fn io_text_puts_a_broken_text_on_one_line() {
        let e = Error::other(
            "Eine bestehende Verbindung wurde softwaregesteuert\r\ndurch den \
             Hostcomputer abgebrochen. (os error 10053)",
        );
        assert_eq!(
            io_text(&e),
            "Eine bestehende Verbindung wurde softwaregesteuert durch den Hostcomputer \
             abgebrochen. (os error 10053)"
        );
        assert_eq!(io_text(&Error::other("a \n\n b\n")), "a b");
    }

    // 244 C2 (negative): nothing to change.
    #[test]
    fn io_text_keeps_a_text_without_line_break() {
        for text in ["Broken pipe (os error 32)", "two  spaces ", ""] {
            assert_eq!(io_text(&Error::other(text)), text);
        }
    }
}
