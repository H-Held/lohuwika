// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Part libraries on the command line (LoHuWiKa#010): `lohuwika run --library <dir>` and
//! `lohuwika library-test <dir> [--part <id>]`, `docs/api/library.md`.

use std::io::Write;

use lohuwika_spice::import::{ImportOptions, Simulation};
use lohuwika_spice::netlist::FlatNetlist;
use lohuwika_spice::parts::bench::{run_tests, Outcome};
use lohuwika_spice::parts::{build_simulation_with_parts, BuildError, PartError, PartLibrary};

use crate::{boards, report, usage_error, RunOutcome, EXIT_INPUT, EXIT_OK};

/// Print part errors; the outcome with their codes for the report files.
fn stop(errors: &[PartError], err: &mut dyn Write) -> RunOutcome {
    let mut coded = Vec::new();
    for e in errors {
        let line = e.to_string();
        let _ = writeln!(err, "{line}");
        let text = line.replacen(&format!("error[{}]: ", e.code), "", 1);
        coded.push((e.code.clone(), text));
    }
    RunOutcome::failed(coded)
}

/// The part libraries `dirs`. A library with any error is not used: nothing runs with a part
/// that failed its validation.
pub(crate) fn load(dirs: &[String], err: &mut dyn Write) -> Result<PartLibrary, RunOutcome> {
    let library = PartLibrary::load(dirs).map_err(|e| stop(&e, err))?;
    let mut errors: Vec<PartError> = library.errors().cloned().collect();
    if !errors.is_empty() {
        errors.push(PartError {
            code: "E0207".to_owned(),
            file: String::new(),
            line: 0,
            col: 0,
            message: format!(
                "{}: library fails validation ({} error{})",
                dirs.join(", "),
                errors.len(),
                if errors.len() == 1 { "" } else { "s" }
            ),
        });
        return Err(stop(&errors, err));
    }
    Ok(library)
}

/// The simulation of `netlist` with the part libraries `dirs` (see [`load`]).
pub(crate) fn build(
    netlist: &str,
    dirs: &[String],
    opt: &ImportOptions,
    err: &mut dyn Write,
) -> Result<Simulation, RunOutcome> {
    let library = load(dirs, err)?;
    let flat = opt.flatten(&boards::read(netlist), true, &[]);
    from_flat(&flat, &library, opt, err)
}

/// The simulation of a netlist flattened with parts, with `library`.
pub(crate) fn from_flat(
    flat: &FlatNetlist,
    library: &PartLibrary,
    opt: &ImportOptions,
    err: &mut dyn Write,
) -> Result<Simulation, RunOutcome> {
    match build_simulation_with_parts(flat, library, opt) {
        Ok(s) => Ok(s),
        Err(BuildError::Parts(e)) => Err(stop(&e, err)),
        Err(BuildError::Import(e)) => {
            let mut errors = Vec::new();
            for d in e.diagnostics() {
                let _ = writeln!(err, "{}", d.format());
                errors.push(report::diagnostic(d));
            }
            Err(RunOutcome::failed(errors))
        }
    }
}

/// `lohuwika library-test <dir> [--part <id>]`: one line per test on `out`.
pub(crate) fn library_test_command(
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut dir = None;
    let mut part: Option<&String> = None;
    let mut k = 0;
    while let Some(a) = args.get(k) {
        if a == "--part" {
            k += 1;
            if part.is_some() {
                return usage_error(err, "option --part given twice");
            }
            part = args.get(k);
            if part.is_none() {
                return usage_error(err, "option --part needs a part id");
            }
        } else if a.starts_with('-') {
            return usage_error(err, &format!("unknown option '{a}'"));
        } else if dir.is_none() {
            dir = Some(a);
        } else {
            return usage_error(err, "more than one library directory given");
        }
        k += 1;
    }
    let Some(dir) = dir else {
        return usage_error(err, "library-test needs a library directory");
    };
    let library = match PartLibrary::load(&[dir]) {
        Ok(l) => l,
        Err(e) => return stop(&e, err).code,
    };
    let results = run_tests(&library, part.map(String::as_str));
    if let (Some(id), true) = (part, results.is_empty()) {
        let _ = writeln!(err, "error[E0200]: unknown part '{id}'");
        return EXIT_INPUT;
    }
    let (mut pass, mut fail, mut skip, mut without) = (0, 0, 0, 0);
    for r in &results {
        match &r.outcome {
            Outcome::Pass => {
                pass += 1;
                let _ = writeln!(out, "PASS {} {}", r.part, r.test);
            }
            Outcome::Skip { what, ticket } => {
                skip += 1;
                let _ = writeln!(out, "SKIP {} {what} needs {ticket}", r.part);
            }
            Outcome::NoTests => {
                without += 1;
                let _ = writeln!(out, "NONE {} has no reference test", r.part);
            }
            Outcome::Fail(errors) => {
                fail += 1;
                for e in errors {
                    let _ = writeln!(out, "{e}");
                }
            }
        }
    }
    let _ = writeln!(
        out,
        "library-test: {pass} passed, {fail} failed, {skip} parts skipped, \
         {without} parts without test"
    );
    if fail > 0 {
        EXIT_INPUT
    } else {
        EXIT_OK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> (i32, String) {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let mut err = Vec::new();
        let code = library_test_command(&args, &mut Vec::new(), &mut err);
        (code, String::from_utf8(err).expect("text"))
    }

    #[test]
    fn the_part_of_a_library_test_is_given_once() {
        let text =
            |what: &str| format!("lohuwika: error: {what}\nRun 'lohuwika --help' for usage.\n");
        let twice = run(&["--part", "a", "--part", "b"]);
        assert_eq!(twice, (2, text("option --part given twice")));
        // Once: the options pass, only the directory is missing.
        let once = run(&["--part", "a"]);
        assert_eq!(once, (2, text("library-test needs a library directory")));
    }
}
