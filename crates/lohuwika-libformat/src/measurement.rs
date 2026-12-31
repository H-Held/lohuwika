// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Measurement files (SPEC section 19, LoHuWiKa#012): CSV with the unit of every column in
//! the header. Files are only read.
//!
//! ```
//! use lohuwika_libformat::measurement::parse;
//! let m = parse("# Source: example\ntime[ms],speed[rpm]\n0,0\n5,600\n", "run.csv").unwrap();
//! assert_eq!(m.time, [0.0, 0.005]);
//! assert!((m.column("speed").unwrap().si()[1] - 62.831853).abs() < 1e-6);
//! ```

use std::fmt;
use std::path::Path;

use crate::util::trim;

/// A unit of a measurement column: `si = value * factor / divisor + offset` in `si`.
struct Unit {
    name: &'static str,
    si: &'static str,
    factor: f64,
    divisor: f64,
    offset: f64,
}

const fn unit(name: &'static str, si: &'static str, factor: f64, divisor: f64) -> Unit {
    Unit {
        name,
        si,
        factor,
        divisor,
        offset: 0.0,
    }
}

/// Units of measurement files (SPEC section 19).
const UNITS: &[Unit] = &[
    unit("V", "V", 1.0, 1.0),
    unit("mV", "V", 1.0, 1e3),
    unit("A", "A", 1.0, 1.0),
    unit("mA", "A", 1.0, 1e3),
    unit("W", "W", 1.0, 1.0),
    unit("mW", "W", 1.0, 1e3),
    unit("W/m2", "W/m2", 1.0, 1.0),
    unit("rad/s", "rad/s", 1.0, 1.0),
    unit("rpm", "rad/s", std::f64::consts::PI, 30.0),
    unit("N*m", "N*m", 1.0, 1.0),
    unit("mN*m", "N*m", 1.0, 1e3),
    unit("m/s", "m/s", 1.0, 1.0),
    unit("km/h", "m/s", 1.0, 3.6),
    unit("Hz", "Hz", 1.0, 1.0),
    Unit {
        name: "degC",
        si: "K",
        factor: 1.0,
        divisor: 1.0,
        offset: 273.15,
    },
    unit("K", "K", 1.0, 1.0),
    unit("%", "1", 1.0, 100.0),
    unit("1", "1", 1.0, 1.0),
    unit("s", "s", 1.0, 1.0),
    unit("ms", "s", 1.0, 1e3),
    unit("us", "s", 1.0, 1e6),
];

fn find_unit(name: &str) -> Option<&'static Unit> {
    UNITS.iter().find(|u| u.name == name)
}

impl Unit {
    fn to_si(&self, v: f64) -> f64 {
        v * self.factor / self.divisor + self.offset
    }

    fn of_si(&self, v: f64) -> f64 {
        (v - self.offset) * self.divisor / self.factor
    }
}

/// Problem of a measurement file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasurementError {
    /// `E0260` to `E0264` or `E0273`.
    pub code: &'static str,
    /// One-line message with the file.
    pub message: String,
    /// 1-based line in the file, 0 for the whole file.
    pub line: usize,
}

impl fmt::Display for MeasurementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error[{}]: {}", self.code, self.message)
    }
}

impl std::error::Error for MeasurementError {}

/// One measured quantity.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    /// Name in the header.
    pub name: String,
    /// Unit in the header.
    pub unit: String,
    /// Values as written.
    pub values: Vec<f64>,
}

impl Column {
    /// SI unit of [`si`](Self::si).
    #[must_use]
    pub fn si_unit(&self) -> &'static str {
        find_unit(&self.unit).map_or("1", |u| u.si)
    }

    /// Values in SI units.
    #[must_use]
    pub fn si(&self) -> Vec<f64> {
        let convert = |u: &Unit| self.values.iter().map(|&v| u.to_si(v)).collect();
        find_unit(&self.unit).map_or_else(|| self.values.clone(), convert)
    }

    /// Values in `unit`; `None`: a unit of another quantity. The same unit gives the values as
    /// written.
    #[must_use]
    pub fn in_unit(&self, unit: &str) -> Option<Vec<f64>> {
        if self.unit == unit {
            return Some(self.values.clone());
        }
        let (from, to) = (find_unit(&self.unit)?, find_unit(unit)?);
        let convert = |&v: &f64| to.of_si(from.to_si(v));
        (from.si == to.si).then(|| self.values.iter().map(convert).collect())
    }
}

/// What the first column of a measurement holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis<'a> {
    /// Time: `time[s]`, `time[ms]` or `time[us]`.
    Time,
    /// Value of a swept source in this unit, `V` or `A`, with any name (LoHuWiKa#292).
    Sweep(&'a str),
}

/// A measurement: one axis and its quantities.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// Path as shown in messages.
    pub file: String,
    /// Time in s, or the values of [`Axis::Sweep`] in its unit; strictly increasing, at least one
    /// value.
    pub time: Vec<f64>,
    /// Quantities in file order, at least one.
    pub columns: Vec<Column>,
}

impl Measurement {
    /// Column by name; upper and lower case are the same.
    #[must_use]
    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// Column `name`, or the only one without a name.
    ///
    /// # Errors
    /// `E0273`: no such column, or no name and several columns.
    pub fn choose(&self, name: Option<&str>) -> Result<&Column, MeasurementError> {
        let list = || {
            let names: Vec<&str> = self.columns.iter().map(|c| c.name.as_str()).collect();
            names.join(", ")
        };
        let text = match (name, self.columns.as_slice()) {
            (None, [only]) => return Ok(only),
            (None, _) => format!("several columns, choose one with col=: {}", list()),
            (Some(name), _) => match self.column(name) {
                Some(c) => return Ok(c),
                None => format!("no column '{name}'; columns: {}", list()),
            },
        };
        Err(problem("E0273", &self.file, 0, &text))
    }
}

fn problem(code: &'static str, file: &str, line: usize, text: &str) -> MeasurementError {
    MeasurementError {
        code,
        message: format!("measurement '{file}': {text}"),
        line,
    }
}

/// The lines with content: number and text. Comments start with `#`.
fn content(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines = body.lines().enumerate().map(|(k, l)| (k + 1, trim(l)));
    lines.filter(|(_, l)| !l.is_empty() && !l.starts_with('#'))
}

/// True when the first line with content has a unit in brackets: a measurement file, not a
/// data file of SPEC section 13.3.
#[must_use]
pub fn is_measurement(text: &str) -> bool {
    content(text).next().is_some_and(|(_, l)| l.contains('['))
}

fn is_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// Name and unit of `name[unit]`.
fn header_cell(cell: &str) -> Option<(&str, &str)> {
    let (name, unit) = cell.strip_suffix(']')?.split_once('[')?;
    let name = trim(name);
    is_name(name).then_some((name, trim(unit)))
}

/// Read the text of a measurement file over the time; `file` is the path for messages.
///
/// # Errors
/// The first problem of the file.
pub fn parse(text: &str, file: &str) -> Result<Measurement, MeasurementError> {
    if let Some(m) = board_temperatures(text, file) {
        return m;
    }
    parse_axis(text, file, Axis::Time)
}

/// Fields of a CSV line. A field in quotes may hold commas, `""` in it is a quote (LoHuWiKa#371).
fn fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push(c);
            }
            '"' if quoted || trim(&field).is_empty() => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    out.push(field);
    out.iter().map(|f| trim(f).to_owned()).collect()
}

/// The columns `T(<REF.PAD>)` and `T(<REF>)` in degC of a table of `lohuwika layout thermal --csv`
/// (LoHuWiKa#037), for the ambient temperature of a part (LoHuWiKa#038 R4). `None`: another file.
/// The row `inf`, the steady state, is no time and ends the table.
fn board_temperatures(text: &str, file: &str) -> Option<Result<Measurement, MeasurementError>> {
    let mut lines = content(text);
    let (first, header) = lines.next()?;
    let head = fields(header);
    if head[0] != "t_s" {
        return None;
    }
    let names = head.iter().enumerate();
    let chosen: Vec<(usize, &str)> = names
        .filter(|(_, n)| n.starts_with("T(") && n.ends_with(')'))
        .map(|(k, n)| (k, n.as_str()))
        .collect();
    if chosen.is_empty() {
        let text = "no column T(<REF>): add the part to [[heat_source]] or its pads to the config";
        return Some(Err(problem("E0273", file, first, text)));
    }
    let mut table = String::from("time[s]");
    let numbers: Vec<String> = (0..chosen.len()).map(|k| format!(",c{k}[degC]")).collect();
    table.push_str(&numbers.concat());
    // Same line numbers as in the file.
    let mut at = first;
    for (line, row) in lines {
        let cells = fields(row);
        if cells[0] == "inf" {
            break;
        }
        if cells.len() != head.len() {
            let (n, m) = (cells.len(), head.len());
            let text = format!("row {} has {n} fields, header has {m}", line - first);
            return Some(Err(problem("E0262", file, line, &text)));
        }
        table.push_str(&"\n".repeat(line - at));
        at = line;
        table.push_str(&cells[0]);
        for (k, _) in &chosen {
            table.push(',');
            table.push_str(&cells[*k]);
        }
    }
    let result = parse_axis(&table, file, Axis::Time).map(|mut m| {
        for (column, (_, name)) in m.columns.iter_mut().zip(&chosen) {
            (*name).clone_into(&mut column.name);
        }
        m
    });
    Some(result)
}

/// As [`parse`], with `axis` in the first column.
///
/// ```
/// use lohuwika_libformat::measurement::{parse_axis, Axis};
/// let text = "v[mV],i[mA]\n0,0\n500,2\n";
/// assert_eq!(parse_axis(text, "iv.csv", Axis::Sweep("V")).unwrap().time, [0.0, 0.5]);
/// assert!(parse_axis(text, "iv.csv", Axis::Time).is_err());
/// ```
///
/// # Errors
/// The first problem of the file, `E0273` for another first column.
pub fn parse_axis(text: &str, file: &str, axis: Axis<'_>) -> Result<Measurement, MeasurementError> {
    let mut lines = content(text);
    let Some((line, header)) = lines.next() else {
        return Err(problem("E0273", file, 0, "no header line"));
    };
    let mut head: Vec<(String, &'static Unit)> = Vec::new();
    for cell in header.split(',').map(trim) {
        let Some((name, unit)) = header_cell(cell) else {
            let text = format!("header '{cell}' is not name[unit]");
            return Err(problem("E0273", file, line, &text));
        };
        let Some(unit) = find_unit(unit) else {
            let text = format!("unknown unit '{unit}' in column '{name}'");
            return Err(problem("E0261", file, line, &text));
        };
        if head.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
            let text = format!("column '{name}' given twice");
            return Err(problem("E0273", file, line, &text));
        }
        head.push((name.to_owned(), unit));
    }
    let (axis_name, axis_unit) = head[0].clone();
    let wrong = match axis {
        Axis::Time if axis_name == "time" && axis_unit.si == "s" => None,
        Axis::Time => Some("time[s], time[ms] or time[us]".to_owned()),
        Axis::Sweep(unit) if axis_unit.si == unit => None,
        Axis::Sweep(unit) => Some(format!(
            "the sweep in {unit}, not {axis_name}[{}]",
            axis_unit.name
        )),
    };
    if let Some(wanted) = wrong {
        let text = format!("the first column must be {wanted}");
        return Err(problem("E0273", file, line, &text));
    }
    if head.len() < 2 {
        let text = match axis {
            Axis::Time => "no column besides the time",
            Axis::Sweep(_) => "no column besides the sweep",
        };
        return Err(problem("E0273", file, line, text));
    }
    let mut values: Vec<Vec<f64>> = vec![Vec::new(); head.len()];
    let mut time: Vec<f64> = Vec::new();
    for (k, (line, row)) in lines.enumerate() {
        let row_number = k + 1;
        let cells: Vec<&str> = row.split(',').map(trim).collect();
        if cells.len() != head.len() {
            let text = format!(
                "row {row_number} has {} fields, header has {}",
                cells.len(),
                head.len()
            );
            return Err(problem("E0262", file, line, &text));
        }
        for ((cell, (name, unit)), column) in cells.iter().zip(&head).zip(&mut values) {
            match cell.parse::<f64>() {
                // In SI units too: 1e308 rpm have no finite value in rad/s.
                Ok(v) if unit.to_si(v).is_finite() => column.push(v),
                _ => {
                    let text =
                        format!("value not a finite number at row {row_number}, column '{name}'");
                    return Err(problem("E0263", file, line, &text));
                }
            }
        }
        let t = axis_unit.to_si(values[0][k]);
        if time.last().is_some_and(|&last| t <= last) {
            let text = format!("{axis_name} not strictly increasing at row {row_number}");
            return Err(problem("E0260", file, line, &text));
        }
        time.push(t);
    }
    if time.is_empty() {
        return Err(problem("E0273", file, 0, "no rows"));
    }
    let columns = head.into_iter().zip(values).skip(1);
    Ok(Measurement {
        file: file.to_owned(),
        time,
        columns: columns
            .map(|((name, unit), values)| Column {
                name,
                unit: unit.name.to_owned(),
                values,
            })
            .collect(),
    })
}

/// The error of a file that cannot be read.
#[must_use]
pub fn unreadable(file: &str) -> MeasurementError {
    MeasurementError {
        code: "E0264",
        message: format!("measurement '{file}' not found or unreadable"),
        line: 0,
    }
}

/// Read the measurement file `path`, shown as `file` in messages.
///
/// # Errors
/// `E0264` when it cannot be read, else as [`parse`].
pub fn read(path: &Path, file: &str) -> Result<Measurement, MeasurementError> {
    let bytes = std::fs::read(path).map_err(|_| unreadable(file))?;
    parse(&String::from_utf8_lossy(&bytes), file)
}

#[cfg(test)]
mod tests;
