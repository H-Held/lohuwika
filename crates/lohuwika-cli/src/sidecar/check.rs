// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika check-project <project> [--library <dir>]... [--json]` (LoHuWiKa#335): every check
//! of `run` and `test` on the project file, its netlist and the library, without a simulation.
//! All problems, not only the first. Writes no file. Docs: `docs/api/project.md`.

use std::io::Write;
use std::path::Path;

use lohuwika_libformat::toml::Data;
use lohuwika_spice::import::{build_simulation, ImportOptions, Simulation};
use lohuwika_spice::netlist::{
    flatten, flatten_with_parts, step_sweep, tolerance_errors, with_project_lines, FlattenOptions,
};
use lohuwika_spice::parts::{build_simulation_with_parts, BuildError, PartLibrary};

use super::{Problem, Sidecar};
use crate::pdf_report::project;
use crate::test_cmd::{self, Spec};
use crate::{boards, report, step_cmd, usage_error, EXIT_INPUT, EXIT_OK};

/// Version of the JSON answer.
pub(crate) const PROJECT_CHECK_VERSION: &str = "1.0";

#[derive(Default)]
struct Options {
    project: String,
    libraries: Vec<String>,
    json: bool,
}

fn parse_args(args: &[String], err: &mut dyn Write) -> Result<Options, i32> {
    let mut o = Options::default();
    let mut k = 0;
    while k < args.len() {
        let a = args[k].as_str();
        match a {
            "--library" => {
                let Some(dir) = args.get(k + 1) else {
                    return Err(usage_error(err, "option --library needs a directory"));
                };
                o.libraries.push(dir.clone());
                k += 1;
            }
            "--json" => o.json = true,
            _ if a.starts_with('-') => {
                return Err(usage_error(err, &format!("unknown option '{a}'")))
            }
            _ if o.project.is_empty() => o.project = a.to_owned(),
            _ => return Err(usage_error(err, "more than one project given")),
        }
        k += 1;
    }
    if o.project.is_empty() {
        return Err(usage_error(
            err,
            "check-project needs a project file or folder",
        ));
    }
    Ok(o)
}

/// A problem without a place.
fn plain(code: &str, message: String) -> Problem {
    Problem {
        code: code.to_owned(),
        message,
        file: String::new(),
        line: 0,
        col: 0,
        key: String::new(),
    }
}

/// `error <code>: <message>` of a [`crate::pdf_report::Failure`] line as a problem.
fn of_failure(line: &str) -> Problem {
    let rest = line
        .trim_start_matches("lohuwika: ")
        .trim_start_matches("error ");
    match rest.split_once(": ") {
        Some((code, message)) if code.len() == 5 => plain(code, message.to_owned()),
        _ => plain(report::INPUT, rest.to_owned()),
    }
}

/// Problems of building the simulation of the deck read under the project lines.
fn build(
    netlist: &str,
    library: Option<&PartLibrary>,
    opt: &ImportOptions,
    sidecar: &Sidecar,
    problems: &mut Vec<Problem>,
) -> Option<Simulation> {
    let deck = boards::read(netlist);
    let key_of_line = |file: &str, line: usize| {
        (1..200)
            .map(|col| sidecar.key_at(file, line, col))
            .find(|k| !k.is_empty())
            .unwrap_or_default()
    };
    match step_sweep(&deck) {
        Err(e) => problems.push(Problem {
            code: e.code.to_owned(),
            message: e.message.clone(),
            key: sidecar.key_at(&e.loc.file, e.loc.line, e.loc.col),
            file: e.loc.file.clone(),
            line: e.loc.line,
            col: e.loc.col,
        }),
        Ok(Some(sweep)) => {
            if let Some((loc, message)) = step_cmd::unknown_parameter(&deck, &sweep) {
                problems.push(Problem {
                    code: "E1051".to_owned(),
                    message,
                    key: sidecar.key_at(&loc.file, loc.line, loc.col),
                    file: loc.file.clone(),
                    line: loc.line,
                    col: loc.col,
                });
            }
        }
        Ok(None) => {}
    }
    let flat = if library.is_some() {
        flatten_with_parts(&deck, &FlattenOptions::default())
    } else {
        flatten(&deck, &FlattenOptions::default())
    };
    if flat.directives.iter().any(|d| d.name == ".tol") {
        for e in tolerance_errors(&flat, library) {
            problems.push(Problem {
                code: e.code.to_owned(),
                message: e.message.clone(),
                key: sidecar.key_at(&e.loc.file, e.loc.line, e.loc.col),
                file: e.loc.file.clone(),
                line: e.loc.line,
                col: e.loc.col,
            });
        }
    }
    let diagnostics = |e: &lohuwika_spice::import::ImportError, problems: &mut Vec<Problem>| {
        let mut any = false;
        for d in e.diagnostics() {
            let (code, text) = report::diagnostic(d);
            let place = format!("{}:{}: ", d.file, d.line);
            let text = text
                .strip_prefix(&place)
                .map_or(text.clone(), str::to_owned);
            problems.push(Problem {
                code,
                message: text,
                key: key_of_line(&d.file, d.line),
                file: d.file.clone(),
                line: d.line,
                col: 0,
            });
            any = true;
        }
        if !any {
            problems.push(plain(report::INPUT, e.to_string()));
        }
    };
    match library {
        Some(l) => match build_simulation_with_parts(&flat, l, opt) {
            Ok(s) => Some(s),
            Err(BuildError::Parts(errors)) => {
                for e in &errors {
                    let key = sidecar.key_at(&e.file, e.line, e.col);
                    problems.push(Problem::of_part(e, &key));
                }
                None
            }
            Err(BuildError::Import(e)) => {
                diagnostics(&e, problems);
                None
            }
        },
        None => match build_simulation(&flat, opt) {
            Ok(s) => Some(s),
            Err(e) => {
                diagnostics(&e, problems);
                None
            }
        },
    }
}

/// Probes of the test `spec` (number `index`) against the columns of `simulation`.
fn probes(
    file: &str,
    index: usize,
    spec: &Spec,
    simulation: &mut Simulation,
    devices: &[String],
    problems: &mut Vec<Problem>,
) {
    let problem = |j: usize, e: &test_cmd::Expect, code: &str, message: String| Problem {
        code: code.to_owned(),
        message,
        file: file.to_owned(),
        line: e.line,
        col: e.col,
        key: format!("tests[{index}].expect[{j}].probe"),
    };
    for (j, e) in spec.expect.iter().enumerate() {
        if let Some(pin) = test_cmd::pin_current(e, devices) {
            if let Err(p) = simulation.add_pin_current(&pin) {
                problems.push(problem(j, e, p.code, p.message.clone()));
            }
        }
    }
    let (names, _) = simulation.shown_columns();
    for (j, e) in spec.expect.iter().enumerate() {
        if let Some(text) = test_cmd::unknown_device(e, devices) {
            problems.push(problem(j, e, "E1440", format!("invalid test: {text}")));
            continue;
        }
        if test_cmd::column(&names, e, devices).is_none() {
            let text = format!("unknown probe '{}' in test '{}'", e.probe, spec.name);
            problems.push(problem(j, e, "E1442", text));
            continue;
        }
        let name = test_cmd::column_name(e, devices);
        let unit = simulation.parts.as_ref().and_then(|v| v.signal_unit(&name));
        if let Some(text) = test_cmd::unit_problem(e, unit.unwrap_or("1"), &spec.name) {
            let text = text.trim_start_matches("E1525 ").to_owned();
            problems.push(problem(j, e, "E1525", text));
        }
    }
}

/// All problems of the project `arg`, and the project file when there is one.
fn check(arg: &str, libraries: &[String]) -> (Option<String>, Vec<Problem>) {
    let mut problems = Vec::new();
    let p = match project::load(arg) {
        Ok(p) => p,
        Err(f) => return (None, f.lines.iter().map(|l| of_failure(l)).collect()),
    };
    let Some(file) = p.file.clone() else {
        let text = format!(
            "cannot read project '{arg}': no project file (*{})",
            project::PROJECT_SUFFIX
        );
        return (None, vec![plain("E1303", text)]);
    };
    let shown = file.display().to_string();
    let doc = match super::parse(&file) {
        Ok(d) => d,
        Err(p) => return (Some(shown), vec![p]),
    };
    let mut specs: Vec<Spec> = Vec::new();
    let mut indices = Vec::new();
    if let Some(e) = doc.entry("tests") {
        match &e.value.data {
            Data::Array(items) => {
                for (i, n) in items.iter().enumerate() {
                    match test_cmd::read_test(&file, n, &specs) {
                        Ok(s) => {
                            specs.push(s);
                            indices.push(i);
                        }
                        Err(inv) => problems.push(Problem {
                            code: "E1440".to_owned(),
                            message: format!("invalid test: {}", inv.problem),
                            file: shown.clone(),
                            line: inv.line,
                            col: 0,
                            key: format!("tests[{i}]"),
                        }),
                    }
                }
            }
            _ => problems.push(Problem {
                code: "E1440".to_owned(),
                message: "invalid test: tests must be [[tests]] tables".to_owned(),
                file: shown.clone(),
                line: e.key_span.start.line,
                col: e.key_span.start.col,
                key: "tests".to_owned(),
            }),
        }
    }
    let library = super::library(libraries, &mut problems);
    let needs = ["tests", "devices", "sweep", "tolerance"]
        .iter()
        .any(|k| doc.contains(k));
    let netlist = p.netlist.clone().filter(|_| needs);
    if needs && netlist.is_none() {
        let text = format!(
            "invalid project file {shown}:1: no netlist; [[tests]], [[devices]], [[sweep]] and [tolerance] need the key netlist"
        );
        problems.push(plain("E1304", text));
    }
    let readable = netlist.as_deref().is_some_and(Path::is_file);
    if let (Some(n), false) = (&netlist, readable) {
        let line = doc.entry("netlist").map_or(0, |e| e.key_span.start.line);
        problems.push(Problem {
            code: report::INPUT.to_owned(),
            message: format!("cannot read '{}'", n.display()),
            file: shown.clone(),
            line,
            col: 0,
            key: "netlist".to_owned(),
        });
    }
    let stimuli: Vec<_> = specs.iter().flat_map(|s| s.stimulus.clone()).collect();
    let netlist = netlist.filter(|_| readable);
    let read = super::read(
        &file,
        &doc,
        netlist.as_deref(),
        library.as_ref(),
        !libraries.is_empty(),
        &stimuli,
    );
    let sidecar = match read {
        Ok(s) => s,
        Err(more) => {
            problems.extend(more);
            return (Some(shown), dedup(problems));
        }
    };
    let Some(netlist) = netlist else {
        return (Some(shown), dedup(problems));
    };
    let path = netlist.display().to_string();
    let devices: Vec<String> = sidecar.devices.iter().map(|d| d.name.clone()).collect();
    if sidecar.adds_lines() {
        with_project_lines(sidecar.lines(&path, None), || {
            build(
                &path,
                library.as_ref(),
                &ImportOptions::default(),
                &sidecar,
                &mut problems,
            )
        });
    }
    if !specs.is_empty() {
        let own = step_sweep(&boards::read(&path));
        if let Ok(Some(sweep)) = own {
            let loc = &sweep.locs[0];
            problems.push(Problem {
                code: report::INPUT.to_owned(),
                message: format!(
                    ".step in line {}: lohuwika test does not run steps; use lohuwika run with .check",
                    loc.line
                ),
                file: loc.file.clone(),
                line: loc.line,
                col: loc.col,
                key: String::new(),
            });
        }
    }
    for (spec, index) in specs.iter().zip(indices) {
        let opt = ImportOptions {
            stop: Some(spec.stop),
            ..ImportOptions::default()
        };
        let lines = sidecar.lines(&path, Some(&spec.name));
        let mut found = Vec::new();
        let simulation = with_project_lines(lines, || {
            build(&path, library.as_ref(), &opt, &sidecar, &mut found)
        });
        problems.extend(found);
        if let Some(mut s) = simulation {
            probes(&shown, index, spec, &mut s, &devices, &mut problems);
        }
    }
    (Some(shown), dedup(problems))
}

/// Each problem once, in the order found.
fn dedup(problems: Vec<Problem>) -> Vec<Problem> {
    let mut out: Vec<Problem> = Vec::with_capacity(problems.len());
    for p in problems {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// The `check-project` command.
pub(crate) fn check_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let o = match parse_args(args, err) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let (file, problems) = check(&o.project, &o.libraries);
    if o.json {
        let list: Vec<serde_json::Value> = problems
            .iter()
            .map(|p| {
                serde_json::json!({
                    "code": p.code,
                    "message": p.message,
                    "file": p.file,
                    "line": p.line,
                    "key": p.key,
                })
            })
            .collect();
        let json = serde_json::json!({
            "project_check_version": PROJECT_CHECK_VERSION,
            "project_format": super::PROJECT_FORMAT,
            "project": file.unwrap_or_else(|| o.project.clone()),
            "errors": list,
        });
        let _ = writeln!(out, "{json}");
    } else {
        for p in &problems {
            let _ = writeln!(out, "{}", p.text());
        }
        match problems.len() {
            0 => {
                let _ = writeln!(out, "check-project: ok");
            }
            1 => {
                let _ = writeln!(out, "check-project: 1 error");
            }
            n => {
                let _ = writeln!(out, "check-project: {n} errors");
            }
        }
    }
    if problems.is_empty() {
        EXIT_OK
    } else {
        EXIT_INPUT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn a_failure_line_gives_code_and_message() {
        let p = of_failure("lohuwika: error E1303: cannot read project 'p': gone");
        assert_eq!(
            p,
            plain("E1303", "cannot read project 'p': gone".to_owned())
        );
    }

    #[test]
    fn a_failure_line_without_a_code_is_an_input_error() {
        for (line, text) in [
            ("lohuwika: disk full: x", "disk full: x"),
            ("no colon here", "no colon here"),
        ] {
            assert_eq!(
                of_failure(line),
                plain(report::INPUT, text.to_owned()),
                "{line}"
            );
        }
    }

    #[test]
    fn a_repeated_problem_is_kept_once_in_the_order_found() {
        let (a, b) = (plain("E1", "a".to_owned()), plain("E1", "b".to_owned()));
        let list = vec![b.clone(), a.clone(), b.clone(), a.clone()];
        assert_eq!(dedup(list), [b, a]);
    }

    #[test]
    fn options_and_the_project_are_read_in_any_order() {
        let line = args(&["--library", "a", "p", "--json", "--library", "b"]);
        let o = parse_args(&line, &mut Vec::new()).ok().expect("valid");
        assert_eq!((o.project.as_str(), o.json), ("p", true));
        assert_eq!(o.libraries, ["a", "b"]);
    }

    #[test]
    fn a_call_without_a_project_is_refused() {
        let mut err = Vec::new();
        let code = parse_args(&args(&["--json"]), &mut err).err();
        assert_eq!(code, Some(crate::EXIT_USAGE));
        let text = String::from_utf8(err).expect("text");
        assert!(
            text.starts_with("lohuwika: error: check-project needs a project file or folder\n"),
            "{text}"
        );
    }
}
