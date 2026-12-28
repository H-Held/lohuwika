// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LTspice schematics (`.asc`) as netlists (LoHuWiKa#072, docs/api/import-asc.md).
//!
//! ```no_run
//! use lohuwika_spice::asc::import;
//! let r = import("rc.asc".as_ref(), &[])?;
//! print!("{}", r.netlist);
//! # Ok::<(), lohuwika_spice::asc::AscError>(())
//! ```

mod directive;
mod element;
mod models;
mod read;
mod symbol;
mod value;
mod wires;

use std::path::{Path, PathBuf};

pub(crate) type Result<T> = std::result::Result<T, AscError>;

/// Why a schematic cannot be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AscError {
    /// `E1100` to `E1106`.
    pub code: &'static str,
    /// Text without the code.
    pub message: String,
}

impl AscError {
    pub(crate) fn new(code: &'static str, message: String) -> Self {
        Self { code, message }
    }
}

impl std::fmt::Display for AscError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AscError {}

/// A schematic as netlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// Netlist text, with title line and `.end`.
    pub netlist: String,
    /// What the user has to check, one line each.
    pub warnings: Vec<String>,
}

/// Read the schematic `file`. Symbols that are not built in come from `.asy` files next to it
/// or in `symbols`.
pub fn import(file: &Path, symbols: &[PathBuf]) -> Result<Imported> {
    let shown = file.display().to_string();
    let sheet = read::sheet(&read::text(file)?, &shown)?;
    let mut out = Netlist::default();
    let folder = file.parent().unwrap_or(Path::new(""));
    let folders: Vec<PathBuf> = std::iter::once(folder.to_owned())
        .chain(symbols.iter().cloned())
        .collect();
    let parts = symbol::place(&sheet, &folders, &shown)?;
    let nets = wires::connect(&sheet, &parts, &mut out.warnings);
    for (part, nets) in parts.iter().zip(&nets) {
        element::write(part, nets, &mut out);
    }
    out.ac = sheet
        .directives
        .iter()
        .any(|(text, _)| directive::is_ac(text));
    out.no_measures =
        directive::without_measures(sheet.directives.iter().map(|(text, _)| text.as_str()));
    for (text, _) in &sheet.directives {
        directive::write(text, &mut out);
    }
    out.default_models(folder);
    let title = file.file_name().unwrap_or_default().to_string_lossy();
    let mut netlist = format!("* {title}, imported by lohuwika import asc\n");
    for l in out.elements.iter().chain(&out.directives) {
        netlist.push_str(l);
        netlist.push('\n');
    }
    netlist.push_str(".end\n");
    Ok(Imported {
        netlist,
        warnings: out.warnings,
    })
}

/// The lines of the netlist while it is built.
#[derive(Default)]
pub(crate) struct Netlist {
    elements: Vec<String>,
    directives: Vec<String>,
    warnings: Vec<String>,
    /// The sheet has an `.ac` line that `lohuwika run` reads.
    ac: bool,
    /// The sheet has only analyses that `lohuwika run` does not take together with `.meas`.
    no_measures: bool,
}

impl Netlist {
    /// Keep a line that LoHuWiKa does not run as a comment.
    fn unsupported(&mut self, line: &str) {
        self.directives
            .push(format!("* not supported by lohuwika: {line}"));
        self.warnings
            .push(format!("not supported by lohuwika: {line}"));
    }

    fn include(&mut self, file: &str) {
        let line = format!(".include \"{}\"", file.replace('\\', "/"));
        if !self.directives.contains(&line) {
            self.directives.push(line);
        }
    }

    /// Symbols without a model name use the model `D`, `NPN`, ... with default values, when
    /// neither the sheet nor a file it includes defines it. They come first: the last definition
    /// of a model applies, so one in a file that cannot be read here still wins.
    fn default_models(&mut self, folder: &Path) {
        let known = models::known(&self.directives, folder);
        self.warnings.extend(known.unreadable);
        let mut added = Vec::new();
        for (kind, model) in [
            ('D', "D"),
            ('Q', "NPN"),
            ('Q', "PNP"),
            ('M', "NMOS"),
            ('M', "PMOS"),
        ] {
            let used = self.elements.iter().any(|l| {
                l.starts_with(kind) && l.split_whitespace().any(|w| w.eq_ignore_ascii_case(model))
            });
            if used && !known.names.contains(&model.to_ascii_lowercase()) {
                added.push(format!(".model {model} {model}"));
            }
        }
        self.directives.splice(0..0, added);
    }
}
