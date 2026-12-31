// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika import asc`: LTspice schematic to netlist (LoHuWiKa#072, docs/api/import-asc.md).
//! `lohuwika import kicad`: KiCad 10 project to netlist (LoHuWiKa#242, docs/api/import-kicad.md).

use std::io::Write;
use std::path::{Path, PathBuf};

use lohuwika_layout::config::{DEFAULT_NAME, OLD_DEFAULT_NAME};
use lohuwika_spice::import::{build_simulation, ImportOptions};
use lohuwika_spice::netlist::{flatten, read_spice_text, Deck, FlattenOptions, ReadOptions};
use lohuwika_spice::{asc, kicad};

use crate::outputs::Files;
use crate::{boards, usage_error, EXIT_INPUT, EXIT_OK};

pub(crate) fn import_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match args.first().map(String::as_str) {
        Some("asc") => {}
        Some("kicad") => return kicad_command(&args[1..], out, err),
        Some(a) => return usage_error(err, &format!("unknown import format '{a}'")),
        None => return usage_error(err, "import needs a format: asc or kicad"),
    }
    let (mut input, mut output, mut symbols) = (None, None, Vec::new());
    let mut rest = args[1..].iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "-o" | "--output" => match rest.next() {
                Some(file) => output = Some(Path::new(file)),
                None => return usage_error(err, &format!("option {a} needs a file name")),
            },
            "--symbols" => match rest.next() {
                Some(dir) => symbols.push(PathBuf::from(dir)),
                None => return usage_error(err, "option --symbols needs a directory"),
            },
            o if o.starts_with('-') => return usage_error(err, &format!("unknown option '{o}'")),
            _ if input.is_some() => return usage_error(err, "more than one schematic given"),
            _ => input = Some(Path::new(a)),
        }
    }
    let Some(input) = input else {
        return usage_error(err, "import asc needs a schematic");
    };
    let is_asc = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("asc"));
    if output.is_some_and(is_asc) {
        return usage_error(err, "the output is a netlist, not an .asc file");
    }
    let mut files = Files::default().input("the schematic", input);
    if let Some(output) = output {
        files = files.output("-o", output);
    }
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    let imported = match asc::import(input, &symbols) {
        Ok(i) => i,
        Err(e) => {
            let _ = writeln!(err, "error {e}");
            return EXIT_INPUT;
        }
    };
    let place = output.unwrap_or(input);
    let folder = place.parent().unwrap_or(Path::new(""));
    let mut deck = read_spice_text(
        &imported.netlist,
        &folder.to_string_lossy(),
        "netlist",
        &ReadOptions::default(),
    );
    for f in deck.files.iter().skip(1) {
        files = files.input("a file the netlist includes", f);
    }
    files = board_inputs(files, &deck);
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    for w in &imported.warnings {
        let _ = writeln!(err, "warning: {w}");
    }
    boards::add_coils(&mut deck);
    if let Some(problem) = problem(&deck) {
        let _ = writeln!(
            err,
            "warning: lohuwika run does not take the netlist yet: {problem}"
        );
    }
    let Some(output) = output else {
        let _ = out.write_all(imported.netlist.as_bytes());
        return EXIT_OK;
    };
    if let Err(e) = std::fs::write(output, &imported.netlist) {
        let _ = writeln!(err, "error E1104: {}: cannot write: {e}", output.display());
        return EXIT_INPUT;
    }
    EXIT_OK
}

/// The boards of `.board` lines (LoHuWiKa#178) and their configs are inputs.
fn board_inputs(mut files: Files, deck: &Deck) -> Files {
    for b in &deck.boards {
        files = files.input("the board of the netlist", &b.board).config(
            b.config.as_deref(),
            &b.board,
            [DEFAULT_NAME, OLD_DEFAULT_NAME],
        );
    }
    files
}

/// First reason why `lohuwika run` would refuse the netlist.
fn problem(deck: &Deck) -> Option<String> {
    let flat = flatten(deck, &FlattenOptions::default());
    let e = build_simulation(&flat, &ImportOptions::default()).err()?;
    e.to_string().lines().next().map(str::to_owned)
}

/// Endings of KiCad files: the import never writes one (R7).
const KICAD_ENDINGS: [&str; 7] = [
    "kicad_sch",
    "kicad_pro",
    "kicad_pcb",
    "kicad_prl",
    "kicad_sym",
    "kicad_mod",
    "kicad_dru",
];

fn kicad_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let (mut input, mut output) = (None, None);
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "-o" | "--output" => match rest.next() {
                Some(file) => output = Some(Path::new(file)),
                None => return usage_error(err, &format!("option {a} needs a file name")),
            },
            o if o.starts_with('-') => return usage_error(err, &format!("unknown option '{o}'")),
            _ if input.is_some() => return usage_error(err, "more than one project given"),
            _ => input = Some(Path::new(a)),
        }
    }
    let Some(input) = input else {
        return usage_error(err, "import kicad needs a .kicad_pro or .kicad_sch file");
    };
    let ending = |p: &Path, e: &str| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
    if !ending(input, "kicad_pro") && !ending(input, "kicad_sch") {
        return usage_error(err, "import kicad needs a .kicad_pro or .kicad_sch file");
    }
    if output.is_some_and(|o| KICAD_ENDINGS.iter().any(|e| ending(o, e))) {
        return usage_error(err, "the output is a netlist, not a KiCad file");
    }
    let imported = match kicad::import(input, output) {
        Ok(i) => i,
        Err(e) => {
            let _ = writeln!(err, "error {e}");
            return EXIT_INPUT;
        }
    };
    let mut files = Files::default();
    if let Some(output) = output {
        files = files.output("-o", output);
    }
    files = files.input("the project", input);
    for f in imported.files.iter().chain(&imported.board) {
        files = files.input("a file of the project", f);
    }
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    let place = output.unwrap_or(input);
    let folder = place.parent().unwrap_or(Path::new(""));
    let mut deck = read_spice_text(
        &imported.netlist,
        &folder.to_string_lossy(),
        "netlist",
        &ReadOptions::default(),
    );
    for f in deck.files.iter().skip(1) {
        files = files.input("a file the netlist includes", f);
    }
    files = board_inputs(files, &deck);
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    for w in &imported.warnings {
        let _ = writeln!(err, "{w}");
    }
    if let Some(board) = &imported.board {
        match lohuwika_layout::board::read(board) {
            Ok((b, _)) => {
                let footprints: Vec<kicad::Footprint> = b
                    .footprints
                    .iter()
                    .map(|f| {
                        let pads = f.pads.iter().map(|p| (p.number.clone(), p.net.clone()));
                        (f.reference.clone(), pads.collect())
                    })
                    .collect();
                for w in kicad::compare_board(&imported, &footprints) {
                    let _ = writeln!(err, "{w}");
                }
            }
            Err(e) => {
                let _ = writeln!(err, "warning: board not compared: {e}");
            }
        }
    }
    boards::add_coils(&mut deck);
    if let Some(problem) = problem(&deck) {
        let _ = writeln!(
            err,
            "warning: lohuwika run does not take the netlist yet: {problem}"
        );
    }
    let Some(output) = output else {
        let _ = out.write_all(imported.netlist.as_bytes());
        return EXIT_OK;
    };
    if let Err(e) = std::fs::write(output, &imported.netlist) {
        let _ = writeln!(err, "error E1498: {}: cannot write: {e}", output.display());
        return EXIT_INPUT;
    }
    EXIT_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(text: &str) -> Deck {
        read_spice_text(text, ".", "t.cir", &ReadOptions::default())
    }

    #[test]
    fn a_netlist_that_runs_has_no_problem() {
        assert_eq!(
            problem(&deck("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n")),
            None
        );
    }

    #[test]
    fn a_netlist_that_is_refused_gives_one_line() {
        // Two unknown subcircuits, the first in line 3.
        let text = "t\nV1 a 0 1\nX1 a 0 nosuch\nX2 a 0 other\n.tran 1u 1m\n";
        let got = problem(&deck(text)).expect("problem");
        assert!(got.starts_with("t.cir:3:") && got.contains("x1"), "{got}");
        assert!(!got.contains('\n'), "{got}");
    }
}
