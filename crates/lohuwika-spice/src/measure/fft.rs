// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Spectrum of a signal (`.fft`) and its figures THD, SNR, SINAD, SFDR and ENOB, also as
//! `.meas tran <name> thd ...` (LoHuWiKa#060). Definitions: `docs/api/fft.md`.

use std::f64::consts::PI;

use lohuwika_core::sim::circuit::SimResult;

use super::{at_time, curve, ended, missing, Sig};
use crate::netlist::SourceLoc;

/// Fewest samples of the run in the window.
const MIN_SAMPLES: usize = 64;
/// Fewest and most points of the uniform grid.
pub(crate) const POINTS: std::ops::RangeInclusive<usize> = 64..=1 << 20;
/// Harmonics that count for THD.
const HARMONICS: std::ops::RangeInclusive<u32> = 2..=10;
/// A fundamental is at least this far above the median bin, in dB.
const CLEAR_DB: f64 = 10.0;
/// Chance that white noise alone passes for a fundamental.
const FALSE_PEAK: f64 = 1e-3;
/// Lines smaller than this part of the largest value are rounding.
const ROUNDING: f64 = 1e-12;
/// Magnitude of an empty bin, in dB.
const FLOOR_DB: f64 = -400.0;

/// Window function, periodic form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    Rect,
    Hann,
    Blackman,
}

impl Shape {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "rect" => Some(Self::Rect),
            "hann" => Some(Self::Hann),
            "blackman" => Some(Self::Blackman),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Rect => "rect",
            Self::Hann => "hann",
            Self::Blackman => "blackman",
        }
    }

    /// Value at the part `x` of the window.
    fn at(self, x: f64) -> f64 {
        let c = |k: f64| lohuwika_math::cos(2.0 * PI * k * x);
        match self {
            Self::Rect => 1.0,
            Self::Hann => 0.5 - 0.5 * c(1.0),
            Self::Blackman => 0.42 - 0.5 * c(1.0) + 0.08 * c(2.0),
        }
    }

    /// Bins on each side of a line that belong to it: half of the main lobe.
    fn half_lobe(self) -> usize {
        match self {
            Self::Rect => 1,
            Self::Hann => 2,
            Self::Blackman => 3,
        }
    }
}

/// Options of `.fft` and of the figures in `.meas`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Setup {
    pub from: f64,
    pub to: f64,
    /// `None`: the next power of 2 from the number of samples.
    pub points: Option<usize>,
    pub shape: Shape,
    /// `None`: the largest line.
    pub fund: Option<f64>,
}

/// Figure of a spectrum as a measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Figure {
    Thd,
    Snr,
    Sinad,
    Sfdr,
    Enob,
}

impl Figure {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "thd" => Some(Self::Thd),
            "snr" => Some(Self::Snr),
            "sinad" => Some(Self::Sinad),
            "sfdr" => Some(Self::Sfdr),
            "enob" => Some(Self::Enob),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Thd => "thd",
            Self::Snr => "snr",
            Self::Sinad => "sinad",
            Self::Sfdr => "sfdr",
            Self::Enob => "enob",
        }
    }

    pub(crate) fn unit(self) -> &'static str {
        match self {
            Self::Thd => "%",
            Self::Snr | Self::Sinad | Self::Sfdr => "dB",
            Self::Enob => "bit",
        }
    }

    pub(super) fn of(self, s: &Spectrum) -> f64 {
        match self {
            Self::Thd => s.thd_percent,
            Self::Snr => s.snr_db,
            Self::Sinad => s.sinad_db,
            Self::Sfdr => s.sfdr_db,
            Self::Enob => s.enob,
        }
    }
}

/// One `.fft` line.
#[derive(Debug, Clone, PartialEq)]
pub struct Fft {
    pub(crate) sig: Sig,
    pub(crate) setup: Setup,
    pub(crate) loc: SourceLoc,
}

/// One frequency of a [`Spectrum`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bin {
    pub freq_hz: f64,
    /// Amplitude (peak) in dB of 1 V or 1 A, at least -400.
    pub magnitude_db: f64,
    /// Phase of the cosine at the start of the window, above -180 up to 180.
    pub phase_deg: f64,
}

/// Spectrum of a signal and its figures. A figure without a value is not finite, for example
/// the THD when every harmonic is above the Nyquist frequency.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrum {
    /// From 0 Hz to the Nyquist frequency.
    pub bins: Vec<Bin>,
    pub fundamental_hz: f64,
    /// Amplitude (peak) of the fundamental in V or A.
    pub amplitude: f64,
    pub thd_percent: f64,
    pub snr_db: f64,
    pub sinad_db: f64,
    pub sfdr_db: f64,
    /// Effective number of bits.
    pub enob: f64,
    /// Harmonics that were not counted, because they are above the Nyquist frequency.
    pub above_nyquist: Vec<u32>,
}

impl Fft {
    /// The signal as written: `v(out)`, `v(a,b)`, `i(r1)`.
    #[must_use]
    pub fn signal(&self) -> &str {
        &self.sig.text
    }

    /// Unit of the amplitude: `V` or `A`.
    #[must_use]
    pub fn unit(&self) -> &'static str {
        if self.sig.volts {
            "V"
        } else {
            "A"
        }
    }

    /// Name of the window function: `rect`, `hann` or `blackman`.
    #[must_use]
    pub fn window(&self) -> &'static str {
        self.setup.shape.name()
    }

    /// Spectrum of the signal in the result of the run.
    ///
    /// ```
    /// use lohuwika_spice::import::{build_simulation, ImportOptions};
    /// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
    ///
    /// let deck = read_spice_text(
    ///     "t\nV1 a 0 SIN(0 2 1k)\nR1 a 0 1k\n.tran 1u 10m 0 1u\n.fft v(a)\n.end\n",
    ///     ".",
    ///     "f.cir",
    ///     &ReadOptions::default(),
    /// );
    /// let sim = build_simulation(&flatten(&deck, &FlattenOptions::default()), &ImportOptions::default())
    ///     .expect("valid netlist");
    /// let result = sim.circuit.run(&sim.settings).expect("run");
    /// let s = sim.ffts[0].spectrum(&result).expect("spectrum");
    /// assert!((s.fundamental_hz - 1e3).abs() < 1.0);
    /// assert!((s.amplitude - 2.0).abs() < 1e-3);
    /// ```
    ///
    /// # Errors
    /// Code and text: `E1005` (`fund` outside the spectrum), `E1030` (too few samples, or the run
    /// ended early before the end of the window), `E1031` (no fundamental found).
    pub fn spectrum(&self, r: &SimResult) -> Result<Spectrum, (String, String)> {
        // After an early end the curve would hold its last value (LoHuWiKa#273).
        let cut = ended(r).and_then(|end| missing(self.setup.to, end));
        let spectrum = match cut {
            Some(why) => Err(format!("E1030: {why}")),
            None => spectrum(&curve(&self.sig.probe, r), &self.setup),
        };
        spectrum.map_err(|e| {
            let (code, why) = e.split_once(": ").unwrap_or(("", &e));
            (code.to_owned(), format!(".fft {}: {why}", self.sig.text))
        })
    }

    /// `E1073` at the line of the directive, for a run that keeps no rows.
    #[must_use]
    pub fn needs_rows(&self) -> crate::import::Diagnostic {
        crate::import::Diagnostic::new(
            &self.loc,
            format!(
                "E1073: .fft {}: needs the whole run, not with --record none",
                self.sig.text
            ),
        )
    }
}

/// Decibels of a power ratio.
fn db(power: f64) -> f64 {
    10.0 * lohuwika_math::ln(power) / std::f64::consts::LN_10
}

/// Angle of `x + j y` in degrees, above -180 up to 180; 0 for no length.
fn degrees(y: f64, x: f64) -> f64 {
    let a = |r: f64| lohuwika_math::atan(r) * 180.0 / PI;
    if x == 0.0 && y == 0.0 {
        0.0
    } else if x.abs() >= y.abs() {
        match (x > 0.0, y >= 0.0) {
            (true, _) => a(y / x),
            (false, true) => 180.0 + a(y / x),
            (false, false) => a(y / x) - 180.0,
        }
    } else if y > 0.0 {
        90.0 - a(x / y)
    } else {
        -90.0 - a(x / y)
    }
}

/// Power per bin and the bins that already belong to a line.
struct Lines {
    power: Vec<f64>,
    taken: Vec<bool>,
}

impl Lines {
    /// The largest bin next to `k`.
    fn top(&self, k: usize) -> usize {
        let near = k.saturating_sub(1).max(1)..=(k + 1).min(self.power.len() - 1);
        near.fold(k, |a, b| if self.power[b] > self.power[a] { b } else { a })
    }

    /// Take the line at `k`: `half` bins on each side and, up to `reach` bins, those where the
    /// power still falls (the skirt of a line between two bins). Returns the new bins.
    fn take(&mut self, k: usize, half: usize, reach: f64) -> Vec<usize> {
        let last = self.power.len() - 1;
        let mut found = vec![k];
        for up in [false, true] {
            let mut at = k;
            for d in 1.. {
                let next = if up { at + 1 } else { at - 1 };
                let skirt = d as f64 <= reach && self.power[at] > 0.0;
                if next == 0 || next > last {
                    break;
                }
                if d > half && !(skirt && self.power[next] < self.power[at]) {
                    break;
                }
                found.push(next);
                at = next;
            }
        }
        found.retain(|&b| !std::mem::replace(&mut self.taken[b], true));
        found
    }

    fn sum(&self, bins: &[usize]) -> f64 {
        bins.iter().map(|&b| self.power[b]).sum()
    }

    /// Sum of the bins that belong to no line.
    fn rest(&self) -> f64 {
        let free = self.power.iter().zip(&self.taken).filter(|(_, t)| !**t);
        free.map(|(p, _)| p).sum()
    }
}

/// Whether `top` stands out of the bins: [`CLEAR_DB`] above their median, and more than the
/// largest of as many bins of white noise. Their power has an exponential distribution, so the
/// largest of `n` stays below `ln(n / p) / ln 2` medians with the probability `1 - p`.
fn clear(power: &[f64], top: f64) -> bool {
    let mut sorted = power.to_vec();
    let half = sorted.len() / 2;
    let (_, &mut median, _) = sorted.select_nth_unstable_by(half, f64::total_cmp);
    let noise = lohuwika_math::ln(power.len() as f64 / FALSE_PEAK) / std::f64::consts::LN_2;
    let limit = lohuwika_math::powf(10.0, CLEAR_DB / 10.0).max(noise);
    top >= limit * median
}

/// Spectrum of a curve. The error starts with its code.
pub(super) fn spectrum(c: &[(f64, f64)], s: &Setup) -> Result<Spectrum, String> {
    let samples = c.iter().filter(|p| p.0 >= s.from && p.0 <= s.to).count();
    if samples < MIN_SAMPLES {
        return Err(format!(
            "E1030: only {samples} samples in window, need {MIN_SAMPLES}"
        ));
    }
    let n = s
        .points
        .unwrap_or_else(|| samples.next_power_of_two().min(*POINTS.end()));
    let span = s.to - s.from;
    // The end of the window is the start of the next period: not a point of the grid.
    let part = |k: usize| k as f64 / n as f64;
    let window: Vec<f64> = (0..n).map(|k| s.shape.at(part(k))).collect();
    let mut re: Vec<f64> = (0..n)
        .map(|k| at_time(c, s.from + span * part(k)))
        .collect();
    let gain: f64 = window.iter().sum();
    let energy: f64 = window.iter().map(|w| w * w).sum();
    // Without the mean, or its main lobe would cover the lowest bins.
    let largest = re.iter().fold(0.0, |a: f64, x| a.max(x.abs()));
    let mean = re.iter().zip(&window).map(|(x, w)| x * w).sum::<f64>() / gain;
    for (x, w) in re.iter_mut().zip(&window) {
        *x = (*x - mean) * w;
    }
    let mut im = vec![0.0; n];
    lohuwika_math::fft::transform(&mut re, &mut im);

    let nyquist = n / 2;
    let bins = (0..=nyquist)
        .map(|k| {
            // Two halves of a line, but only one at 0 Hz and at the Nyquist frequency.
            let (x, y, sides) = match k {
                0 => (mean * gain, 0.0, 1.0),
                _ if k == nyquist => (re[k], im[k], 1.0),
                _ => (re[k], im[k], 2.0),
            };
            let size = sides / gain;
            Bin {
                freq_hz: k as f64 / span,
                magnitude_db: db((x * x + y * y) * size * size).max(FLOOR_DB),
                phase_deg: degrees(y, x),
            }
        })
        .collect();

    let power = (0..nyquist).map(|k| re[k] * re[k] + im[k] * im[k]);
    let mut lines = Lines {
        power: power.collect(),
        taken: vec![false; nyquist],
    };
    lines.power[0] = 0.0;
    lines.taken[0] = true;
    let half = s.shape.half_lobe();
    let (top, reach) = match s.fund {
        Some(f) => {
            let at = f * span;
            if !(at >= 1.0 && at < nyquist as f64 - 0.5) {
                return Err(format!(
                    "E1005: fund={f} not between {} and {} Hz",
                    1.0 / span,
                    nyquist as f64 / span
                ));
            }
            // In range, checked above.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            (lines.top(at.round() as usize), at / 2.0)
        }
        None => {
            let top = (1..nyquist).fold(1, |a, b| {
                if lines.power[b] > lines.power[a] {
                    b
                } else {
                    a
                }
            });
            let floor = ROUNDING * largest * gain;
            if lines.power[top] <= floor * floor || !clear(&lines.power[1..], lines.power[top]) {
                return Err("E1031: no fundamental found; set fund=<f>".to_owned());
            }
            (top, top as f64 / 2.0)
        }
    };
    let own = lines.take(top, half, reach);
    let signal = lines.sum(&own);
    // Centre of the line: exact for a sine between two bins as far as its skirt was taken.
    let centre = own.iter().map(|&b| b as f64 * lines.power[b]).sum::<f64>() / signal;
    let fundamental_hz = s.fund.unwrap_or(centre / span);
    let largest_other = lines.power.iter().zip(&lines.taken).filter(|(_, t)| !**t);
    let spur = largest_other.map(|(p, _)| *p).fold(0.0, f64::max);

    let (mut distortion, mut counted) = (0.0, false);
    let mut above_nyquist = Vec::new();
    for k in HARMONICS {
        let at = f64::from(k) * fundamental_hz * span;
        if at.round() >= nyquist as f64 {
            above_nyquist.push(k);
            continue;
        }
        // Below the Nyquist bin, checked above.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let bin = lines.top(at.round() as usize);
        let own = lines.take(bin, half, reach);
        distortion += lines.sum(&own);
        counted = true;
    }
    let noise = lines.rest();
    let sinad_db = db(signal / (noise + distortion));
    Ok(Spectrum {
        bins,
        fundamental_hz,
        amplitude: 2.0 * (signal / (energy * n as f64)).sqrt(),
        thd_percent: if counted {
            100.0 * (distortion / signal).sqrt()
        } else {
            f64::NAN
        },
        snr_db: db(signal / noise),
        sinad_db,
        sfdr_db: db(lines.power[top] / spur),
        enob: (sinad_db - 1.76) / 6.02,
        above_nyquist,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_math::random::Random;

    fn setup(shape: Shape) -> Setup {
        Setup {
            from: 0.0,
            to: 1.0,
            points: Some(4096),
            shape,
            fund: None,
        }
    }

    /// `f(t)` at 4097 equal times from 0 to 1.
    fn sampled(f: impl Fn(f64) -> f64) -> Vec<(f64, f64)> {
        let t = |k: usize| k as f64 / 4096.0;
        (0..=4096).map(|k| (t(k), f(t(k)))).collect()
    }

    fn sine(f: f64, t: f64) -> f64 {
        lohuwika_math::sin(2.0 * PI * f * t)
    }

    const SHAPES: [Shape; 3] = [Shape::Rect, Shape::Hann, Shape::Blackman];

    #[test]
    fn figures_of_known_lines() {
        // 2 V at 50 Hz, 20 mV and 15 mV at the harmonics 2 and 3, 10 mV at 777 Hz (no harmonic).
        let c = sampled(|t| {
            0.5 + 2.0 * sine(50.0, t)
                + 0.02 * sine(100.0, t)
                + 0.015 * sine(150.0, t)
                + 0.01 * sine(777.0, t)
        });
        for shape in SHAPES {
            let s = spectrum(&c, &setup(shape)).expect("spectrum");
            let near = |got: f64, want: f64| {
                assert!(
                    (got - want).abs() < 1e-6 * want.abs(),
                    "{shape:?} {got} {want}"
                );
            };
            near(s.fundamental_hz, 50.0);
            near(s.amplitude, 2.0);
            near(s.thd_percent, 1.25);
            near(s.snr_db, 20.0 * 200f64.log10());
            let both = (0.0004_f64 + 0.000225 + 0.0001).sqrt();
            near(s.sinad_db, 20.0 * (2.0 / both).log10());
            near(s.sfdr_db, 40.0);
            near(s.enob, (s.sinad_db - 1.76) / 6.02);
            assert!(s.above_nyquist.is_empty());
            // 0 Hz, the line and its phase: sin is cos 90 degrees later.
            assert_eq!(s.bins.len(), 2049);
            near(s.bins[0].magnitude_db, 20.0 * 0.5f64.log10());
            near(s.bins[50].magnitude_db, 20.0 * 2f64.log10());
            near(s.bins[50].phase_deg, -90.0);
            near(s.bins[2048].freq_hz, 2048.0);
        }
    }

    #[test]
    fn a_line_between_two_bins_keeps_frequency_and_amplitude() {
        // The side lobes of Blackman start at -58 dB and do not fall from bin to bin, so its
        // skirt ends there.
        for (shape, sinad) in [(Shape::Hann, 80.0), (Shape::Blackman, 58.0)] {
            for f in [40.1, 40.25, 40.5, 40.9] {
                let s = spectrum(&sampled(|t| 3.0 * sine(f, t)), &setup(shape)).expect("spectrum");
                assert!((s.fundamental_hz - f).abs() < 1e-3, "{shape:?} {f}: {s:?}");
                assert!((s.amplitude - 3.0).abs() < 1e-4, "{shape:?} {f}");
                assert!(s.sinad_db > sinad, "{shape:?} {f}: {}", s.sinad_db);
            }
        }
    }

    #[test]
    fn harmonics_above_nyquist_are_left_out() {
        let mut o = setup(Shape::Hann);
        let s = spectrum(&sampled(|t| sine(500.0, t)), &o).expect("spectrum");
        assert_eq!(s.above_nyquist, [5, 6, 7, 8, 9, 10]);
        assert!(s.thd_percent < 1e-6);
        o.fund = Some(1700.0);
        let s = spectrum(&sampled(|t| sine(1700.0, t)), &o).expect("spectrum");
        assert_eq!(s.above_nyquist, [2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert!(s.thd_percent.is_nan());
        assert!(s.sinad_db > 200.0);
    }

    #[test]
    fn errors_name_the_reason() {
        let c = sampled(|t| sine(50.0, t));
        let mut o = setup(Shape::Hann);
        assert_eq!(
            spectrum(&c[..63], &o),
            Err("E1030: only 63 samples in window, need 64".to_owned())
        );
        assert!(spectrum(&c[..64], &o).is_ok());
        let none = "E1031: no fundamental found; set fund=<f>";
        assert_eq!(spectrum(&sampled(|_| 1.5), &o), Err(none.to_owned()));
        for f in [0.5, 2048.0, 1e9] {
            o.fund = Some(f);
            assert_eq!(
                spectrum(&c, &o),
                Err(format!("E1005: fund={f} not between 1 and 2048 Hz"))
            );
        }
    }

    /// White noise is no fundamental in 200 of 200 cases. A sine 11 dB below the power of the
    /// noise is one: `0.4^2 * 4096 / 6` = 109 times the mean bin (Hann), the limit is 21.
    #[test]
    fn noise_is_no_fundamental() {
        let mut r = Random::new(60);
        for k in 0..200 {
            let noise: Vec<f64> = (0..=4096).map(|_| r.gauss()).collect();
            let with = |a: f64| {
                let mut c = sampled(|t| a * sine(300.0, t));
                c.iter_mut().zip(&noise).for_each(|(p, x)| p.1 += x);
                spectrum(&c, &setup(Shape::Hann))
            };
            assert!(with(0.0).is_err_and(|e| e.starts_with("E1031")), "{k}");
            let s = with(0.4).expect("fundamental");
            assert!((s.fundamental_hz - 300.0).abs() < 1.0, "{k}");
        }
    }

    #[test]
    fn angles_of_all_directions() {
        for a in -179..=180 {
            let r = f64::from(a) * PI / 180.0;
            let got = degrees(2.0 * lohuwika_math::sin(r), 2.0 * lohuwika_math::cos(r));
            assert!((got - f64::from(a)).abs() < 1e-9, "{a}: {got}");
        }
        assert_eq!(degrees(0.0, 0.0), 0.0);
    }
}
