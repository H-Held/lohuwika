// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Limit lines of `lohuwika emi` (LoHuWiKa#105): shipped files below `library/emc` or an own one.

use super::Detector;
use crate::pdf_report::Failure;

const BUILTIN: [(&str, &str); 3] = [
    (
        "cispr32-a",
        include_str!("../../../../library/emc/cispr32-a.csv"),
    ),
    (
        "cispr32-b",
        include_str!("../../../../library/emc/cispr32-b.csv"),
    ),
    (
        "cispr25-5",
        include_str!("../../../../library/emc/cispr25-5.csv"),
    ),
];

/// First line that is no comment.
const HEAD: &str = "freq_hz,limit_dbuv,detector";

/// A part of a limit line without a gap: points by rising frequency, straight over the
/// logarithm of the frequency.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Segment {
    pub detector: Detector,
    pub points: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Limit {
    pub name: String,
    /// Artificial network the limit is meant for.
    pub network: Option<String>,
    pub segments: Vec<Segment>,
}

impl Limit {
    /// Shipped limit or file of this name.
    pub(super) fn load(name: &str) -> Result<Self, Failure> {
        if let Some((_, text)) = BUILTIN.iter().find(|(n, _)| *n == name) {
            return Self::parse(name, text);
        }
        match std::fs::read_to_string(name) {
            Ok(text) => Self::parse(name, &text),
            Err(_) => Err(Failure::code(
                "E1352",
                format!("unknown limit '{name}'; use cispr32-a, cispr32-b, cispr25-5 or a file"),
            )),
        }
    }

    fn parse(name: &str, text: &str) -> Result<Self, Failure> {
        let bad = |line: usize, what: &str| {
            Failure::code(
                "E1354",
                format!("invalid limit file '{name}':{line}: {what}"),
            )
        };
        let mut limit = Self {
            name: name.to_owned(),
            network: None,
            segments: Vec::new(),
        };
        let mut head = false;
        // Segment that the next row of a detector continues.
        let mut open: [Option<usize>; 3] = [None; 3];
        let mut last = [0.0; 3];
        let mut lines = 0;
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            lines = i + 1;
            if let Some(comment) = line.strip_prefix('#') {
                if let Some(n) = comment.trim().strip_prefix("network:") {
                    limit.network = Some(n.trim().to_owned());
                }
                continue;
            }
            if line.is_empty() {
                continue;
            }
            if !head {
                if line != HEAD {
                    return Err(bad(lines, &format!("expected the header '{HEAD}'")));
                }
                head = true;
                continue;
            }
            let cells: Vec<&str> = line.split(',').map(str::trim).collect();
            let [f, value, detector] = cells[..] else {
                return Err(bad(lines, "expected 3 values"));
            };
            let detector = Detector::parse(detector)
                .ok_or_else(|| bad(lines, "detector must be peak, qp or avg"))?;
            let d = detector as usize;
            let f = f.parse::<f64>().ok().filter(|f| f.is_finite() && *f > 0.0);
            let f = f.ok_or_else(|| bad(lines, "frequency must be a number above 0"))?;
            if f < last[d] {
                return Err(bad(lines, "frequencies of a detector must not fall"));
            }
            last[d] = f;
            if value == "-" {
                open[d] = None;
                continue;
            }
            let value = value.parse::<f64>().ok().filter(|v| v.is_finite());
            let value = value.ok_or_else(|| bad(lines, "limit must be a number or '-'"))?;
            let at = *open[d].get_or_insert_with(|| {
                limit.segments.push(Segment {
                    detector,
                    points: Vec::new(),
                });
                limit.segments.len() - 1
            });
            limit.segments[at].points.push((f, value));
        }
        if limit.segments.is_empty() {
            return Err(bad(lines, "no limit"));
        }
        Ok(limit)
    }

    /// Limit at `f` in dBµV, the lower one at a step; `None` in a gap.
    pub(super) fn at(&self, detector: Detector, f: f64) -> Option<f64> {
        // Frequencies are quotients: a line at the edge of a band belongs to it.
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-6 * b;
        let mut found: Option<f64> = None;
        for s in self.segments.iter().filter(|s| s.detector == detector) {
            let points = s.points.iter().filter(|p| same(f, p.0)).map(|p| p.1);
            let between = s.points.windows(2).filter_map(|w| {
                let ((f0, a), (f1, b)) = (w[0], w[1]);
                let part = || lohuwika_math::ln(f / f0) / lohuwika_math::ln(f1 / f0);
                (f0 < f && f < f1).then(|| a + (b - a) * part())
            });
            for v in points.chain(between) {
                found = Some(found.map_or(v, |x| x.min(v)));
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_limits() {
        let b = Limit::load("cispr32-b").expect("shipped");
        assert_eq!(b.network.as_deref(), Some("generic_lisn_50uh"));
        for (d, f, want) in [
            (Detector::QuasiPeak, 150e3, Some(66.0)),
            (Detector::QuasiPeak, 1e6, Some(56.0)),
            // The lower limit at a step.
            (Detector::QuasiPeak, 5e6, Some(56.0)),
            (Detector::Average, 6e6, Some(50.0)),
            (Detector::Average, 31e6, None),
            (Detector::Peak, 1e6, None),
        ] {
            assert_eq!(b.at(d, f), want, "{d:?} {f}");
        }
        // Straight over the logarithm: half of the way at the geometric mean.
        let mid = b.at(Detector::Average, (150e3_f64 * 500e3).sqrt());
        assert!((mid.expect("inside") - 51.0).abs() < 1e-9);
        let a = Limit::load("cispr32-a").expect("shipped");
        assert_eq!(a.at(Detector::QuasiPeak, 500e3), Some(73.0));
        assert_eq!(a.at(Detector::QuasiPeak, 499e3), Some(79.0));
        let c = Limit::load("cispr25-5").expect("shipped");
        assert_eq!(c.network.as_deref(), Some("generic_lisn_5uh"));
        assert_eq!(c.at(Detector::Average, 27e6), Some(24.0));
        assert_eq!(c.at(Detector::Peak, 400e3), None);
    }

    #[test]
    fn invalid_files_name_the_line() {
        for (text, want) in [
            (
                "a,b\n",
                "1: expected the header 'freq_hz,limit_dbuv,detector'",
            ),
            ("", "0: no limit"),
            (
                "freq_hz,limit_dbuv,detector\n1e6,50\n",
                "2: expected 3 values",
            ),
            (
                "freq_hz,limit_dbuv,detector\n1e6,50,rms\n",
                "2: detector must be peak, qp or avg",
            ),
            (
                "freq_hz,limit_dbuv,detector\n0,50,qp\n",
                "2: frequency must be a number above 0",
            ),
            (
                "freq_hz,limit_dbuv,detector\n2e6,50,qp\n1e6,50,qp\n",
                "3: frequencies of a detector must not fall",
            ),
            (
                "freq_hz,limit_dbuv,detector\n1e6,x,qp\n",
                "2: limit must be a number or '-'",
            ),
        ] {
            let e = Limit::parse("f", text).expect_err("invalid");
            assert_eq!(
                e.lines,
                [format!("error E1354: invalid limit file 'f':{want}")]
            );
        }
    }

    const HEADER: &str = "freq_hz,limit_dbuv,detector\n";

    fn parsed(rows: &str) -> Result<Limit, Vec<String>> {
        Limit::parse("f", &format!("{HEADER}{rows}")).map_err(|e| e.lines)
    }

    #[test]
    fn a_dash_ends_a_segment_and_the_gap_has_no_limit() {
        let l = parsed("1e6,50,qp\n2e6,50,qp\n2e6,-,qp\n3e6,40,qp\n4e6,40,qp\n").expect("valid");
        assert_eq!(l.segments.len(), 2);
        assert_eq!(l.at(Detector::QuasiPeak, 1.5e6), Some(50.0));
        assert_eq!(l.at(Detector::QuasiPeak, 2.5e6), None);
        assert_eq!(l.at(Detector::QuasiPeak, 3.5e6), Some(40.0));
    }

    #[test]
    fn detectors_have_their_own_frequency_order() {
        let l = parsed("2e6,50,qp\n1e6,40,avg\n").expect("valid");
        assert_eq!(l.at(Detector::Average, 1e6), Some(40.0));
        assert_eq!(l.at(Detector::QuasiPeak, 1e6), None);
    }

    #[test]
    fn a_frequency_within_one_millionth_is_on_the_line() {
        let l = parsed("1e6,50,qp\n2e6,50,qp\n").expect("valid");
        assert_eq!(l.at(Detector::QuasiPeak, 1e6 * (1.0 - 5e-7)), Some(50.0));
        assert_eq!(l.at(Detector::QuasiPeak, 1e6 * (1.0 - 2e-6)), None);
    }

    #[test]
    fn infinite_values_and_a_file_of_dashes_are_refused() {
        for (rows, want) in [
            ("inf,50,qp\n", "2: frequency must be a number above 0"),
            ("1e6,inf,qp\n", "2: limit must be a number or '-'"),
            ("1e6,-,qp\n", "2: no limit"),
        ] {
            let got = parsed(rows).expect_err("invalid");
            assert_eq!(
                got,
                [format!("error E1354: invalid limit file 'f':{want}")],
                "{rows}"
            );
        }
    }
}
