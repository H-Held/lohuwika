// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! lohuwika-libcheck: validator for LoHuWiKa part libraries.
//!
//! Exit codes: 0 no errors (warnings allowed unless --deny-warnings),
//! 1 errors found (or warnings with --deny-warnings), 2 usage error,
//! 3 output error (merge could not write its output).

mod check;
mod cli;
mod docs;
mod info;
mod list;
mod merge;
mod points;

use std::process::ExitCode;

use cli::{err, out, usage_error, EXIT_OK, EXIT_USAGE, USAGE, VERSION};

/// Runs one command line (without the program name). Returns the exit code.
pub fn run(args: &[String]) -> i32 {
    let Some(cmd) = args.first() else {
        err(USAGE);
        return EXIT_USAGE;
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "--help" | "-h" | "help" => {
            out(USAGE);
            EXIT_OK
        }
        "--version" => {
            out(&format!(
                "lohuwika-libcheck {VERSION} (library format 0.1)\n"
            ));
            EXIT_OK
        }
        "check" => check::cmd_check(rest),
        "explain" => info::cmd_explain(rest),
        "codes" => info::cmd_codes(rest),
        "list" => list::cmd_list(rest),
        "merge" => merge::cmd_merge(rest),
        "selftest" => info::cmd_selftest(),
        other => {
            let commands = ["check", "explain", "codes", "list", "merge", "selftest"];
            let s = lohuwika_libformat::util::suggest(other, &commands);
            let did = if s.is_empty() {
                String::new()
            } else {
                format!("; did you mean `{s}`?")
            };
            usage_error(&format!("unknown command `{other}`{did}"))
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let code = run(&args);
    ExitCode::from(u8::try_from(code).unwrap_or(EXIT_USAGE as u8))
}
