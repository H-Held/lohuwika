// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! CSV data files (SPEC section 13.3).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::diag::{Diagnostics, Loc};
use crate::units::{is_known_unit, known_units};
use crate::util::{
    fmt_g, is_lower_ident, normalize_newlines, not_utf8, read_text, suggestion_hint, trim,
};

/// A parsed data file.
#[derive(Debug, Clone, Default)]
pub struct CsvTable {
    /// File readable and well-formed.
    pub ok: bool,
    /// Column names.
    pub names: Vec<String>,
    /// Column units.
    pub units: Vec<String>,
    /// Column values, one vector per column.
    pub columns: Vec<Vec<f64>>,
    /// Source line of each data row.
    pub row_lines: Vec<usize>,
    /// Line of the header.
    pub header_line: usize,
    /// Line of the units.
    pub unit_line: usize,
}

impl CsvTable {
    /// Index of a column by name.
    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }
}

/// Caches of the data-file checks, kept for the whole run (the reference
/// tool keeps the same data in statics).
#[derive(Debug, Default)]
pub struct CsvCache {
    /// Parsed tables by full file path.
    pub tables: BTreeMap<String, Rc<CsvTable>>,
    /// `display#column` keys of columns already reported as not increasing.
    pub increasing_reported: BTreeSet<String>,
    /// Full path of each well-formed file without `# Source: <text>`, and the line to name: the
    /// line with the empty text, else 1. `check_source` takes the entry out (LoHuWiKa#288).
    pub without_source: BTreeMap<String, usize>,
}

struct Cell {
    text: String,
    /// 1-based byte column.
    col: usize,
}

fn split_cells(line: &str) -> Vec<Cell> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let bytes = line.as_bytes();
    for i in 0..=bytes.len() {
        if i == bytes.len() || bytes[i] == b',' {
            let raw = &line[start..i];
            let lead = raw.len() - raw.trim_start_matches(crate::util::is_c_space).len();
            out.push(Cell {
                text: trim(raw).to_string(),
                col: start + lead + 1,
            });
            start = i + 1;
        }
    }
    out
}

/// strtod-like check: the whole string is a plain decimal number.
fn parse_plain_number(s: &str) -> Option<f64> {
    if s.is_empty() {
        return None;
    }
    if !s
        .bytes()
        .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+' | b'e' | b'E'))
    {
        return None;
    }
    s.parse::<f64>().ok()
}

/// Loads and checks a CSV file once; later calls return the cached result
/// without reporting again. `display` is the path used in diagnostics.
/// The caller must check existence before (E0090).
pub fn load_csv(path: &str, display: &str, diags: &mut Diagnostics) -> Rc<CsvTable> {
    if let Some(t) = diags.csv.tables.get(path) {
        return Rc::clone(t);
    }
    let table = Rc::new(parse_csv(path, display, diags));
    diags.csv.tables.insert(path.to_string(), Rc::clone(&table));
    table
}

/// `None`: a comment line of `body` names the source of the data. Else the line of the message.
fn no_source(body: &str) -> Option<usize> {
    let mut empty = None;
    for (k, line) in body.split('\n').enumerate() {
        let comment = trim(line).strip_prefix('#').map(trim);
        if let Some(source) = comment.and_then(|c| c.strip_prefix("Source:")) {
            if !trim(source).is_empty() {
                return None;
            }
            empty = empty.or(Some(k + 1));
        }
    }
    Some(empty.unwrap_or(1))
}

/// Reports W0096 once per file that [`load_csv`] has read and that does not name the source of
/// its data (LoHuWiKa#288).
pub(crate) fn check_source(path: &str, display: &str, diags: &mut Diagnostics) {
    if let Some(line) = diags.csv.without_source.remove(path) {
        diags.report(
            "W0096",
            Loc::new(display, line, 1),
            "curve file does not name the source of its data",
            "add a comment line `# Source: <text>`, e.g. `# Source: author estimate`",
            1,
        );
    }
}

/// Reports E0091 for a file with a byte that is not UTF-8 (LoHuWiKa#315): true when it has one.
pub(crate) fn check_utf8(path: &str, display: &str, diags: &mut Diagnostics) -> bool {
    report_not_utf8(&std::fs::read(path).unwrap_or_default(), display, diags)
}

/// [`check_utf8`] for the bytes of a file.
pub(crate) fn report_not_utf8(bytes: &[u8], display: &str, diags: &mut Diagnostics) -> bool {
    let Some((line, col, byte)) = not_utf8(bytes) else {
        return false;
    };
    diags.report(
        "E0091",
        Loc::new(display, line, col),
        format!("the data file is not UTF-8: byte 0x{byte:02x}"),
        "save the file with the encoding UTF-8",
        1,
    );
    true
}

fn parse_csv(path: &str, display: &str, diags: &mut Diagnostics) -> CsvTable {
    let mut t = CsvTable::default();
    let Some(text) = read_text(std::path::Path::new(path)) else {
        diags.report(
            "E0002",
            Loc::new(display, 0, 0),
            "cannot read data file",
            "check file permissions",
            1,
        );
        return t;
    };
    diags.add_source(display, &text);
    let normalized = normalize_newlines(&text);
    // A byte order mark at the start of the file is ignored.
    let body: &str = normalized.strip_prefix('\u{feff}').unwrap_or(&normalized);

    let mut stage = 0u8; // 0 = header, 1 = units, 2 = data
    for (li, line) in body.split('\n').enumerate() {
        let lineno = li + 1;
        let tr = trim(line);
        if tr.is_empty() || tr.starts_with('#') {
            continue;
        }
        if line.contains('"') || line.contains(';') {
            let col = [line.find('"'), line.find(';')]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or(0)
                + 1;
            diags.report(
                "E0091",
                Loc::new(display, lineno, col),
                "quotes and semicolons are not allowed in data files",
                "separate cells with `,` and use `.` as decimal separator",
                1,
            );
            return t;
        }
        let cells = split_cells(line);
        if stage == 0 {
            let mut seen = BTreeSet::new();
            for c in &cells {
                if !is_lower_ident(&c.text) {
                    diags.report(
                        "E0091",
                        Loc::new(display, lineno, c.col),
                        format!("column name `{}` is not a valid name", c.text),
                        "the first line must hold column names matching ^[a-z][a-z0-9_]*$, e.g. `time,current`",
                        c.text.len().max(1),
                    );
                    return t;
                }
                if !seen.insert(c.text.clone()) {
                    diags.report(
                        "E0091",
                        Loc::new(display, lineno, c.col),
                        format!("column name `{}` appears twice", c.text),
                        "give every column a different name",
                        c.text.len(),
                    );
                    return t;
                }
                t.names.push(c.text.clone());
            }
            t.header_line = lineno;
            stage = 1;
            continue;
        }
        if cells.len() != t.names.len() {
            diags.report(
                "E0091",
                Loc::new(display, lineno, 1),
                format!(
                    "row has {} cells, the header has {}",
                    cells.len(),
                    t.names.len()
                ),
                "every row needs one value per column",
                1,
            );
            return t;
        }
        if stage == 1 {
            for c in &cells {
                if !is_known_unit(&c.text) {
                    if parse_plain_number(&c.text).is_some() {
                        diags.report(
                            "E0091",
                            Loc::new(display, lineno, c.col),
                            "the second line must hold units, found a number",
                            "add a unit line after the column names, e.g. `s,A`",
                            1,
                        );
                    } else {
                        let hint = suggestion_hint(&c.text, &known_units(), "units", 8);
                        diags.report(
                            "E0030",
                            Loc::new(display, lineno, c.col),
                            format!("unknown unit `{}`", c.text),
                            hint,
                            c.text.len().max(1),
                        );
                    }
                    return t;
                }
                t.units.push(c.text.clone());
            }
            t.unit_line = lineno;
            t.columns = vec![Vec::new(); t.names.len()];
            stage = 2;
            continue;
        }
        let mut values = Vec::with_capacity(cells.len());
        for c in &cells {
            match parse_plain_number(&c.text) {
                Some(v) if v.is_finite() => values.push(v),
                Some(_) => {
                    diags.report(
                        "E0091",
                        Loc::new(display, lineno, c.col),
                        format!("`{}` is too large", c.text),
                        "numbers above 1.7e308 are not allowed",
                        c.text.len(),
                    );
                    return t;
                }
                None => {
                    diags.report(
                        "E0091",
                        Loc::new(display, lineno, c.col),
                        format!("`{}` is not a plain number", c.text),
                        "data cells hold numbers like `0.25` or `1e-3`, without prefixes or units",
                        c.text.len().max(1),
                    );
                    return t;
                }
            }
        }
        for (ci, v) in values.into_iter().enumerate() {
            t.columns[ci].push(v);
        }
        t.row_lines.push(lineno);
    }
    if stage < 2 {
        diags.report(
            "E0091",
            Loc::new(display, 1, 1),
            "data file needs a line of column names and a line of units",
            "see SPEC.md section 13.3",
            1,
        );
        return t;
    }
    if t.row_lines.len() < 2 {
        diags.report(
            "E0091",
            Loc::new(display, t.unit_line, 1),
            "data file needs at least two data rows",
            "a curve needs at least two points",
            1,
        );
        return t;
    }
    // Names, units and numbers are checked above, so only a comment can have such a byte.
    if check_utf8(path, display, diags) {
        return t;
    }
    t.ok = true;
    if let Some(line) = no_source(body) {
        diags.csv.without_source.insert(path.to_string(), line);
    }
    check_increasing(&t, 0, display, diags);
    t
}

/// Checks that the given column is strictly increasing; reports E0092 once
/// per file and column.
pub fn check_increasing(t: &CsvTable, col: usize, display: &str, diags: &mut Diagnostics) -> bool {
    if !t.ok || col >= t.columns.len() {
        return false;
    }
    let c = &t.columns[col];
    for i in 1..c.len() {
        // NaN compares as "not increasing", like the reference tool.
        if c[i].partial_cmp(&c[i - 1]) != Some(std::cmp::Ordering::Greater) {
            let key = format!("{display}#{col}");
            if diags.csv.increasing_reported.insert(key) {
                diags.report(
                    "E0092",
                    Loc::new(display, t.row_lines[i], 1),
                    format!(
                        "column `{}` is not strictly increasing ({} is followed by {})",
                        t.names[col],
                        fmt_g(c[i - 1]),
                        fmt_g(c[i])
                    ),
                    "sort the rows by the x column and remove duplicate x values",
                    1,
                );
            }
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests;
