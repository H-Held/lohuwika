// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Noise sources (LoHuWiKa#230): source waveforms from a seed, made before the run.
//!
//! The same seed and values give the same bits on every system, and a longer run only
//! continues the series: its first part stays the same.

use crate::error::{invalid, Result};
use crate::sim::circuit::interference::RippleShape;
use crate::sim::circuit::{Interference, WavePoint, Waveform};

/// Most points of a series. It is made before the run, so this limits its memory (16 MB).
pub const MAX_POINTS: usize = 1_000_000;

/// Points per period of the highest frequency of white and pink noise. The filter of white
/// noise makes up for the straight lines between the points, that of pink noise does not.
const WHITE_POINTS: f64 = 4.0;
const PINK_POINTS: f64 = 8.0;

/// The filter of white noise has `2 * HALF + 1` coefficients.
const HALF: usize = 32;

/// Random numbers from a seed (SplitMix64).
///
/// ```
/// use lohuwika_core::noise::Random;
/// let (mut a, mut b) = (Random::new(7), Random::new(7));
/// assert_eq!(a.uniform(), b.uniform());
/// assert_ne!(Random::new(7).normal(), Random::new(8).normal());
/// ```
#[derive(Debug, Clone)]
pub struct Random(u64);

impl Random {
    /// Generator with `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// Evenly distributed in (0, 1].
    pub fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // 53 random bits.
        ((z >> 11) as f64 + 1.0) / (1u64 << 53) as f64
    }

    /// Exponentially distributed with this mean.
    pub fn exponential(&mut self, mean: f64) -> f64 {
        -lohuwika_math::ln(self.uniform()) * mean
    }

    /// Normally distributed, mean 0, standard deviation 1 (Box-Muller).
    pub fn normal(&mut self) -> f64 {
        let r = (-2.0 * lohuwika_math::ln(self.uniform())).sqrt();
        r * lohuwika_math::cos(std::f64::consts::TAU * self.uniform())
    }
}

/// A noise source, values in SI units (V or A).
///
/// ```
/// use lohuwika_core::noise::Noise;
/// let noise = Noise::Burst { amplitude: 0.01, rate: 50.0, duration: 2e-3, rise: 0.0, seed: 1 };
/// let wave = noise.waveform(1.0).expect("valid");
/// assert_eq!(wave.at(0.0), 0.0);
/// assert_eq!(wave, noise.waveform(1.0).expect("valid"));
/// ```
#[derive(Debug, Clone, PartialEq)]
pub enum Noise {
    /// Gaussian noise with the same density up to `bandwidth`.
    White {
        /// Density in V/sqrt(Hz).
        density: f64,
        /// Bandwidth in Hz.
        bandwidth: f64,
        /// Seed.
        seed: u64,
    },
    /// Gaussian noise whose power falls with 1/f between `f_min` and `f_max`. At these two
    /// frequencies the power is half of that.
    Pink {
        /// Density at 1 Hz in V/sqrt(Hz).
        density: f64,
        /// Lowest frequency in Hz; the density is flat below.
        f_min: f64,
        /// Highest frequency in Hz; the power falls with 1/f^2 above.
        f_max: f64,
        /// Seed.
        seed: u64,
    },
    /// Random switching between 0 and `amplitude`.
    Burst {
        /// Height.
        amplitude: f64,
        /// Mean number of bursts per second.
        rate: f64,
        /// Mean length of a burst in s, at half of the height.
        duration: f64,
        /// Rise and fall time in s, shorter than the mean length of a burst and than the mean
        /// gap `1 / rate - duration`.
        rise: f64,
        /// Seed.
        seed: u64,
    },
    /// Periodic ripple.
    Ripple {
        /// Amplitude.
        amplitude: f64,
        /// Frequency in Hz.
        frequency: f64,
        /// Mean value, for the rectified shapes the lowest value.
        offset: f64,
        /// Phase at time 0 in rad.
        phase: f64,
        /// Shape.
        shape: Shape,
    },
    /// Double exponential pulses.
    Esd {
        /// Peak value.
        peak: f64,
        /// Rise time from 10 % to 90 % in s.
        rise: f64,
        /// Time constant of the tail in s.
        decay: f64,
        /// Start of the first pulse in s.
        delay: f64,
        /// Time between two pulses in s.
        interval: f64,
        /// Number of pulses.
        count: f64,
    },
}

/// Shape of a ripple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Sine.
    Sine,
    /// Triangle.
    Triangle,
    /// Rising ramp.
    Sawtooth,
    /// Sine after a full-wave rectifier.
    FullWave,
    /// Sine after a half-wave rectifier.
    HalfWave,
}

impl Noise {
    /// Waveform up to the time `stop`; random noise keeps its last value after it.
    ///
    /// # Errors
    /// [`crate::Error::InvalidArgument`] for values outside of their range and for a series of
    /// more than [`MAX_POINTS`] points.
    pub fn waveform(&self, stop: f64) -> Result<Waveform> {
        let trace = match *self {
            Self::White {
                density,
                bandwidth,
                seed,
            } => {
                not_negative("density", density)?;
                positive("bandwidth", bandwidth)?;
                white(density, bandwidth, seed, stop)?
            }
            Self::Pink {
                density,
                f_min,
                f_max,
                seed,
            } => {
                not_negative("density", density)?;
                positive("f_min", f_min)?;
                positive("f_max", f_max)?;
                if f_min >= f_max {
                    return invalid("f_min must be below f_max");
                }
                pink(density, f_min, f_max, seed, stop)?
            }
            Self::Burst {
                amplitude,
                rate,
                duration,
                rise,
                seed,
            } => {
                finite("amplitude", amplitude)?;
                positive("rate", rate)?;
                positive("duration", duration)?;
                not_negative("rise_time", rise)?;
                if rate * duration >= 1.0 {
                    return invalid("duration must be shorter than 1 / rate");
                }
                let gap = 1.0 / rate - duration;
                // A burst reaches its height and the gap 0: neither is shorter than an edge.
                if rise >= duration {
                    return invalid("rise_time must be shorter than duration");
                }
                if rise > 0.0 && rise >= gap {
                    return invalid("rise_time must be shorter than 1 / rate - duration");
                }
                burst(amplitude, [gap, duration], rise, seed, stop)?
            }
            Self::Ripple { .. } => return self.ripple(),
            Self::Esd {
                peak,
                rise,
                decay,
                delay,
                interval,
                count,
            } => {
                let special = Interference::Pulses {
                    peak,
                    rise,
                    decay,
                    delay,
                    interval,
                    count,
                };
                special.validate()?;
                return Ok(Waveform {
                    special: Some(special),
                    ..Waveform::default()
                });
            }
        };
        Ok(Waveform {
            trace,
            ..Waveform::default()
        })
    }

    fn ripple(&self) -> Result<Waveform> {
        let Self::Ripple {
            amplitude,
            frequency,
            offset,
            phase,
            shape,
        } = *self
        else {
            return Ok(Waveform::default());
        };
        finite("amplitude", amplitude)?;
        finite("offset", offset)?;
        finite("phase", phase)?;
        positive("frequency", frequency)?;
        let rectified = match shape {
            Shape::Sine => RippleShape::Sine,
            Shape::FullWave => RippleShape::FullWave,
            Shape::HalfWave => RippleShape::HalfWave,
            Shape::Triangle | Shape::Sawtooth => {
                let period = 1.0 / frequency;
                // A triangle crosses its mean value a quarter period after its lowest point.
                let (ahead, rise) = match shape {
                    Shape::Triangle => (0.25, 0.5 * period),
                    _ => (0.0, (1.0 - SAWTOOTH_FALL) * period),
                };
                let turns = phase / std::f64::consts::TAU + ahead;
                return Ok(Waveform {
                    low: offset - amplitude,
                    high: offset + amplitude,
                    delay: -(turns - turns.floor()) * period,
                    rise,
                    fall: period - rise,
                    period,
                    pulse: true,
                    ..Waveform::default()
                });
            }
        };
        Ok(Waveform {
            special: Some(Interference::Ripple {
                amplitude,
                frequency,
                offset,
                phase,
                shape: rectified,
            }),
            ..Waveform::default()
        })
    }
}

/// Part of the period in which a sawtooth falls: a jump would give endless current in a
/// capacitor.
const SAWTOOTH_FALL: f64 = 1e-3;

fn finite(name: &str, v: f64) -> Result<()> {
    if v.is_finite() {
        Ok(())
    } else {
        invalid(format!("{name} must be a finite number"))
    }
}

fn positive(name: &str, v: f64) -> Result<()> {
    if v.is_finite() && v > 0.0 {
        Ok(())
    } else {
        invalid(format!("{name} must be positive"))
    }
}

fn not_negative(name: &str, v: f64) -> Result<()> {
    if v.is_finite() && v >= 0.0 {
        Ok(())
    } else {
        invalid(format!("{name} must not be negative"))
    }
}

fn too_many<T>() -> Result<T> {
    invalid(format!(
        "more than {MAX_POINTS} noise points up to the stop time; use a lower frequency or a \
         shorter run"
    ))
}

/// Series with a point every `dt` seconds that covers `stop`.
fn series(dt: f64, stop: f64, mut next: impl FnMut() -> f64) -> Result<Vec<WavePoint>> {
    let n = (stop / dt).ceil() + 1.0;
    if n > MAX_POINTS as f64 {
        return too_many();
    }
    Ok((0..n as usize)
        .map(|k| WavePoint {
            time: k as f64 * dt,
            volts: next(),
        })
        .collect())
}

/// Normal random numbers through a low-pass filter (window method, Hann).
fn white(density: f64, bandwidth: f64, seed: u64, stop: f64) -> Result<Vec<WavePoint>> {
    use std::f64::consts::{PI, TAU};
    let dt = 1.0 / (WHITE_POINTS * bandwidth);
    // Random numbers of variance 1 every dt have the density sqrt(2 dt).
    let gain = density / (2.0 * dt).sqrt();
    // Straight lines between the points weaken a frequency x (per point) by sinc(x)^2.
    let wanted = |x: f64| {
        let sinc = if x == 0.0 {
            1.0
        } else {
            lohuwika_math::sin(PI * x) / (PI * x)
        };
        gain / (sinc * sinc)
    };
    let edge = 1.0 / WHITE_POINTS;
    let coefficient = |j: f64| {
        const STEPS: usize = 256;
        let step = edge / STEPS as f64;
        let sum: f64 = (0..STEPS)
            .map(|k| {
                let x = (k as f64 + 0.5) * step;
                wanted(x) * lohuwika_math::cos(TAU * x * j)
            })
            .sum();
        let window = 0.5 + 0.5 * lohuwika_math::cos(PI * j / (HALF + 1) as f64);
        2.0 * sum * step * window
    };
    let filter: Vec<f64> = (0..=2 * HALF)
        .map(|k| coefficient(k as f64 - HALF as f64))
        .collect();
    let mut random = Random::new(seed);
    let mut last: Vec<f64> = (0..filter.len()).map(|_| random.normal()).collect();
    let mut at = 0;
    series(dt, stop, || {
        let (new, old) = last.split_at(at);
        let value = old.iter().chain(new).zip(&filter).map(|(x, c)| x * c).sum();
        last[at] = random.normal();
        at = (at + 1) % filter.len();
        value
    })
}

/// Sum of low-pass filtered noise, one corner frequency per octave: their densities add up to
/// 1/f, and the variance is exactly `density^2 ln(f_max / f_min)`.
fn pink(density: f64, f_min: f64, f_max: f64, seed: u64, stop: f64) -> Result<Vec<WavePoint>> {
    let dt = 1.0 / (PINK_POINTS * f_max);
    let span = lohuwika_math::ln(f_max / f_min);
    let count = (span / std::f64::consts::LN_2).ceil().max(1.0);
    let width = span / count;
    let sigma = density * width.sqrt();
    let mut random = Random::new(seed);
    // Per filter: value, part that stays per point, size of the new part.
    let mut filters: Vec<[f64; 3]> = (0..count as usize)
        .map(|k| {
            let corner = f_min * lohuwika_math::exp((k as f64 + 0.5) * width);
            let keep = lohuwika_math::exp(-std::f64::consts::TAU * corner * dt);
            let new = sigma * (1.0 - keep * keep).sqrt();
            [sigma * random.normal(), keep, new]
        })
        .collect();
    series(dt, stop, || {
        let sum = filters.iter().map(|f| f[0]).sum();
        for [value, keep, new] in &mut filters {
            *value = *value * *keep + *new * random.normal();
        }
        sum
    })
}

/// Points per period of the corner frequency of [`low_pass`].
const LOW_PASS_POINTS: f64 = 40.0;

/// Gaussian noise behind a first-order low-pass with the corner frequency `bandwidth` in Hz
/// (LoHuWiKa#012): points up to the time `stop`, straight lines between them. Mean and standard
/// deviation hold for the whole curve, also between the points and at the start.
///
/// ```
/// use lohuwika_core::noise::low_pass;
/// let short = low_pass(5.0, 0.5, 100.0, 3, 0.1).expect("valid");
/// let long = low_pass(5.0, 0.5, 100.0, 3, 0.2).expect("valid");
/// assert_eq!(long[..short.len()], short);
/// ```
///
/// # Errors
/// [`crate::Error::InvalidArgument`] for values outside of their range and for more than
/// [`MAX_POINTS`] points.
pub fn low_pass(
    mean: f64,
    sigma: f64,
    bandwidth: f64,
    seed: u64,
    stop: f64,
) -> Result<Vec<WavePoint>> {
    finite("mean", mean)?;
    not_negative("sigma", sigma)?;
    positive("bandwidth", bandwidth)?;
    let dt = 1.0 / (LOW_PASS_POINTS * bandwidth);
    let keep = lohuwika_math::exp(-std::f64::consts::TAU / LOW_PASS_POINTS);
    // The mean square of a straight line between two such points is (2 + keep) / 3.
    let size = sigma / ((2.0 + keep) / 3.0).sqrt();
    let new = size * (1.0 - keep * keep).sqrt();
    let mut random = Random::new(seed);
    let mut value = size * random.normal();
    series(dt, stop, || {
        let now = mean + value;
        value = value * keep + new * random.normal();
        now
    })
}

/// Switching between 0 and `high` with exponentially distributed times of the means `off`, `on`.
/// A time shorter than an edge gets longer; the next times of its kind give that back, so that
/// the means stay (LoHuWiKa#274).
fn burst(high: f64, means: [f64; 2], rise: f64, seed: u64, stop: f64) -> Result<Vec<WavePoint>> {
    let mut random = Random::new(seed);
    let mut trace = vec![WavePoint {
        time: 0.0,
        volts: 0.0,
    }];
    let mut on = false;
    let mut start = random.exponential(means[0]);
    // Time to give back, per kind.
    let mut owed = [0.0; 2];
    while start < stop {
        if trace.len() + 2 > MAX_POINTS {
            return too_many();
        }
        let level = |on: bool| if on { high } else { 0.0 };
        for (time, on) in [(start, on), (start + rise, !on)] {
            trace.push(WavePoint {
                time,
                volts: level(on),
            });
        }
        on = !on;
        // An edge ends before the next one starts.
        let kind = usize::from(on);
        let wanted = random.exponential(means[kind]) - owed[kind];
        let time = wanted.max(rise);
        owed[kind] = time - wanted;
        start += time;
    }
    Ok(trace)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Noise = Noise::White {
        density: 1e-3,
        bandwidth: 1e3,
        seed: 7,
    };
    const PINK: Noise = Noise::Pink {
        density: 1e-2,
        f_min: 10.0,
        f_max: 1e3,
        seed: 7,
    };
    const BURST: Noise = Noise::Burst {
        amplitude: 2.0,
        rate: 100.0,
        duration: 2e-3,
        rise: 1e-5,
        seed: 7,
    };

    /// One-sided density in V/sqrt(Hz), mean over `from..to` Hz, of the straight lines through
    /// the points of `noise`.
    fn density(noise: &Noise, from: f64, to: f64) -> f64 {
        const N: usize = 1 << 12;
        // Enough parts for a random error of about 1 %.
        const PARTS: usize = 240;
        let dt = 1.0 / 1e4;
        let wave = noise.waveform((N * PARTS) as f64 * dt).expect("valid");
        let (mut sum, mut count) = (0.0, 0);
        for part in 0..PARTS {
            // Hann window: mean square 3/8.
            let mut re: Vec<f64> = (0..N)
                .map(|k| {
                    let turn = std::f64::consts::TAU * k as f64 / N as f64;
                    let window = 0.5 - 0.5 * lohuwika_math::cos(turn);
                    wave.at((part * N + k) as f64 * dt) * window
                })
                .collect();
            let mut im = vec![0.0; N];
            lohuwika_math::fft::transform(&mut re, &mut im);
            for k in 1..N / 2 {
                let f = k as f64 / (N as f64 * dt);
                if (from..to).contains(&f) {
                    sum += 2.0 * dt / (N as f64 * 0.375) * (re[k] * re[k] + im[k] * im[k]);
                    count += 1;
                }
            }
        }
        (sum / f64::from(count)).sqrt()
    }

    #[test]
    fn white_noise_is_flat_up_to_its_bandwidth() {
        for (from, to) in [(50.0, 300.0), (300.0, 600.0), (600.0, 900.0)] {
            let d = density(&WHITE, from, to);
            assert!((d / 1e-3 - 1.0).abs() < 0.05, "{from} to {to} Hz: {d}");
        }
        let beyond = density(&WHITE, 1200.0, 2000.0);
        assert!(beyond < 1e-5, "{beyond}");
    }

    /// The sum of the filters is `1/f` times `2/pi (atan(f_max/f) - atan(f_min/f))`: 1 inside
    /// of the band, 1/2 at its ends.
    #[test]
    fn pink_noise_falls_with_1_over_f() {
        for f in [20.0, 100.0, 500.0] {
            let d = density(&PINK, 0.9 * f, 1.1 * f);
            let part = lohuwika_math::atan(1e3 / f) - lohuwika_math::atan(10.0 / f);
            let want = 1e-2 * (part * std::f64::consts::FRAC_2_PI / f).sqrt();
            assert!((d / want - 1.0).abs() < 0.05, "{f} Hz: {d}, not {want}");
        }
    }

    #[test]
    fn bursts_have_their_mean_rate_and_length() {
        let wave = BURST.waveform(100.0).expect("valid");
        let edges = (wave.trace.len() - 1) / 2;
        assert!((edges as f64 / 20_000.0 - 1.0).abs() < 0.03, "{edges}");
        let area: f64 = wave
            .trace
            .windows(2)
            .map(|p| 0.5 * (p[0].volts + p[1].volts) * (p[1].time - p[0].time))
            .sum();
        // High for 0.2 of the time.
        assert!((area / 40.0 - 1.0).abs() < 0.03, "{area}");
    }

    /// `BURST` with these mean times.
    fn burst_of(rate: f64, duration: f64, rise: f64) -> Noise {
        Noise::Burst {
            amplitude: 2.0,
            rate,
            duration,
            rise,
            seed: 7,
        }
    }

    /// Bursts per second and their mean length at half of the height.
    fn measured(noise: &Noise, stop: f64) -> (f64, f64) {
        let trace = noise.waveform(stop).expect("valid").trace;
        // Middle of each edge.
        let edges: Vec<f64> = trace[1..]
            .chunks_exact(2)
            .map(|e| 0.5 * (e[0].time + e[1].time))
            .collect();
        let bursts = edges.chunks_exact(2);
        let count = bursts.len() as f64;
        let high: f64 = bursts.map(|b| b[1] - b[0]).sum();
        (count / stop, high / count)
    }

    /// LoHuWiKa#274 R1: also when many times are shorter than an edge.
    #[test]
    fn a_long_edge_keeps_the_mean_rate_and_length() {
        for (rate, duration, rise, stop) in [
            // The same bursts with a short edge.
            (1e5, 2e-7, 1e-9, 1.0),
            (1e5, 2e-6, 1e-6, 1.0),
            (1e5, 1.3e-6, 1e-6, 1.0),
            // Long bursts with short gaps.
            (1e5, 8.7e-6, 1e-6, 1.0),
        ] {
            let (r, d) = measured(&burst_of(rate, duration, rise), stop);
            let text = format!("{duration} s, edge {rise} s: {r} per s, {d} s");
            // 100000 bursts: the random error is about 0.3 %.
            assert!((r / rate - 1.0).abs() < 0.015, "{text}");
            assert!((d / duration - 1.0).abs() < 0.015, "{text}");
        }
    }

    /// LoHuWiKa#274 R2: without a time shorter than an edge the series is the plain one.
    #[test]
    fn long_times_keep_their_bits() {
        let (rate, duration, rise) = (100.0, 2e-3, 1e-9);
        let mut random = Random::new(7);
        let mut start = random.exponential(1.0 / rate - duration);
        let mut want = vec![(0.0, 0.0)];
        for on in (0..).map(|k| k % 2 == 0) {
            if start >= 20.0 {
                break;
            }
            let (from, to) = if on { (0.0, 2.0) } else { (2.0, 0.0) };
            want.extend([(start, from), (start + rise, to)]);
            let time = random.exponential(if on { duration } else { 1.0 / rate - duration });
            assert!(time > rise);
            start += time;
        }
        let trace = burst_of(rate, duration, rise)
            .waveform(20.0)
            .expect("valid")
            .trace;
        let got: Vec<_> = trace.iter().map(|p| (p.time, p.volts)).collect();
        assert!(want.len() > 4000 && got == want);
    }

    /// LoHuWiKa#274 R1: means that no series with these edges has.
    #[test]
    fn an_edge_longer_than_the_mean_times_is_refused() {
        let text = |rate, duration, rise| {
            let refused = burst_of(rate, duration, rise).waveform(1e-3);
            refused.expect_err("refused").to_string()
        };
        let long = "rise_time must be shorter than duration";
        assert_eq!(text(1e5, 2e-7, 1e-6), long);
        assert_eq!(text(1e5, 1e-6, 1e-6), long);
        let gap = "rise_time must be shorter than 1 / rate - duration";
        assert_eq!(text(1e5, 9.5e-6, 1e-6), gap);
        assert!(burst_of(1e5, 1.01e-6, 1e-6).waveform(1e-3).is_ok());
        assert!(burst_of(1e5, 9.5e-6, 0.0).waveform(1e-3).is_ok());
    }

    /// LoHuWiKa#012: standard deviation over time and the corner of the filter.
    #[test]
    fn low_pass_noise_has_its_deviation_and_bandwidth() {
        let points = low_pass(5.0, 0.5, 100.0, 1, 200.0).expect("valid");
        let n = points.len() as f64;
        let mean = points.iter().map(|p| p.volts).sum::<f64>() / n;
        // Mean square of the straight lines.
        let square = |p: &[WavePoint]| {
            let (a, b) = (p[0].volts - mean, p[1].volts - mean);
            (a * a + a * b + b * b) / 3.0
        };
        let deviation = (points.windows(2).map(square).sum::<f64>() / (n - 1.0)).sqrt();
        assert!((mean - 5.0).abs() < 0.01, "{mean}");
        assert!((deviation / 0.5 - 1.0).abs() < 0.02, "{deviation}");
        // Correlation after one time constant 1 / (2 pi bandwidth), here 6.37 points.
        let near = |lag: usize| {
            let pairs = points.iter().zip(&points[lag..]);
            let sum: f64 = pairs
                .map(|(a, b)| (a.volts - mean) * (b.volts - mean))
                .sum();
            sum / (n * 0.25)
        };
        let want = lohuwika_math::exp(-std::f64::consts::TAU * 6.0 / 40.0);
        assert!((near(6) - want).abs() < 0.03, "{}", near(6));
        let text = low_pass(0.0, 1.0, 100.0, 1, 1e6).expect_err("refused");
        assert!(text.to_string().contains("more than 1000000 noise points"));
        assert!(low_pass(0.0, -1.0, 100.0, 1, 1.0).is_err());
    }

    #[test]
    fn longer_run_continues_the_series() {
        for noise in [WHITE, PINK, BURST, burst_of(1e3, 2e-4, 1e-4)] {
            let short = noise.waveform(0.05).expect("valid").trace;
            let long = noise.waveform(0.1).expect("valid").trace;
            assert!(long.len() > short.len());
            assert_eq!(long[..short.len()], short);
        }
    }

    /// The same bits on every system.
    #[test]
    fn first_random_numbers() {
        let mut r = Random::new(0);
        // SplitMix64 with seed 0 starts with e220a8397b1dcdaf.
        let want = ((0xe220_a839_7b1d_cdaf_u64 >> 11) as f64 + 1.0) / (1u64 << 53) as f64;
        assert_eq!(r.uniform(), want);
    }

    #[test]
    fn too_many_points_and_bad_values_are_refused() {
        let text = |n: &Noise, stop: f64| n.waveform(stop).expect_err("refused").to_string();
        let many = "more than 1000000 noise points up to the stop time; use a lower frequency or \
                    a shorter run";
        for (noise, stop) in [(WHITE, 250.0), (PINK, 125.0), (BURST, 6000.0)] {
            assert_eq!(text(&noise, stop), many);
        }
        // Just within the limit: points at 0 and every 0.25 ms.
        let most = WHITE.waveform(249.99975).expect("allowed");
        assert_eq!(most.trace.len(), MAX_POINTS);
        let bad = Noise::White {
            density: -1.0,
            bandwidth: 1.0,
            seed: 0,
        };
        assert_eq!(text(&bad, 1.0), "density must not be negative");
    }

    /// The solver gets every bend of a rectified sine once.
    #[test]
    fn rectified_sine_names_its_bends() {
        for phase in [0.0, 1.0, -7.0] {
            let wave = Noise::Ripple {
                amplitude: 1.0,
                frequency: 50.0,
                offset: 0.0,
                phase,
                shape: Shape::FullWave,
            }
            .waveform(1.0)
            .expect("valid");
            let mut t = 0.0;
            for k in 0..200 {
                let next = wave.next_event(t);
                let step = next - t;
                assert!(k == 0 || (step - 0.01).abs() < 1e-9, "{phase} {k}: {step}");
                assert!(wave.at(next) < 1e-9, "{phase} {k}: {}", wave.at(next));
                t = next;
            }
        }
    }

    #[test]
    fn pink_noise_needs_f_min_below_f_max() {
        let pink = |f_max| Noise::Pink {
            density: 1e-2,
            f_min: 100.0,
            f_max,
            seed: 7,
        };
        for f_max in [100.0, 99.0] {
            let e = pink(f_max).waveform(0.01).expect_err("refused");
            assert_eq!(e.to_string(), "f_min must be below f_max", "{f_max}");
        }
        assert!(pink(101.0).waveform(0.01).is_ok());
    }
}
