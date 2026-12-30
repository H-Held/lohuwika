// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Diagnostics: stable codes, collection, text and JSON rendering.

use std::collections::BTreeMap;

use crate::csv::CsvCache;

/// Severity of a diagnostic code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    /// "error" or "warning".
    pub fn name(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// One entry of the code table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeInfo {
    pub code: &'static str,
    pub severity: Severity,
    pub title: &'static str,
}

use Severity::{Error as E, Warning as W};

/// All diagnostic codes, in ascending order.
pub const CODES: &[CodeInfo] = &[
    CodeInfo {
        code: "E0001",
        severity: E,
        title: "TOML syntax error",
    },
    CodeInfo {
        code: "E0002",
        severity: E,
        title: "file cannot be read",
    },
    CodeInfo {
        code: "E0003",
        severity: E,
        title: "missing or unsupported format_version",
    },
    CodeInfo {
        code: "E0004",
        severity: E,
        title: "unknown or misplaced key",
    },
    CodeInfo {
        code: "E0005",
        severity: E,
        title: "missing required key",
    },
    CodeInfo {
        code: "E0006",
        severity: E,
        title: "wrong value type",
    },
    CodeInfo {
        code: "E0007",
        severity: E,
        title: "value is not one of the allowed words",
    },
    CodeInfo {
        code: "E0010",
        severity: E,
        title: "invalid part id",
    },
    CodeInfo {
        code: "E0011",
        severity: E,
        title: "duplicate part id",
    },
    CodeInfo {
        code: "E0012",
        severity: E,
        title: "invalid name",
    },
    CodeInfo {
        code: "E0013",
        severity: E,
        title: "duplicate name",
    },
    CodeInfo {
        code: "E0014",
        severity: E,
        title: "invalid version or version requirement",
    },
    CodeInfo {
        code: "E0020",
        severity: E,
        title: "incomplete source",
    },
    CodeInfo {
        code: "E0021",
        severity: E,
        title: "licence not accepted",
    },
    CodeInfo {
        code: "E0022",
        severity: E,
        title: "quality level requirements not met",
    },
    CodeInfo {
        code: "E0030",
        severity: E,
        title: "unknown unit",
    },
    CodeInfo {
        code: "E0031",
        severity: E,
        title: "unit mismatch",
    },
    CodeInfo {
        code: "E0032",
        severity: E,
        title: "malformed quantity",
    },
    CodeInfo {
        code: "E0033",
        severity: E,
        title: "value out of range",
    },
    CodeInfo {
        code: "E0034",
        severity: E,
        title: "minimum greater than maximum",
    },
    CodeInfo {
        code: "E0035",
        severity: E,
        title: "invalid tolerance",
    },
    CodeInfo {
        code: "E0040",
        severity: E,
        title: "unknown pin or node",
    },
    CodeInfo {
        code: "W0041",
        severity: W,
        title: "pin not used by the model",
    },
    CodeInfo {
        code: "E0042",
        severity: E,
        title: "wrong number of nodes or unconnected pin",
    },
    CodeInfo {
        code: "E0050",
        severity: E,
        title: "parameter is not adjustable",
    },
    CodeInfo {
        code: "E0060",
        severity: E,
        title: "unknown feature",
    },
    CodeInfo {
        code: "E0061",
        severity: E,
        title: "feature dependency cycle",
    },
    CodeInfo {
        code: "E0070",
        severity: E,
        title: "unknown element parameter",
    },
    CodeInfo {
        code: "E0071",
        severity: E,
        title: "missing element parameter",
    },
    CodeInfo {
        code: "E0072",
        severity: E,
        title: "conflicting or missing alternative keys",
    },
    CodeInfo {
        code: "E0073",
        severity: E,
        title: "unknown part",
    },
    CodeInfo {
        code: "E0074",
        severity: E,
        title: "part contains itself",
    },
    CodeInfo {
        code: "E0075",
        severity: E,
        title: "unknown instance parameter",
    },
    CodeInfo {
        code: "E0080",
        severity: E,
        title: "expression syntax error",
    },
    CodeInfo {
        code: "E0081",
        severity: E,
        title: "unknown name in expression",
    },
    CodeInfo {
        code: "E0082",
        severity: E,
        title: "unknown function or wrong argument count",
    },
    CodeInfo {
        code: "W0083",
        severity: W,
        title: "ambiguous SPICE suffix M",
    },
    CodeInfo {
        code: "E0090",
        severity: E,
        title: "data file not found",
    },
    CodeInfo {
        code: "E0091",
        severity: E,
        title: "malformed CSV file",
    },
    CodeInfo {
        code: "E0092",
        severity: E,
        title: "x axis not strictly increasing",
    },
    CodeInfo {
        code: "E0093",
        severity: E,
        title: "CSV column not found",
    },
    CodeInfo {
        code: "E0094",
        severity: E,
        title: "unknown curve",
    },
    CodeInfo {
        code: "E0095",
        severity: E,
        title: "data file path not allowed",
    },
    CodeInfo {
        code: "W0096",
        severity: W,
        title: "curve file without source",
    },
    CodeInfo {
        code: "E0100",
        severity: E,
        title: "unknown state",
    },
    CodeInfo {
        code: "E0101",
        severity: E,
        title: "unreachable state",
    },
    CodeInfo {
        code: "W0102",
        severity: W,
        title: "state without way out",
    },
    CodeInfo {
        code: "E0103",
        severity: E,
        title: "unknown branch in state values",
    },
    CodeInfo {
        code: "W0110",
        severity: W,
        title: "part has no reference tests",
    },
    CodeInfo {
        code: "E0111",
        severity: E,
        title: "expectation without tolerance",
    },
    CodeInfo {
        code: "E0112",
        severity: E,
        title: "expectation outside the analysis range",
    },
    CodeInfo {
        code: "E0113",
        severity: E,
        title: "unknown stimulus",
    },
    CodeInfo {
        code: "W0120",
        severity: W,
        title: "pattern matches no file",
    },
    CodeInfo {
        code: "E0121",
        severity: E,
        title: "dependency not found",
    },
    CodeInfo {
        code: "E0122",
        severity: E,
        title: "dependency version not satisfied",
    },
    CodeInfo {
        code: "E0123",
        severity: E,
        title: "merge conflict",
    },
    CodeInfo {
        code: "W0124",
        severity: W,
        title: "identical part defined twice",
    },
    CodeInfo {
        code: "E0125",
        severity: E,
        title: "invalid override",
    },
    CodeInfo {
        code: "E0126",
        severity: E,
        title: "dependency cycle",
    },
    CodeInfo {
        code: "E0206",
        severity: E,
        title: "reference test cannot run or failed",
    },
    CodeInfo {
        code: "E0260",
        severity: E,
        title: "time does not increase",
    },
    CodeInfo {
        code: "E0261",
        severity: E,
        title: "unknown unit in a measurement file",
    },
    CodeInfo {
        code: "E0262",
        severity: E,
        title: "row with a wrong number of fields",
    },
    CodeInfo {
        code: "E0263",
        severity: E,
        title: "value is no finite number",
    },
    CodeInfo {
        code: "E0264",
        severity: E,
        title: "measurement file not found",
    },
    CodeInfo {
        code: "E0265",
        severity: E,
        title: "unit does not fit the drive",
    },
    CodeInfo {
        code: "E0266",
        severity: E,
        title: "random stimulus without seed",
    },
    CodeInfo {
        code: "E0267",
        severity: E,
        title: "unknown drive",
    },
    CodeInfo {
        code: "E0268",
        severity: E,
        title: "unknown stimulus mode",
    },
    CodeInfo {
        code: "E0269",
        severity: E,
        title: "times of a stimulus do not increase",
    },
    CodeInfo {
        code: "E0270",
        severity: E,
        title: "wrong arguments of a stimulus",
    },
    CodeInfo {
        code: "E0271",
        severity: E,
        title: "stimulus for an unknown instance",
    },
    CodeInfo {
        code: "E0272",
        severity: E,
        title: "two stimuli for one drive",
    },
    CodeInfo {
        code: "E0273",
        severity: E,
        title: "malformed measurement file",
    },
    CodeInfo {
        code: "E0501",
        severity: E,
        title: "charge element without q",
    },
    CodeInfo {
        code: "E0920",
        severity: E,
        title: "fuse rating not available",
    },
    CodeInfo {
        code: "E0921",
        severity: E,
        title: "fuse misses its time-current curve",
    },
    CodeInfo {
        code: "E0922",
        severity: E,
        title: "fuse rating not above zero",
    },
    CodeInfo {
        code: "E1370",
        severity: E,
        title: "inductance rises with current",
    },
    CodeInfo {
        code: "E1371",
        severity: E,
        title: "invalid coupling factor or windings",
    },
    CodeInfo {
        code: "E1372",
        severity: E,
        title: "spiral outer diameter not above inner",
    },
    CodeInfo {
        code: "E1471",
        severity: E,
        title: "limit without min and max",
    },
    CodeInfo {
        code: "E1472",
        severity: E,
        title: "limit with min above max",
    },
];

/// Looks up a code, ignoring ASCII case.
pub fn find_code(code: &str) -> Option<&'static CodeInfo> {
    let up = code.to_ascii_uppercase();
    CODES.iter().find(|c| c.code == up)
}

/// Source location of a diagnostic. `line == 0` means the whole file.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Loc {
    pub file: String,
    pub line: usize,
    pub col: usize,
}

impl Loc {
    /// Creates a location.
    pub fn new(file: impl Into<String>, line: usize, col: usize) -> Self {
        Loc {
            file: file.into(),
            line,
            col,
        }
    }
}

/// One reported problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    pub loc: Loc,
    /// Caret length in the source snippet.
    pub len: usize,
    pub hint: String,
}

/// Collected diagnostics plus the source texts used for snippets.
#[derive(Debug, Default)]
pub struct Diagnostics {
    items: Vec<Diagnostic>,
    sources: BTreeMap<String, Vec<String>>,
    /// Caches of the data-file checks (CSV tables, reported columns).
    pub csv: CsvCache,
}

impl Diagnostics {
    /// Creates an empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reports a diagnostic. The severity is taken from the code table.
    pub fn report(
        &mut self,
        code: &str,
        loc: Loc,
        message: impl Into<String>,
        hint: impl Into<String>,
        len: usize,
    ) {
        let severity = find_code(code).map_or(Severity::Error, |c| c.severity);
        self.items.push(Diagnostic {
            code: code.to_string(),
            severity,
            message: message.into(),
            loc,
            len: len.max(1),
            hint: hint.into(),
        });
    }

    /// Reports with a caret of one character and no hint.
    pub fn report_at(&mut self, code: &str, loc: Loc, message: impl Into<String>) {
        self.report(code, loc, message, "", 1);
    }

    /// Remembers the text of a file so that snippets can be shown. The first
    /// text for a display name wins.
    pub fn add_source(&mut self, display_file: &str, text: &str) {
        if self.sources.contains_key(display_file) {
            return;
        }
        let cleaned: String = text.chars().filter(|&c| c != '\r').collect();
        let lines: Vec<String> = cleaned.split('\n').map(str::to_string).collect();
        self.sources.insert(display_file.to_string(), lines);
    }

    /// Sorts by file, line and column (stable) and removes exact duplicates.
    pub fn finalize(&mut self) {
        self.items.sort_by(|a, b| {
            a.loc
                .file
                .cmp(&b.loc.file)
                .then(a.loc.line.cmp(&b.loc.line))
                .then(a.loc.col.cmp(&b.loc.col))
        });
        let mut uniq: Vec<Diagnostic> = Vec::with_capacity(self.items.len());
        for d in self.items.drain(..) {
            let dup = uniq.iter().any(|u| {
                u.code == d.code
                    && u.message == d.message
                    && u.loc.file == d.loc.file
                    && u.loc.line == d.loc.line
                    && u.loc.col == d.loc.col
            });
            if !dup {
                uniq.push(d);
            }
        }
        self.items = uniq;
    }

    /// Number of error diagnostics.
    pub fn errors(&self) -> usize {
        self.items
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count()
    }

    /// Number of warning diagnostics.
    pub fn warnings(&self) -> usize {
        self.items.len() - self.errors()
    }

    /// All diagnostics in their current order.
    pub fn items(&self) -> &[Diagnostic] {
        &self.items
    }

    /// Renders one diagnostic with its source snippet.
    pub fn render_text(&self, d: &Diagnostic) -> String {
        let mut o = format!("{}[{}]: {}\n", d.severity.name(), d.code, d.message);
        let mut where_ = d.loc.file.clone();
        if d.loc.line > 0 {
            where_ += &format!(":{}:{}", d.loc.line, d.loc.col.max(1));
        }
        let lineno = if d.loc.line > 0 {
            d.loc.line.to_string()
        } else {
            String::new()
        };
        let pad = " ".repeat(lineno.len());
        o += &format!("{pad}--> {where_}\n");
        if let Some(lines) = self.sources.get(&d.loc.file) {
            if d.loc.line > 0 && d.loc.line <= lines.len() {
                let text: String = lines[d.loc.line - 1].replace('\t', " ");
                o += &format!("{pad} |\n");
                o += &format!("{lineno} | {text}\n");
                let col = d.loc.col.max(1);
                let mut len = d.len;
                if col - 1 + len > text.len() {
                    len = (text.len().saturating_sub(col - 1)).max(1);
                }
                o += &format!("{pad} | {}{}\n", " ".repeat(col - 1), "^".repeat(len));
            }
        }
        if !d.hint.is_empty() {
            o += &format!("{pad} = hint: {}\n", d.hint);
        }
        o
    }
}

/// Renders the whole text report. `files` is the number of files read.
pub fn render_report_text(d: &Diagnostics, files: usize) -> String {
    let mut o = String::new();
    let mut codes: Vec<&str> = Vec::new();
    for item in d.items() {
        o += &d.render_text(item);
        o += "\n";
        if !codes.contains(&item.code.as_str()) {
            codes.push(&item.code);
        }
    }
    let (e, w) = (d.errors(), d.warnings());
    o += &format!(
        "checked {files} {}: {e} {}, {w} {}\n",
        if files == 1 { "file" } else { "files" },
        if e == 1 { "error" } else { "errors" },
        if w == 1 { "warning" } else { "warnings" },
    );
    if let Some(first) = codes.first() {
        o += &format!("For details on a code, run `lohuwika-libcheck explain {first}`.\n");
    }
    o
}

/// Renders the whole JSON report.
pub fn render_report_json(d: &Diagnostics, files: usize) -> String {
    use crate::util::json_escape;
    let mut o =
        String::from("{\n  \"schema\": \"lohuwika-libcheck-diagnostics/1\",\n  \"diagnostics\": [");
    let mut first = true;
    for x in d.items() {
        o += if first { "\n" } else { ",\n" };
        first = false;
        o += &format!(
            "    {{\"code\": \"{}\", \"severity\": \"{}\", \"message\": \"{}\", \"file\": \"{}\", \"line\": {}, \"column\": {}, \"length\": {}, \"hint\": \"{}\", \"explain\": \"lohuwika-libcheck explain {}\"}}",
            x.code,
            x.severity.name(),
            json_escape(&x.message),
            json_escape(&x.loc.file),
            x.loc.line,
            x.loc.col,
            x.len,
            json_escape(&x.hint),
            x.code,
        );
    }
    o += if first { "],\n" } else { "\n  ],\n" };
    o += &format!(
        "  \"summary\": {{\"files\": {files}, \"errors\": {}, \"warnings\": {}}}\n}}\n",
        d.errors(),
        d.warnings()
    );
    o
}
