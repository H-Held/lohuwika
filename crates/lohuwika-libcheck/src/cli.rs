// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Command line options, usage text and output helpers.

use std::io::Write;

/// Exit code: no errors.
pub const EXIT_OK: i32 = 0;
/// Exit code: errors found (or warnings with --deny-warnings).
pub const EXIT_ERRORS: i32 = 1;
/// Exit code: usage error.
pub const EXIT_USAGE: i32 = 2;
/// Exit code: the merge output could not be written.
pub const EXIT_OUTPUT: i32 = 3;

/// Version string of the tool.
pub const VERSION: &str = "0.1.0";

/// Usage text, printed by `--help` (stdout) and on usage errors (stderr).
pub const USAGE: &str =
    "lohuwika-libcheck 0.1.0 - validator for LoHuWiKa part libraries (format 0.1)

Usage:
  lohuwika-libcheck check [options] <path>...
      Check part files, directories or library manifests (library.toml).
      A directory with a library.toml is checked as a library; otherwise
      every .toml file below it is checked.
  lohuwika-libcheck check --datasheet-points <csv> <part.toml>
      Fit r_th and c_th of a fuse part to own points of its time-current
      curve (columns multiple_in,t_blow_s) and print them. No file changes.
  lohuwika-libcheck list [--format=text|json] <path>...
      List id, category and name of all parts of libraries or part files.
  lohuwika-libcheck explain <code>
      Print the long explanation of a diagnostic code, e.g. E0004.
  lohuwika-libcheck codes [--format=text|json]
      List all diagnostic codes.
  lohuwika-libcheck merge [options] -o <dir> <library.toml>...
      Merge libraries (later ones take precedence only through
      [[overrides]]) and write the result to <dir>.
  lohuwika-libcheck selftest
      Check that every diagnostic code has an explanation.

Options:
  --format=text|json      output format of diagnostics (default text)
  --deny-warnings         treat warnings as errors for the exit code
  --on-conflict=error|first|last   merge only: how to resolve a part id
                          defined differently by two libraries (default error)
  --force                 merge only: replace files in the output directory
  -o <dir>                merge only: output directory
  --help, --version

Exit codes: 0 ok, 1 errors found, 2 usage error, 3 output could not be written.
";

/// Bytes as the console stream of the reference tool writes them. Its C++
/// streams are in text mode, so on Windows every LF becomes CRLF; elsewhere
/// the bytes are unchanged. Files are written unchanged.
fn console_bytes(b: &[u8]) -> Vec<u8> {
    if cfg!(windows) {
        let mut o = Vec::with_capacity(b.len() + b.len() / 16);
        for &c in b {
            if c == b'\n' {
                o.push(b'\r');
            }
            o.push(c);
        }
        o
    } else {
        b.to_vec()
    }
}

/// Writes to stdout. Write errors are ignored: the tool reports its results
/// on the streams and the exit code, not through a failing write.
pub fn out(s: &str) {
    out_bytes(s.as_bytes());
}

/// Writes raw bytes to stdout (text mode rules, see [`console_bytes`]).
pub fn out_bytes(b: &[u8]) {
    let mut o = std::io::stdout().lock();
    let _ = o.write_all(&console_bytes(b));
    let _ = o.flush();
}

/// Writes to stderr (text mode rules, see [`console_bytes`]).
pub fn err(s: &str) {
    let mut o = std::io::stderr().lock();
    let _ = o.write_all(&console_bytes(s.as_bytes()));
    let _ = o.flush();
}

/// Prints a usage error and returns its exit code.
pub fn usage_error(msg: &str) -> i32 {
    err(&format!(
        "lohuwika-libcheck: {msg}\n\nRun `lohuwika-libcheck --help` for usage.\n"
    ));
    EXIT_USAGE
}

/// Parsed options of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// "text" or "json".
    pub format: String,
    pub deny_warnings: bool,
    /// "error", "first" or "last" (merge only).
    pub on_conflict: String,
    pub force: bool,
    /// Output directory (merge only); empty if not given.
    pub out: String,
    /// Positional arguments.
    pub paths: Vec<String>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            format: "text".to_string(),
            deny_warnings: false,
            on_conflict: "error".to_string(),
            force: false,
            out: String::new(),
            paths: Vec::new(),
        }
    }
}

/// Parses the options of a command. `merge` enables the merge-only options.
pub fn parse_options(args: &[String], merge: bool) -> Result<Options, String> {
    let mut o = Options::default();
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        if let Some(f) = a.strip_prefix("--format=") {
            o.format = f.to_string();
            if o.format != "text" && o.format != "json" {
                return Err(format!("unknown format `{}` (use text or json)", o.format));
            }
        } else if a == "--deny-warnings" {
            o.deny_warnings = true;
        } else if merge && a.starts_with("--on-conflict=") {
            o.on_conflict = a["--on-conflict=".len()..].to_string();
            if !matches!(o.on_conflict.as_str(), "error" | "first" | "last") {
                return Err(format!(
                    "unknown --on-conflict value `{}` (use error, first or last)",
                    o.on_conflict
                ));
            }
        } else if merge && a == "--force" {
            o.force = true;
        } else if merge && a == "-o" {
            if i + 1 >= args.len() {
                return Err("-o needs a directory".to_string());
            }
            i += 1;
            o.out = args[i].clone();
        } else if a.starts_with('-') && a != "-" {
            return Err(format!("unknown option `{a}`"));
        } else {
            o.paths.push(args[i].clone());
        }
        i += 1;
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], merge: bool) -> Result<Options, String> {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        parse_options(&args, merge)
    }

    #[test]
    fn merge_reads_its_own_options() {
        let o = parse(
            &["--force", "--on-conflict=last", "-o", "d", "a", "-"],
            true,
        );
        let want = Options {
            on_conflict: "last".to_owned(),
            force: true,
            out: "d".to_owned(),
            paths: vec!["a".to_owned(), "-".to_owned()],
            ..Options::default()
        };
        assert_eq!(o, Ok(want));
    }

    #[test]
    fn check_does_not_know_the_merge_options() {
        for a in ["--force", "--on-conflict=last", "-o"] {
            assert_eq!(
                parse(&[a], false),
                Err(format!("unknown option `{a}`")),
                "{a}"
            );
        }
    }

    #[test]
    fn a_wrong_merge_value_is_named() {
        assert_eq!(
            parse(&["--on-conflict=both"], true),
            Err("unknown --on-conflict value `both` (use error, first or last)".to_owned())
        );
        assert_eq!(parse(&["-o"], true), Err("-o needs a directory".to_owned()));
    }

    #[test]
    fn console_line_ends_follow_the_system() {
        let want: &[u8] = if cfg!(windows) { b"a\r\nb" } else { b"a\nb" };
        assert_eq!(console_bytes(b"a\nb"), want);
        assert_eq!(console_bytes(b"a"), b"a");
    }
}
