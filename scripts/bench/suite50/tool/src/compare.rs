// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Error of a waveform CSV against a reference CSV, streamed row by row.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

/// Amplitudes below this (V or A) count as this: a signal that is constant in the reference
/// has no amplitude of its own.
const AMPLITUDE_FLOOR: f64 = 1e-6;

/// Error of one signal, normalised to its peak-to-peak amplitude in the reference.
#[derive(Debug, Clone)]
pub struct SignalError {
    pub name: String,
    /// Time-weighted RMS of the difference.
    pub nrms: f64,
    /// Largest difference.
    pub peak: f64,
}

/// A CSV file that cannot be compared: missing, unreadable, or rows that do not fit the
/// header. The tool ends with exit 1 on it, like a failed comparison (LoHuWiKa#176 R1).
#[derive(Debug)]
pub struct CsvError(pub String);

struct Rows {
    reader: BufReader<File>,
    line: String,
    path: String,
    /// Line number of `line` in the file, 1 for the header.
    number: usize,
    /// Cells of the header; every row has as many.
    width: usize,
}

impl Rows {
    fn open(path: &Path) -> Result<(Vec<String>, Self), String> {
        let name = path.display().to_string();
        let file = File::open(path).map_err(|e| format!("{name}: {e}"))?;
        let mut reader = BufReader::with_capacity(1 << 20, file);
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("{name}: {e}"))?;
        if n == 0 {
            return Err(format!("{name}: line 1: empty file, no header"));
        }
        let header: Vec<String> = line.trim_end().split(',').map(str::to_owned).collect();
        let rows = Self {
            reader,
            line,
            path: name,
            number: 1,
            width: header.len(),
        };
        Ok((header, rows))
    }

    /// Error of a file that ends after its header.
    fn no_rows(&self) -> String {
        format!("{}: line 2: no rows after the header", self.path)
    }

    /// Next row into `out`; `false` at the end.
    fn next(&mut self, out: &mut Vec<f64>) -> Result<bool, String> {
        self.line.clear();
        let n = self
            .reader
            .read_line(&mut self.line)
            .map_err(|e| format!("{}: {e}", self.path))?;
        if n == 0 {
            return Ok(false);
        }
        self.number += 1;
        out.clear();
        for cell in self.line.trim_end().split(',') {
            let v: f64 = cell
                .parse()
                .map_err(|_| format!("{}: line {}: bad number '{cell}'", self.path, self.number))?;
            out.push(v);
        }
        if out.len() != self.width {
            return Err(format!(
                "{}: line {}: {} cells, the header has {}",
                self.path,
                self.number,
                out.len(),
                self.width
            ));
        }
        Ok(true)
    }
}

/// Relative resolution of the time column (`%.10g`): a jump shows as two rows whose times
/// may be equal, so a value counts as reached anywhere within this distance.
const TIME_RESOLUTION: f64 = 1e-9;

/// The polyline through the rows of a file, read forwards.
struct Line {
    rows: Rows,
    /// Rows around the current window, at least one before it.
    near: std::collections::VecDeque<Vec<f64>>,
    ended: bool,
}

impl Line {
    fn open(path: &Path) -> Result<(Vec<String>, Self), String> {
        let (header, rows) = Rows::open(path)?;
        let line = Self {
            rows,
            near: std::collections::VecDeque::new(),
            ended: false,
        };
        Ok((header, line))
    }

    /// Lowest and highest value of every column between `t0` and `t1`. Calls with rising
    /// times only.
    fn range(
        &mut self,
        t0: f64,
        t1: f64,
        low: &mut Vec<f64>,
        high: &mut Vec<f64>,
    ) -> Result<(), String> {
        while !self.ended && self.near.back().is_none_or(|r| r[0] <= t1) {
            let mut row = Vec::new();
            if self.rows.next(&mut row)? {
                self.near.push_back(row);
            } else {
                self.ended = true;
            }
        }
        while self.near.len() > 2 && self.near[1][0] < t0 {
            self.near.pop_front();
        }
        let first = self.near.front().ok_or_else(|| self.rows.no_rows())?;
        low.clear();
        low.resize(first.len(), f64::INFINITY);
        high.clear();
        high.resize(first.len(), f64::NEG_INFINITY);
        let mut found = false;
        let mut take = |values: &mut dyn Iterator<Item = f64>| {
            found = true;
            for (i, v) in values.enumerate() {
                low[i] = low[i].min(v);
                high[i] = high[i].max(v);
            }
        };
        for (a, b) in self.near.iter().zip(self.near.iter().skip(1)) {
            for t in [t0, t1] {
                if a[0] <= t && t <= b[0] && b[0] > a[0] {
                    let f = (t - a[0]) / (b[0] - a[0]);
                    take(&mut a.iter().zip(b).map(|(a, b)| a + f * (b - a)));
                }
            }
        }
        for row in self.near.iter().filter(|r| t0 <= r[0] && r[0] <= t1) {
            take(&mut row.iter().copied());
        }
        if !found {
            // Before the first or after the last row: hold its value.
            let last = self.near.back().unwrap_or(first);
            let hold = if t1 < first[0] { first } else { last };
            low.clone_from(hold);
            high.clone_from(hold);
        }
        Ok(())
    }
}

/// What [`one_way`] measures per column.
struct Distance {
    square: Vec<f64>,
    peak: Vec<f64>,
    amplitude: Vec<f64>,
    span: f64,
}

/// Distance of the rows of `points` from the polyline of `line`.
fn one_way(points: &Path, line: &Path) -> Result<(Vec<String>, Distance), String> {
    let (header, mut rows) = Rows::open(points)?;
    let (other, mut line) = Line::open(line)?;
    if other != header {
        return Err(format!("{}: other signals", points.display()));
    }
    let n = header.len();
    let mut d = Distance {
        square: vec![0.0; n],
        peak: vec![0.0; n],
        amplitude: vec![0.0; n],
        span: 0.0,
    };
    let (mut lowest, mut highest) = (vec![f64::INFINITY; n], vec![f64::NEG_INFINITY; n]);
    let (mut r, mut low, mut high) = (Vec::new(), Vec::new(), Vec::new());
    let mut before = vec![0.0; n];
    let mut last_t = None;
    while rows.next(&mut r)? {
        let t = r[0];
        let w = TIME_RESOLUTION * t.abs();
        line.range(t - w, t + w, &mut low, &mut high)?;
        let dt = last_t.map_or(0.0, |l| t - l);
        for i in 1..n {
            let e = (low[i] - r[i]).max(r[i] - high[i]).max(0.0);
            // Name the file with the value; `points` first, its row was read first.
            if !r[i].is_finite() {
                return Err(format!("{}: value not finite at t = {t}", points.display()));
            }
            if !(low[i].is_finite() && high[i].is_finite()) {
                return Err(format!("{}: value not finite at t = {t}", line.rows.path));
            }
            // Trapezoid rule of e^2.
            d.square[i] += 0.5 * (before[i] * before[i] + e * e) * dt;
            before[i] = e;
            d.peak[i] = d.peak[i].max(e);
            lowest[i] = lowest[i].min(r[i]);
            highest[i] = highest[i].max(r[i]);
        }
        d.span += dt;
        last_t = Some(t);
    }
    if last_t.is_none() {
        return Err(rows.no_rows());
    }
    for i in 1..n {
        d.amplitude[i] = (highest[i] - lowest[i]).max(AMPLITUDE_FLOOR);
    }
    Ok((header, d))
}

/// Compare `test` with `reference`, linear between the rows of each. The RMS error is taken
/// at the times of the reference; the peak also at the times of `test`, so a spike that only
/// one of the two has is found in both directions.
pub fn compare(test: &Path, reference: &Path) -> Result<Vec<SignalError>, CsvError> {
    both_ways(test, reference).map_err(CsvError)
}

fn both_ways(test: &Path, reference: &Path) -> Result<Vec<SignalError>, String> {
    let (header, at_reference) = one_way(reference, test)?;
    let (_, at_test) = one_way(test, reference)?;
    if at_reference.span <= 0.0 {
        return Err(format!(
            "{}: reference has no time span",
            reference.display()
        ));
    }
    Ok((1..header.len())
        .map(|i| {
            let amplitude = at_reference.amplitude[i];
            SignalError {
                name: header[i].clone(),
                nrms: (at_reference.square[i] / at_reference.span).sqrt() / amplitude,
                peak: at_reference.peak[i].max(at_test.peak[i]) / amplitude,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::compare;

    fn file(name: &str, text: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("suite50-{}-{name}", std::process::id()));
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn interpolation_and_known_errors() {
        let r = file("r.csv", "time,v(a),v(b)\n0,0,0\n1,1,1\n2,2,2\n");
        let t = file("t.csv", "time,v(a),v(b)\n0,0,0.2\n2,2,2.2\n");
        let e = compare(&t, &r).unwrap();
        assert!(e[0].nrms < 1e-15 && e[0].peak < 1e-15, "{e:?}");
        // On a slope of 1 the time resolution takes up to 2 * 1e-9 off the distance.
        assert!(
            (e[1].nrms - 0.1).abs() < 2.0 * super::TIME_RESOLUTION,
            "{e:?}"
        );
        assert!((e[1].peak - 0.1).abs() < 1e-12, "{e:?}");
    }

    #[test]
    fn other_signals_are_rejected() {
        let r = file("r2.csv", "time,v(a)\n0,0\n1,1\n");
        let t = file("t2.csv", "time,v(b)\n0,0\n1,1\n");
        assert!(compare(&t, &r).unwrap_err().0.contains("other signals"));
    }

    // LoHuWiKa#176 C1: a row with a cell less or more is an error with file and line, no
    // panic; C2: equal files still compare.
    #[test]
    fn a_short_or_long_row_is_an_error_with_its_line() {
        let r = file("r7.csv", "time,v(a),v(b)\n0,0,0\n1,1,1\n2,2,2\n");
        assert!(compare(&r, &r).unwrap().iter().all(|e| e.nrms == 0.0));
        let short = file("t7.csv", "time,v(a),v(b)\n0,0,0\n1,1\n2,2,2\n");
        let e = compare(&short, &r).unwrap_err().0;
        assert_eq!(
            e,
            format!("{}: line 3: 2 cells, the header has 3", short.display())
        );
        let long = file("t8.csv", "time,v(a),v(b)\n0,0,0\n1,1,1\n2,2,2,2\n");
        let e = compare(&r, &long).unwrap_err().0;
        assert_eq!(
            e,
            format!("{}: line 4: 4 cells, the header has 3", long.display())
        );
    }

    // LoHuWiKa#176 edge cases: an empty file and a file with only the header.
    #[test]
    fn empty_file_and_header_only_are_errors() {
        let r = file("r9.csv", "time,v(a)\n0,0\n1,1\n");
        let empty = file("t9.csv", "");
        let e = compare(&empty, &r).unwrap_err().0;
        assert_eq!(
            e,
            format!("{}: line 1: empty file, no header", empty.display())
        );
        let header = file("t10.csv", "time,v(a)\n");
        for e in [compare(&header, &r), compare(&r, &header)] {
            let e = e.unwrap_err().0;
            assert_eq!(
                e,
                format!("{}: line 2: no rows after the header", header.display())
            );
        }
    }

    // LoHuWiKa#190 C2: "value not finite" names the file with the value, in both argument
    // orders; both files bad: the first one read (the reference) is named.
    #[test]
    fn a_value_that_is_not_finite_names_its_file() {
        let r = file("r11.csv", "time,v(a)\n0,0\n1,1\n2,2\n");
        let t = file("t11.csv", "time,v(a)\n0,0\n1,NaN\n2,2\n");
        for (test, reference) in [(&t, &r), (&r, &t)] {
            let e = compare(test, reference).unwrap_err().0;
            assert_eq!(e, format!("{}: value not finite at t = 1", t.display()));
        }
        let inf = file("r12.csv", "time,v(a)\n0,0\n1,inf\n2,2\n");
        let e = compare(&t, &inf).unwrap_err().0;
        assert_eq!(e, format!("{}: value not finite at t = 1", inf.display()));
        assert!(compare(&r, &r).unwrap()[0].nrms == 0.0);
    }

    #[test]
    fn a_jump_at_the_same_time_is_no_error_but_a_late_one_is() {
        let r = file("r3.csv", "time,v(a)\n0,0\n1,0\n1,5\n2,5\n");
        let same = file("t3.csv", "time,v(a)\n0,0\n0.5,0\n1,0\n1,5\n2,5\n");
        let e = compare(&same, &r).unwrap();
        assert!(e[0].peak < 1e-12 && e[0].nrms < 1e-12, "{e:?}");
        let late = file("t4.csv", "time,v(a)\n0,0\n1.1,0\n1.1,5\n2,5\n");
        let e = compare(&late, &r).unwrap();
        assert!((e[0].peak - 1.0).abs() < 1e-12, "{e:?}");
    }

    #[test]
    fn a_spike_of_either_side_is_found() {
        let flat = file("t5.csv", "time,v(a)\n0,0\n1,1\n4,1\n");
        let spike = file("t6.csv", "time,v(a)\n0,0\n1,1\n2,1\n2.1,9\n2.2,1\n4,1\n");
        assert!((compare(&spike, &flat).unwrap()[0].peak - 8.0).abs() < 1e-9);
        assert!((compare(&flat, &spike).unwrap()[0].peak - 8.0 / 9.0).abs() < 1e-9);
    }
}
