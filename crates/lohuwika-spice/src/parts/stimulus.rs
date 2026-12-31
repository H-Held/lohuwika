// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Driving quantities (LoHuWiKa#012, library/SPEC.md section 6.3): the `.stim` lines of a
//! netlist and the `stim` of a reference test as waveforms of the drives.

use std::path::{Path, PathBuf};

use lohuwika_core::noise::low_pass;
use lohuwika_core::sim::circuit::{Interference, WavePoint, Waveform};
use lohuwika_libformat::measurement::{self, Measurement};
use lohuwika_libformat::part::def::{DriveDef, TestDriveDef};
use lohuwika_libformat::paths::{join_display, parent_display};
use lohuwika_libformat::stimulus::{self, Mode};
use lohuwika_libformat::util::fmt_g;

use super::library::{PartError, PartLibrary, Place};
use crate::netlist::FlatNetlist;

/// Length of the edge before a step in s, and as a part of the time: the solver takes two
/// times closer than 1e-12 of the time as one.
const EDGE: f64 = 0.5e-9;
const EDGE_PART: f64 = 1e-11;

/// A value counts as outside of the limits from this relative distance on: `90 km/h` in m/s
/// is no clamped value at a limit of 25.
const ROUNDING: f64 = 1e-9;

/// Stimulus of one drive of one instance.
#[derive(Debug, Clone)]
pub(crate) struct Stimulus {
    /// Flattened instance name.
    pub instance: String,
    /// Instance as written.
    pub shown: String,
    /// Drive (lower case).
    pub drive: String,
    pub mode: Mode,
    /// Folder of relative file paths, and the same for messages.
    dir: PathBuf,
    shown_dir: String,
    pub place: Place,
}

/// Content of a file that a stimulus read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StimulusFile {
    /// Path as shown in messages.
    pub path: String,
    /// Checksum of the bytes (FNV-1a, 64 bit).
    pub sum: u64,
}

/// Values of a drive over the time.
#[derive(Debug, Clone)]
pub(crate) enum Shape {
    /// Straight lines, constant outside.
    Points(Vec<(f64, f64)>),
    Sine {
        offset: f64,
        amplitude: f64,
        frequency: f64,
        /// In turns.
        phase: f64,
    },
    Random {
        mean: f64,
        sigma: f64,
        bandwidth: f64,
        seed: u64,
    },
}

/// A drive of an instance with its values.
#[derive(Debug, Clone)]
pub(crate) struct DrivePlan {
    /// Instance as written.
    pub instance: String,
    pub drive: String,
    pub min: f64,
    pub max: f64,
    pub shape: Shape,
    pub file: Option<StimulusFile>,
}

/// A drive whose stimulus leaves the limits `min` and `max` (LoHuWiKa#012).
#[derive(Debug, Clone, PartialEq)]
pub struct DriveClamp {
    /// Instance as written in the `.stim` line.
    pub instance: String,
    /// Name of the drive.
    pub drive: String,
    /// Lowest value; minus infinity: none.
    pub min: f64,
    /// Highest value; infinity: none.
    pub max: f64,
    /// The stimulus without the limits.
    raw: Waveform,
}

impl DriveClamp {
    /// The stimulus is outside of the limits at the time `t`.
    #[must_use]
    pub fn clamps_at(&self, t: f64) -> bool {
        outside(self.raw.at(t), self.min, self.max)
    }

    /// `W0260 drive 'x' of 'X1' clamped to [0, 10] 5 times`.
    #[must_use]
    pub fn text(&self, times: usize) -> String {
        format!(
            "W0260 drive '{}' of '{}' clamped to [{}, {}] {times} times",
            self.drive,
            self.instance,
            fmt_g(self.min),
            fmt_g(self.max)
        )
    }
}

fn outside(v: f64, min: f64, max: f64) -> bool {
    v < min - ROUNDING * min.abs() || v > max + ROUNDING * max.abs()
}

/// The `.stim` lines of `net`.
pub(crate) fn stimuli(net: &FlatNetlist) -> Result<Vec<Stimulus>, Vec<PartError>> {
    let mut found: Vec<Stimulus> = Vec::new();
    let mut errors = Vec::new();
    for d in net.directives.iter().filter(|d| d.name == ".stim") {
        let place = Place {
            file: d.loc.file.clone(),
            line: d.loc.line,
            col: d.loc.col,
        };
        let text = d.tokens.get(1).map_or("", String::as_str).trim();
        let word = |text: &str| -> (String, String) {
            let (a, b) = text
                .split_once(|c: char| c.is_ascii_whitespace())
                .unwrap_or((text, ""));
            (a.to_owned(), b.trim_start().to_owned())
        };
        let (shown, rest) = word(text);
        let (drive, rest) = word(&rest);
        if drive.is_empty() {
            let text = ".stim: expected .stim <instance> <drive> <mode> <arguments>";
            errors.push(PartError::new("E0270", &place, text));
            continue;
        }
        let (instance, drive) = (shown.to_ascii_lowercase(), drive.to_ascii_lowercase());
        if let Some(first) = found
            .iter()
            .find(|s| s.instance == instance && s.drive == drive)
        {
            let at = &first.place;
            let text = format!(
                "drive '{drive}' of '{shown}' has two .stim lines, the first at {}:{}",
                at.file, at.line
            );
            errors.push(PartError::new("E0272", &place, text));
            continue;
        }
        match stimulus::parse(&rest) {
            Ok(mode) => found.push(Stimulus {
                instance,
                shown,
                drive,
                mode,
                dir: Path::new(&place.file)
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_default(),
                shown_dir: parent_display(&place.file),
                place,
            }),
            Err(e) => errors.push(PartError::new(e.code, &place, e.message)),
        }
    }
    if errors.is_empty() {
        Ok(found)
    } else {
        Err(errors)
    }
}

/// The error of a stimulus for an instance that is no library part.
pub(crate) fn no_instance(s: &Stimulus) -> PartError {
    let text = format!(".stim: no library part instance '{}'", s.shown);
    PartError::new("E0271", &s.place, text)
}

impl Stimulus {
    /// Stimulus of a reference test for the instance `instance`.
    pub(crate) fn of_test(
        t: &TestDriveDef,
        instance: &str,
        place: Place,
    ) -> Result<Self, PartError> {
        let mode =
            stimulus::parse(&t.text).map_err(|e| PartError::new(e.code, &place, e.message))?;
        Ok(Self {
            instance: instance.to_owned(),
            shown: instance.to_owned(),
            drive: t.drive.clone(),
            mode,
            dir: t.dir.clone(),
            shown_dir: parent_display(&place.file),
            place,
        })
    }

    /// The values for the drive `d`.
    pub(crate) fn plan(&self, d: &DriveDef, library: &PartLibrary) -> Result<DrivePlan, PartError> {
        let mut file = None;
        let shape = match &self.mode {
            Mode::Constant(v) => Shape::Points(vec![(0.0, *v)]),
            Mode::Steps(steps) => Shape::Points(edges(steps, d.default)),
            Mode::Ramp {
                from,
                to,
                start,
                end,
            } => Shape::Points(from_zero(vec![(*start, *from), (*end, *to)])),
            Mode::Sine {
                offset,
                amplitude,
                frequency,
                phase,
            } => Shape::Sine {
                offset: *offset,
                amplitude: *amplitude,
                frequency: *frequency,
                phase: phase / 360.0,
            },
            Mode::Random {
                mean,
                sigma,
                bandwidth,
                seed,
            } => Shape::Random {
                mean: *mean,
                sigma: *sigma,
                bandwidth: *bandwidth,
                seed: *seed,
            },
            Mode::Pwl { file: path, column } => {
                let shown = if Path::new(path).is_absolute() {
                    path.replace('\\', "/")
                } else {
                    join_display(&self.shown_dir, path)
                };
                let (m, read) = self.read(&self.dir.join(path), &shown)?;
                file = Some(read);
                self.column(&m, column.as_deref(), d)?
            }
            Mode::Profile(name) => {
                let (path, shown) = library
                    .profile(name)
                    .map_err(|text| PartError::new("E0270", &self.place, text))?;
                let (m, read) = self.read(&path, &shown)?;
                file = Some(read);
                self.column(&m, None, d)?
            }
        };
        Ok(DrivePlan {
            instance: self.shown.clone(),
            drive: d.name.clone(),
            min: d.min.unwrap_or(f64::NEG_INFINITY),
            max: d.max.unwrap_or(f64::INFINITY),
            shape,
            file,
        })
    }

    fn read(&self, path: &Path, shown: &str) -> Result<(Measurement, StimulusFile), PartError> {
        let bad = |e: measurement::MeasurementError| PartError::new(e.code, &self.place, e.message);
        let bytes = std::fs::read(path).map_err(|_| bad(measurement::unreadable(shown)))?;
        let m = measurement::parse(&String::from_utf8_lossy(&bytes), shown).map_err(bad)?;
        let sum = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
        let path = shown.to_owned();
        Ok((m, StimulusFile { path, sum }))
    }

    /// Column of a file in the unit of the drive.
    fn column(
        &self,
        m: &Measurement,
        name: Option<&str>,
        d: &DriveDef,
    ) -> Result<Shape, PartError> {
        let column = m
            .choose(name)
            .map_err(|e| PartError::new(e.code, &self.place, e.message))?;
        let Some(values) = column.in_unit(&d.unit) else {
            let text = format!(
                "drive '{}' of '{}' needs unit {}, {} gives {}",
                d.name,
                self.shown,
                d.unit,
                self.mode.name(),
                column.unit
            );
            return Err(PartError::new("E0265", &self.place, text));
        };
        let points = m.time.iter().copied().zip(values).collect();
        Ok(Shape::Points(from_zero(points)))
    }
}

impl DrivePlan {
    /// The drive without a stimulus.
    pub(crate) fn default_of(d: &DriveDef, instance: &str) -> Self {
        Self {
            instance: instance.to_owned(),
            drive: d.name.clone(),
            min: d.min.unwrap_or(f64::NEG_INFINITY),
            max: d.max.unwrap_or(f64::INFINITY),
            shape: Shape::Points(vec![(0.0, d.default)]),
            file: None,
        }
    }

    pub(crate) fn is_random(&self) -> bool {
        matches!(self.shape, Shape::Random { .. })
    }

    /// Source waveform up to the time `stop`, and the limits if the stimulus leaves them.
    pub(crate) fn waveform(
        &self,
        stop: f64,
    ) -> lohuwika_core::Result<(Waveform, Option<DriveClamp>)> {
        let (min, max) = (self.min, self.max);
        let (raw, wave, leaves) = match &self.shape {
            Shape::Sine {
                offset,
                amplitude,
                frequency,
                phase,
            } => {
                let sine = |min, max| Waveform {
                    special: Some(Interference::CutSine {
                        offset: *offset,
                        amplitude: *amplitude,
                        frequency: *frequency,
                        phase: *phase,
                        min,
                        max,
                    }),
                    ..Waveform::default()
                };
                let peak = amplitude.abs();
                let leaves = outside(offset - peak, min, max) || outside(offset + peak, min, max);
                let raw = sine(f64::NEG_INFINITY, f64::INFINITY);
                (raw, sine(min, max), leaves)
            }
            Shape::Points(points) => {
                let point = |&(time, volts): &(f64, f64)| WavePoint { time, volts };
                trace(points.iter().map(point).collect(), min, max)
            }
            Shape::Random {
                mean,
                sigma,
                bandwidth,
                seed,
            } => trace(low_pass(*mean, *sigma, *bandwidth, *seed, stop)?, min, max),
        };
        let clamp = leaves.then(|| DriveClamp {
            instance: self.instance.clone(),
            drive: self.drive.clone(),
            min,
            max,
            raw,
        });
        Ok((wave, clamp))
    }
}

/// Raw and clamped waveform of `points`, and whether the points leave the limits.
fn trace(points: Vec<WavePoint>, min: f64, max: f64) -> (Waveform, Waveform, bool) {
    let wave = |trace| Waveform {
        trace,
        ..Waveform::default()
    };
    let leaves = points.iter().any(|p| outside(p.volts, min, max));
    let cut = clamped(&points, min, max);
    (wave(points), wave(cut), leaves)
}

/// The straight lines through `points` between `min` and `max`, with a point at every
/// crossing.
fn clamped(points: &[WavePoint], min: f64, max: f64) -> Vec<WavePoint> {
    let mut out: Vec<WavePoint> = Vec::with_capacity(points.len());
    for (k, p) in points.iter().enumerate() {
        if let Some(a) = k.checked_sub(1).map(|k| points[k]) {
            let mut limits = [min, max];
            if p.volts < a.volts {
                limits.reverse();
            }
            for limit in limits {
                if (a.volts - limit) * (p.volts - limit) < 0.0 {
                    let share = (limit - a.volts) / (p.volts - a.volts);
                    let time = (a.time + share * (p.time - a.time)).clamp(a.time, p.time);
                    out.push(WavePoint { time, volts: limit });
                }
            }
        }
        out.push(WavePoint {
            time: p.time,
            volts: p.volts.clamp(min, max),
        });
    }
    out
}

/// `points` from the time 0 on: a point at 0 takes the place of those before.
fn from_zero(points: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    let late = points.partition_point(|p| p.0 < 0.0);
    if late == 0 {
        return points;
    }
    let (t0, v0) = points[late - 1];
    let start = match points.get(late) {
        Some(&(t1, v1)) => v0 + (v1 - v0) * (0.0 - t0) / (t1 - t0),
        None => v0,
    };
    let mut out = vec![(0.0, start)];
    out.extend(points[late..].iter().filter(|p| p.0 > 0.0));
    out
}

/// Steps as straight lines: each value holds from its time on, after an edge that ends there.
/// `before`: the value before the first step.
fn edges(steps: &[(f64, f64)], before: f64) -> Vec<(f64, f64)> {
    let late = steps.partition_point(|s| s.0 <= 0.0);
    let mut last = (0.0, late.checked_sub(1).map_or(before, |k| steps[k].1));
    let mut out = vec![last];
    for &(t, v) in &steps[late..] {
        let edge = EDGE.max(EDGE_PART * t).min(0.5 * (t - last.0));
        out.push((t - edge, last.1));
        out.push((t, v));
        last = (t, v);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::parse_spice_number;

    fn wave(points: &[(f64, f64)]) -> Vec<WavePoint> {
        let point = |&(time, volts): &(f64, f64)| WavePoint { time, volts };
        points.iter().map(point).collect()
    }

    #[test]
    fn steps_hold_their_value_from_their_time_on() {
        let w = Waveform {
            trace: wave(&edges(&[(1e-3, 3.0), (2e-3, 2.0)], 7.0)),
            ..Waveform::default()
        };
        let times = [0.0, 0.999_999e-3, 1e-3, 1.5e-3, 2e-3, 1.0];
        assert_eq!(times.map(|t| w.at(t)), [7.0, 7.0, 3.0, 3.0, 2.0, 2.0]);
        // Steps before the start: the last of them counts.
        assert_eq!(edges(&[(-2.0, 1.0), (0.0, 4.0)], 7.0), [(0.0, 4.0)]);
    }

    #[test]
    fn points_before_the_start_are_cut() {
        assert_eq!(
            from_zero(vec![(-1.0, 0.0), (1.0, 4.0)]),
            [(0.0, 2.0), (1.0, 4.0)]
        );
        assert_eq!(from_zero(vec![(-2.0, 1.0), (-1.0, 3.0)]), [(0.0, 3.0)]);
        assert_eq!(from_zero(vec![(-1.0, 1.0), (0.0, 3.0)]), [(0.0, 3.0)]);
    }

    #[test]
    fn clamped_lines_bend_where_they_cross_a_limit() {
        let points = wave(&[(0.0, -5.0), (3.0, 25.0), (4.0, 5.0)]);
        let cut = clamped(&points, 0.0, 10.0);
        let want = [
            (0.0, 0.0),
            (0.5, 0.0),
            (1.5, 10.0),
            (3.0, 10.0),
            (3.75, 10.0),
            (4.0, 5.0),
        ];
        assert_eq!(cut, wave(&want));
    }

    /// The numbers of a stimulus are those of the netlist.
    #[test]
    fn numbers_are_spice_numbers() {
        for text in [
            "1", "-2.5", "+.5", "3.", "1k", "2meg", "2M", "5u", "1.5e-3", "1e3k", "10us", "4.5V",
            "7n", "1p", "2f", "1g", "1t", "", "x", "1k2", ".", "1..2", "--1", "1e400", "1e",
        ] {
            assert_eq!(stimulus::number(text), parse_spice_number(text), "{text}");
        }
        // No decimal scale: refused here.
        assert_eq!(stimulus::number("1mil"), None);
    }
}
