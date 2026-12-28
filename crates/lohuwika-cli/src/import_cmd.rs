// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika import asc`: LTspice schematic to netlist (LoHuWiKa#072, docs/api/import-asc.md).

use std::io::Write;
use std::path::{Path, PathBuf};

use lohuwika_layout::config::{DEFAULT_NAME, OLD_DEFAULT_NAME};
use lohuwika_spice::asc;
use lohuwika_spice::import::{build_simulation, ImportOptions};
use lohuwika_spice::netlist::{flatten, read_spice_text, Deck, FlattenOptions, ReadOptions};

use crate::outputs::Files;
use crate::{boards, usage_error, EXIT_INPUT, EXIT_OK};

pub(crate) fn import_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match args.first().map(String::as_str) {
        Some("asc") => {}
        Some(a) => return usage_error(err, &format!("unknown import format '{a}'")),
        None => return usage_error(err, "import needs a format: asc"),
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
    for b in &deck.boards {
        files = files.input("the board of the netlist", &b.board).config(
            b.config.as_deref(),
            &b.board,
            [DEFAULT_NAME, OLD_DEFAULT_NAME],
        );
    }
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

/// First reason why `lohuwika run` would refuse the netlist.
fn problem(deck: &Deck) -> Option<String> {
    let flat = flatten(deck, &FlattenOptions::default());
    let e = build_simulation(&flat, &ImportOptions::default()).err()?;
    e.to_string().lines().next().map(str::to_owned)
}
