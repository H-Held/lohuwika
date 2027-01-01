// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Interference source waveforms (LoHuWiKa#104): mains with harmonics and dips, burst (EFT),
//! the charging step of a surge combination wave generator, ESD contact discharge current,
//! amplitude-modulated conducted RF and the envelope of a Wi-Fi burst.
//!
//! The pulse shapes follow the published parameters of the IEC 61000-4-x basic standards
//! (rise time, duration, peak values); the formulas and constants below are our own fits to
//! those parameters, see `docs/parts/interference.md`. Each waveform knows its time-step
//! needs ([`Interference::step_limit`]) and its edges ([`Interference::next_event`]).
//!
//! ```
//! use lohuwika_core::sim::circuit::{Interference, Waveform};
//! let w = Waveform {
//!     special: Some(Interference::mains(230.0, 50.0)),
//!     ..Waveform::default()
//! };
//! // Peak of a 230 V RMS sine after a quarter period.
//! assert!((w.at(0.005) - 230.0 * 2f64.sqrt()).abs() < 1e-9);
//! ```

use std::f64::consts::{SQRT_2, TAU};

use crate::error::{invalid, Result};

/// One harmonic of a mains source.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Harmonic {
    /// Order (2 = 100 Hz on 50 Hz mains).
    pub order: f64,
    /// Amplitude in % of the fundamental.
    pub percent: f64,
    /// Phase in degrees.
    pub phase: f64,
}

/// Voltage dip or interruption of a mains source.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dip {
    /// Start time in s.
    pub start: f64,
    /// Duration in s.
    pub duration: f64,
    /// Remaining voltage in % of the nominal voltage (0 = interruption).
    pub residual: f64,
}

/// EFT pulse: double exponential, rise time constant in s (fit: 10-90 % rise 5 ns).
pub const EFT_TAU_RISE: f64 = 3.290_973_991e-9;
/// EFT pulse: decay time constant in s (fit: 50 % width 50 ns).
pub const EFT_TAU_DECAY: f64 = 55.609_703_42e-9;
/// EFT burst: pulses per burst (15 ms at 5 kHz, 0.75 ms at 100 kHz).
pub const EFT_PULSES_PER_BURST: f64 = 75.0;
/// EFT burst period in s.
pub const EFT_BURST_PERIOD: f64 = 0.3;
/// Rise of the surge charging step in s (fast against the 1.2 us front of the generator).
pub const SURGE_STEP_RISE: f64 = 10e-9;
/// ESD contact current: Heidler sum, parameters at 4 kV (first term amplitude in A).
const ESD_I1: f64 = 16.6;
const ESD_I2: f64 = 9.3;
const ESD_TAU1: f64 = 1.1e-9;
const ESD_TAU2: f64 = 2e-9;
const ESD_TAU3: f64 = 12e-9;
const ESD_TAU4: f64 = 37e-9;
const ESD_N: f64 = 1.8;
const ESD_REF_LEVEL: f64 = 4000.0;

/// Interference waveform kind with its parameters (SI units).
#[derive(Debug, Clone, PartialEq)]
pub enum Interference {
    /// Mains voltage `sqrt(2) * rms * (sin(w t + phase) + sum of harmonics)`, scaled by the
    /// residual voltage during dips.
    Mains {
        /// RMS value of the fundamental in V.
        rms: f64,
        /// Frequency in Hz.
        freq: f64,
        /// Phase of the fundamental in degrees.
        phase: f64,
        /// Harmonics.
        harmonics: Vec<Harmonic>,
        /// Dips and interruptions, sorted by start.
        dips: Vec<Dip>,
    },
    /// Burst of fast transients (IEC 61000-4-4 style): 5/50 ns pulses with `rep` Hz inside
    /// bursts of `burst` s, every `period` s; open-circuit peak `level`.
    Eft {
        /// Peak open-circuit voltage in V.
        level: f64,
        /// Pulse repetition frequency in Hz.
        rep: f64,
        /// Burst length in s.
        burst: f64,
        /// Burst period in s.
        period: f64,
        /// Start of the first burst in s.
        delay: f64,
    },
    /// Charging step of a surge combination wave generator: `scale * level` after `delay`.
    Surge {
        /// Open-circuit peak voltage of the generator in V (the test level).
        level: f64,
        /// Step height per volt of level (set by the generator network).
        scale: f64,
        /// Time of the surge in s.
        delay: f64,
    },
    /// ESD contact discharge current into a low-ohmic target (IEC 61000-4-2 style), in A.
    Esd {
        /// Charging voltage in V (the test level).
        level: f64,
        /// Time of the discharge in s.
        delay: f64,
    },
    /// Conducted RF (IEC 61000-4-6 style): carrier `freq` with `depth` sine AM at `fm`.
    RfAm {
        /// RMS EMF of the unmodulated carrier in V.
        level: f64,
        /// Carrier frequency in Hz.
        freq: f64,
        /// Modulation frequency in Hz.
        fm: f64,
        /// Modulation depth 0 .. 1.
        depth: f64,
        /// Start in s.
        delay: f64,
    },
    /// Envelope of a Wi-Fi burst: trapezoid of height `amp`, `burst` s long, `duty` 0 .. 1.
    Wifi {
        /// Envelope amplitude (V or A).
        amp: f64,
        /// Burst length in s.
        burst: f64,
        /// Duty cycle 0 .. 1 (period = burst / duty).
        duty: f64,
        /// Rise and fall time of the envelope in s.
        rise: f64,
        /// Start of the first burst in s.
        delay: f64,
    },
    /// Sine ripple, also rectified (LoHuWiKa#230).
    Ripple {
        /// Amplitude (V or A).
        amplitude: f64,
        /// Frequency of the sine in Hz.
        frequency: f64,
        /// Mean value of the sine, lowest value of a rectified one.
        offset: f64,
        /// Phase at time 0 in rad.
        phase: f64,
        /// Shape.
        shape: RippleShape,
    },
    /// Double exponential pulses (LoHuWiKa#230).
    Pulses {
        /// Peak value (V or A).
        peak: f64,
        /// Rise time from 10 % to 90 % in s, for a tail much longer than it.
        rise: f64,
        /// Time constant of the tail in s.
        decay: f64,
        /// Start of the first pulse in s.
        delay: f64,
        /// Time between two pulses in s.
        interval: f64,
        /// Number of pulses, a whole number.
        count: f64,
    },
    /// Sine cut off at two limits (LoHuWiKa#012). The solver hits every peak, zero crossing
    /// and bend.
    CutSine {
        /// Mean value of the sine.
        offset: f64,
        /// Amplitude.
        amplitude: f64,
        /// Frequency in Hz.
        frequency: f64,
        /// Phase at time 0 in turns.
        phase: f64,
        /// Lowest value; minus infinity: none.
        min: f64,
        /// Highest value; infinity: none.
        max: f64,
    },
}

/// Shape of [`Interference::Ripple`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RippleShape {
    /// Sine.
    Sine,
    /// Amount of the sine.
    FullWave,
    /// Positive half waves of the sine.
    HalfWave,
}

/// `ln(9)`: 10 % to 90 % rise time of an exponential in time constants.
const RISE_TAUS: f64 = 2.197_224_577_336_219_6;

/// Time constants after which the tail of a pulse counts as 0.
const TAIL_TAUS: f64 = 40.0;

/// Tolerance for "an edge just reached is not hit again" (as [`super::Waveform::next_event`]).
fn after(t: f64) -> f64 {
    super::waveform::reached_periodic(t)
}

/// Number of the last pulse that has started at `t` (tolerance of [`after`]), from 0.
fn active_pulse(delay: f64, interval: f64, count: f64, t: f64) -> Option<f64> {
    let a = after(t);
    if a < delay {
        return None;
    }
    let mut k = ((a - delay) / interval).floor();
    // The quotient may be rounded to the pulse before: its start is what counts.
    if delay + (k + 1.0) * interval <= a {
        k += 1.0;
    }
    Some(k.min(count - 1.0))
}

/// Double exponential normalised to a peak of 1.
fn double_exp(tau: f64, rise: f64, decay: f64) -> f64 {
    if tau <= 0.0 {
        return 0.0;
    }
    let peak_t = lohuwika_math::ln(decay / rise) * rise * decay / (decay - rise);
    let norm = lohuwika_math::exp(-peak_t / decay) - lohuwika_math::exp(-peak_t / rise);
    (lohuwika_math::exp(-tau / decay) - lohuwika_math::exp(-tau / rise)) / norm
}

/// One Heidler term `(x^n / (1 + x^n)) * exp(-t / tau_d) / k`, `x = t / tau_r`.
fn heidler(t: f64, tau_r: f64, tau_d: f64, n: f64) -> f64 {
    let k = lohuwika_math::exp(-(tau_r / tau_d) * lohuwika_math::powf(n * tau_d / tau_r, 1.0 / n));
    let xn = lohuwika_math::powf(t / tau_r, n);
    xn / (1.0 + xn) * lohuwika_math::exp(-t / tau_d) / k
}

/// ESD contact current in A at time `tau` after the discharge, for 4 kV.
fn esd_current_4kv(tau: f64) -> f64 {
    if tau <= 0.0 {
        return 0.0;
    }
    ESD_I1 * heidler(tau, ESD_TAU1, ESD_TAU2, ESD_N)
        + ESD_I2 * heidler(tau, ESD_TAU3, ESD_TAU4, ESD_N)
}

impl Interference {
    /// Mains source with `rms` volts at `freq` hertz, no harmonics, no dips.
    #[must_use]
    pub fn mains(rms: f64, freq: f64) -> Self {
        Self::Mains {
            rms,
            freq,
            phase: 0.0,
            harmonics: Vec::new(),
            dips: Vec::new(),
        }
    }

    /// Start in s of a source that repeats from then on; 0 for the others.
    pub(super) fn start(&self) -> f64 {
        match self {
            Self::RfAm { delay, .. } | Self::Wifi { delay, .. } => *delay,
            _ => 0.0,
        }
    }

    /// Name of the source function (`mains`, `eft`, `surge`, `esd`, `rfam`, `wifi`,
    /// `ripple`, `pulses`, `cutsine`).
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Mains { .. } => "mains",
            Self::Eft { .. } => "eft",
            Self::Surge { .. } => "surge",
            Self::Esd { .. } => "esd",
            Self::RfAm { .. } => "rfam",
            Self::Wifi { .. } => "wifi",
            Self::Ripple { .. } => "ripple",
            Self::Pulses { .. } => "pulses",
            Self::CutSine { .. } => "cutsine",
        }
    }

    /// Start of the EFT pulse that is active at `t`: the last one at or before `t`, or a start
    /// up to the tolerance of [`after`] behind `t`.
    ///
    /// Same tolerance [`after`] as `next_event`: at a pulse start time `next_event`
    /// returned (`burst_start + j / rep`, rounded) the floor gives pulse `j`, not `j - 1`
    /// (LoHuWiKa#128; before, 44 of 150 starts at 5 kHz).
    fn eft_pulse_start(rep: f64, burst: f64, period: f64, delay: f64, t: f64) -> Option<f64> {
        let a = after(t);
        if a < delay {
            return None;
        }
        let b = ((a - delay) / period).floor();
        let burst_start = delay + b * period;
        let pulses = (burst * rep).round().max(1.0);
        let j = ((a - burst_start) * rep).floor().min(pulses - 1.0);
        Some(burst_start + j / rep)
    }

    /// Value at time `t`.
    #[must_use]
    pub fn at(&self, t: f64) -> f64 {
        match self {
            Self::Mains {
                rms,
                freq,
                phase,
                harmonics,
                dips,
            } => {
                let w = TAU * freq * t;
                let mut v = lohuwika_math::sin(w + phase.to_radians());
                for h in harmonics {
                    v += h.percent / 100.0 * lohuwika_math::sin(h.order * w + h.phase.to_radians());
                }
                let mut factor = 1.0;
                for d in dips {
                    if t >= d.start && t < d.start + d.duration {
                        factor = d.residual / 100.0;
                    }
                }
                SQRT_2 * rms * v * factor
            }
            Self::Eft {
                level,
                rep,
                burst,
                period,
                delay,
            } => match Self::eft_pulse_start(*rep, *burst, *period, *delay, t) {
                Some(start) => level * double_exp(t - start, EFT_TAU_RISE, EFT_TAU_DECAY),
                None => 0.0,
            },
            Self::Surge {
                level,
                scale,
                delay,
            } => {
                let tau = t - delay;
                if tau <= 0.0 {
                    0.0
                } else if tau < SURGE_STEP_RISE {
                    level * scale * tau / SURGE_STEP_RISE
                } else {
                    level * scale
                }
            }
            Self::Esd { level, delay } => level / ESD_REF_LEVEL * esd_current_4kv(t - delay),
            Self::RfAm {
                level,
                freq,
                fm,
                depth,
                delay,
            } => {
                let tau = t - delay;
                if tau < 0.0 {
                    return 0.0;
                }
                SQRT_2
                    * level
                    * (1.0 + depth * lohuwika_math::sin(TAU * fm * tau))
                    * lohuwika_math::sin(TAU * freq * tau)
            }
            Self::Wifi {
                amp,
                burst,
                duty,
                rise,
                delay,
            } => {
                if *duty <= 0.0 || t < *delay {
                    return 0.0;
                }
                if *duty >= 1.0 {
                    let tau = t - delay;
                    return if tau < *rise { amp * tau / rise } else { *amp };
                }
                let period = burst / duty;
                let mut tau = (t - delay) % period;
                if *rise == 0.0 && super::waveform::jump_reached(period - tau, t) {
                    tau = 0.0;
                }
                if *rise == 0.0 && super::waveform::jump_reached(burst - tau, t) {
                    return 0.0;
                }
                if tau < *rise {
                    amp * tau / rise
                } else if tau < *burst {
                    *amp
                } else if tau < burst + rise {
                    amp * (1.0 - (tau - burst) / rise)
                } else {
                    0.0
                }
            }
            Self::Ripple {
                amplitude,
                frequency,
                offset,
                phase,
                shape,
            } => {
                let sine = lohuwika_math::sin(TAU * (frequency * t) + phase);
                let part = match shape {
                    RippleShape::Sine => sine,
                    RippleShape::FullWave => sine.abs(),
                    RippleShape::HalfWave => sine.max(0.0),
                };
                offset + amplitude * part
            }
            Self::Pulses {
                peak,
                rise,
                decay,
                delay,
                interval,
                count,
            } => {
                let Some(active) = active_pulse(*delay, *interval, *count, t) else {
                    return 0.0;
                };
                // The tails of earlier pulses count too.
                let tails = (TAIL_TAUS * decay / interval).ceil();
                let first = (active - tails).max(0.0) as u64;
                (first..=active as u64)
                    .map(|k| t - (delay + k as f64 * interval))
                    .map(|tau| peak * double_exp(tau, rise / RISE_TAUS, *decay))
                    .sum()
            }
            Self::CutSine {
                offset,
                amplitude,
                frequency,
                phase,
                min,
                max,
            } => {
                let turns = frequency * t + phase;
                let angle = TAU * (turns - turns.floor());
                (offset + amplitude * lohuwika_math::sin(angle)).clamp(*min, *max)
            }
        }
    }

    /// Next edge after `t` that the solver must hit (infinity if none).
    #[must_use]
    pub fn next_event(&self, t: f64) -> f64 {
        let a = after(t);
        match self {
            Self::Mains { dips, .. } => {
                let mut next = f64::INFINITY;
                for d in dips {
                    for edge in [d.start, d.start + d.duration] {
                        if edge > a && edge < next {
                            next = edge;
                        }
                    }
                }
                next
            }
            Self::Eft {
                rep,
                burst,
                period,
                delay,
                ..
            } => {
                if a < *delay {
                    return *delay;
                }
                let b = ((a - delay) / period).floor();
                let burst_start = delay + b * period;
                let pulses = (burst * rep).round().max(1.0);
                let j = ((a - burst_start) * rep).floor() + 1.0;
                if j < pulses {
                    burst_start + j / rep
                } else {
                    burst_start + period
                }
            }
            Self::Surge { delay, .. } => [*delay, delay + SURGE_STEP_RISE]
                .into_iter()
                .find(|&e| e > a)
                .unwrap_or(f64::INFINITY),
            Self::Esd { delay, .. } | Self::RfAm { delay, .. } => {
                if a < *delay {
                    *delay
                } else {
                    f64::INFINITY
                }
            }
            Self::Wifi {
                burst,
                duty,
                rise,
                delay,
                ..
            } => {
                if *duty <= 0.0 {
                    return f64::INFINITY;
                }
                if a < *delay {
                    return *delay;
                }
                if *duty >= 1.0 {
                    let e = delay + rise;
                    return if e > a { e } else { f64::INFINITY };
                }
                let period = burst / duty;
                let start = delay + ((a - delay) / period).floor() * period;
                for edge in [
                    start + rise,
                    start + burst,
                    start + burst + rise,
                    start + period,
                ] {
                    if edge > a {
                        return edge;
                    }
                }
                start + period
            }
            Self::Ripple {
                shape: RippleShape::Sine,
                ..
            } => f64::INFINITY,
            // The bends of a rectified sine.
            Self::Ripple {
                frequency, phase, ..
            } => {
                let shift = phase / std::f64::consts::PI;
                let k = (2.0 * frequency * a + shift).floor();
                let zero = |k: f64| (k - shift) / (2.0 * frequency);
                if zero(k + 1.0) > a {
                    zero(k + 1.0)
                } else {
                    zero(k + 2.0)
                }
            }
            Self::Pulses {
                delay,
                interval,
                count,
                ..
            } => match active_pulse(*delay, *interval, *count, t) {
                None => *delay,
                Some(k) if k + 1.0 < *count => delay + (k + 1.0) * interval,
                Some(_) => f64::INFINITY,
            },
            Self::CutSine {
                offset,
                amplitude,
                frequency,
                phase,
                min,
                max,
            } => {
                let next = |place: f64| {
                    let k = (frequency * a + phase - place).floor();
                    let at = |k: f64| (k + place - phase) / frequency;
                    if at(k + 1.0) > a {
                        at(k + 1.0)
                    } else {
                        at(k + 2.0)
                    }
                };
                // Places of the period in turns: quarters, then the bends at the limits.
                let mut first = f64::INFINITY;
                for quarter in [0.0, 0.25, 0.5, 0.75] {
                    first = first.min(next(quarter));
                }
                for limit in [min, max] {
                    let s = (limit - offset) / amplitude;
                    if s.abs() < 1.0 {
                        let place = lohuwika_math::atan(s / (1.0 - s * s).sqrt()) / TAU;
                        first = first.min(next(place)).min(next(0.5 - place));
                    }
                }
                first
            }
        }
    }

    /// Characteristic rise time in s: the time-step limit is a fraction of it.
    #[must_use]
    pub fn rise_time(&self) -> f64 {
        match self {
            Self::Eft { .. } => 5e-9,
            Self::Surge { .. } => 1.2e-6,
            Self::Esd { .. } => 0.8e-9,
            Self::RfAm { freq, .. } => 0.25 / freq,
            Self::Ripple { frequency, .. } | Self::CutSine { frequency, .. } => 0.25 / frequency,
            Self::Pulses { rise, .. } => *rise,
            Self::Mains { .. } | Self::Wifi { .. } => f64::INFINITY,
        }
    }

    /// Largest step needed while a pulse is active: `rise_time / 5`.
    #[must_use]
    pub fn fine_step(&self) -> f64 {
        self.rise_time() / 5.0
    }

    /// Largest time step the solver may take at time `t` (infinity: no limit). Fine steps
    /// cover the pulse front, coarser steps the tail; between pulses there is no limit.
    #[must_use]
    pub fn step_limit(&self, t: f64) -> f64 {
        let fine = self.fine_step();
        match self {
            Self::Mains { .. } | Self::Wifi { .. } => f64::INFINITY,
            Self::RfAm { delay, .. } => {
                if t + fine >= *delay {
                    fine
                } else {
                    f64::INFINITY
                }
            }
            Self::Eft {
                rep,
                burst,
                period,
                delay,
                ..
            } => match Self::eft_pulse_start(*rep, *burst, *period, *delay, t) {
                Some(start) => pulse_window(t - start, fine, 20e-9, 600e-9, 10e-9),
                None => f64::INFINITY,
            },
            Self::Surge { delay, .. } => pulse_window(t - delay, fine, 5e-6, 200e-6, 2e-6),
            Self::Esd { delay, .. } => pulse_window(t - delay, fine, 5e-9, 300e-9, 2e-9),
            Self::Ripple { .. } | Self::CutSine { .. } => fine,
            Self::Pulses {
                rise,
                decay,
                delay,
                interval,
                count,
                ..
            } => match active_pulse(*delay, *interval, *count, t) {
                Some(k) => {
                    let tau = t - (delay + k * interval);
                    pulse_window(tau, fine, 5.0 * rise, 8.0 * decay, decay / 20.0)
                }
                None => f64::INFINITY,
            },
        }
    }

    /// Check the parameters.
    ///
    /// # Errors
    /// [`crate::Error::InvalidArgument`] for non-finite or out-of-range values.
    pub fn validate(&self) -> Result<()> {
        let ok = match self {
            Self::Mains {
                rms,
                freq,
                phase,
                harmonics,
                dips,
            } => {
                rms.is_finite()
                    && freq.is_finite()
                    && *freq > 0.0
                    && phase.is_finite()
                    && harmonics.iter().all(|h| {
                        h.order.is_finite()
                            && h.order >= 1.0
                            && h.percent.is_finite()
                            && h.percent >= 0.0
                            && h.phase.is_finite()
                    })
                    && dips.iter().all(|d| {
                        d.start.is_finite()
                            && d.start >= 0.0
                            && d.duration.is_finite()
                            && d.duration > 0.0
                            && (0.0..=100.0).contains(&d.residual)
                    })
            }
            Self::Eft {
                level,
                rep,
                burst,
                period,
                delay,
            } => {
                level.is_finite()
                    && rep.is_finite()
                    && *rep > 0.0
                    && burst.is_finite()
                    && *burst > 0.0
                    && period.is_finite()
                    && *period >= *burst
                    && delay.is_finite()
                    && *delay >= 0.0
            }
            Self::Surge {
                level,
                scale,
                delay,
            } => level.is_finite() && scale.is_finite() && delay.is_finite() && *delay >= 0.0,
            Self::Esd { level, delay } => level.is_finite() && delay.is_finite() && *delay >= 0.0,
            Self::RfAm {
                level,
                freq,
                fm,
                depth,
                delay,
            } => {
                level.is_finite()
                    && freq.is_finite()
                    && *freq > 0.0
                    && fm.is_finite()
                    && *fm >= 0.0
                    && (0.0..=1.0).contains(depth)
                    && delay.is_finite()
                    && *delay >= 0.0
            }
            Self::Wifi {
                amp,
                burst,
                duty,
                rise,
                delay,
            } => {
                amp.is_finite()
                    && burst.is_finite()
                    && *burst > 0.0
                    && (0.0..=1.0).contains(duty)
                    && rise.is_finite()
                    && *rise >= 0.0
                    && (*duty >= 1.0 || *duty <= 0.0 || burst + rise <= burst / duty)
                    && delay.is_finite()
                    && *delay >= 0.0
            }
            Self::Ripple {
                amplitude,
                frequency,
                offset,
                phase,
                ..
            } => {
                [amplitude, frequency, offset, phase]
                    .iter()
                    .all(|v| v.is_finite())
                    && *frequency > 0.0
            }
            Self::Pulses {
                peak,
                rise,
                decay,
                delay,
                interval,
                count,
            } => {
                [peak, rise, decay, delay, interval, count]
                    .iter()
                    .all(|v| v.is_finite())
                    && *rise > 0.0
                    && *decay > *rise
                    && *delay >= 0.0
                    && *interval >= *decay
                    && *count >= 1.0
                    && *count == count.floor()
            }
            Self::CutSine {
                offset,
                amplitude,
                frequency,
                phase,
                min,
                max,
            } => {
                [offset, amplitude, frequency, phase]
                    .iter()
                    .all(|v| v.is_finite())
                    && *frequency > 0.0
                    && min <= max
            }
        };
        if ok {
            Ok(())
        } else {
            invalid(format!("invalid {} parameters", self.name()))
        }
    }
}

/// Step limit `tau` after a pulse start: `fine` up to `fine_len`, `coarse` up to `len`,
/// none afterwards (and none before the pulse).
fn pulse_window(tau: f64, fine: f64, fine_len: f64, len: f64, coarse: f64) -> f64 {
    if tau < -fine {
        f64::INFINITY
    } else if tau < fine_len {
        fine
    } else if tau < len {
        coarse
    } else {
        f64::INFINITY
    }
}

/// C `printf("%.6g", v)`, for messages about interference sources.
#[must_use]
pub fn format_g6(v: f64) -> String {
    super::describe::format_g(v, 6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eft_shape_has_5_ns_rise_and_50_ns_width() {
        let n = 20_000;
        let ys: Vec<f64> = (0..n)
            .map(|k| double_exp(k as f64 * 0.02e-9, EFT_TAU_RISE, EFT_TAU_DECAY))
            .collect();
        let first =
            |lvl: f64| ys.iter().position(|&y| y >= lvl).expect("crossing") as f64 * 0.02e-9;
        let peak = ys.iter().cloned().fold(0.0, f64::max);
        assert!((peak - 1.0).abs() < 1e-6);
        let rise = first(0.9) - first(0.1);
        assert!((rise - 5e-9).abs() < 0.1e-9, "{rise}");
        let ip = ys.iter().position(|&y| y >= peak - 1e-12).expect("peak");
        let fall = ys[ip..].iter().position(|&y| y < 0.5).expect("tail") + ip;
        let width = fall as f64 * 0.02e-9 - first(0.5);
        assert!((width - 50e-9).abs() < 0.2e-9, "{width}");
    }

    fn eft(rep: f64, delay: f64) -> Interference {
        Interference::Eft {
            level: 1000.0,
            rep,
            burst: EFT_PULSES_PER_BURST / rep,
            period: EFT_BURST_PERIOD,
            delay,
        }
    }

    /// Pulse start times of the first two bursts as the solver gets them: `next_event`
    /// from the delay on.
    fn pulse_starts(s: &Interference, delay: f64) -> Vec<f64> {
        let mut out = vec![delay];
        while out.len() < 2 * EFT_PULSES_PER_BURST as usize {
            out.push(s.next_event(*out.last().expect("not empty")));
        }
        out
    }

    /// LoHuWiKa#128 R1, R2: at every pulse start from `next_event` the active pulse is that
    /// pulse and the step limit is the front limit.
    #[test]
    fn eft_pulse_start_at_every_breakpoint() {
        for rep in [5e3, 100e3] {
            for delay in [0.0, 1e-3, 0.0123] {
                let s = eft(rep, delay);
                let Interference::Eft { burst, period, .. } = s else {
                    unreachable!()
                };
                let starts = pulse_starts(&s, delay);
                // Second burst starts one period after the first.
                assert_eq!(starts[75], delay + period, "{rep} {delay}");
                let wrong = starts
                    .iter()
                    .filter(|&&t| {
                        Interference::eft_pulse_start(rep, burst, period, delay, t) != Some(t)
                    })
                    .count();
                let unlimited = starts
                    .iter()
                    .filter(|&&t| s.step_limit(t) != s.fine_step())
                    .count();
                assert_eq!(
                    (wrong, unlimited),
                    (0, 0),
                    "rep {rep} delay {delay}: wrong pulse, no front limit (of 150 starts)"
                );
            }
        }
    }

    /// LoHuWiKa#128: a time 1 ns before a pulse start still belongs to the previous pulse;
    /// its step limit is the tail of that pulse (none, 200 us later at 5 kHz).
    #[test]
    fn eft_time_before_a_pulse_start_is_the_previous_pulse() {
        for rep in [5e3, 100e3] {
            let s = eft(rep, 1e-3);
            let Interference::Eft { burst, period, .. } = s else {
                unreachable!()
            };
            let starts = pulse_starts(&s, 1e-3);
            for j in 1..starts.len() {
                let t = starts[j] - 1e-9;
                assert_eq!(
                    Interference::eft_pulse_start(rep, burst, period, 1e-3, t),
                    Some(starts[j - 1]),
                    "{rep} {j}"
                );
            }
            assert_eq!(
                Interference::eft_pulse_start(rep, burst, period, 1e-3, 1e-3 - 1e-9),
                None
            );
            assert_eq!(s.step_limit(starts[1] - 1e-9), f64::INFINITY, "{rep}");
        }
    }

    /// LoHuWiKa#012: the limits, and every peak, zero crossing and bend as an event.
    #[test]
    fn cut_sine_keeps_its_limits_and_names_its_bends() {
        for phase in [0.0, 0.1, -2.7] {
            let s = Interference::CutSine {
                offset: 5.0,
                amplitude: 4.0,
                frequency: 50.0,
                phase,
                min: 3.0,
                max: 7.0,
            };
            s.validate().expect("valid");
            // sin = 1/2 a twelfth of a turn after the zero crossing; 8 events per turn.
            let twelfths = [0.0, 1.0, 3.0, 5.0, 6.0, 7.0, 9.0, 11.0];
            let mut t = -1e-9 / 50.0 - phase / 50.0;
            for k in 0..24 {
                t = s.next_event(t);
                let turns = (k / 8) as f64 + twelfths[k % 8] / 12.0;
                assert!((t * 50.0 + phase - turns).abs() < 1e-9, "{phase} {k}: {t}");
                let sine = 5.0 + 4.0 * lohuwika_math::sin(TAU * turns);
                assert!((s.at(t) - sine.clamp(3.0, 7.0)).abs() < 1e-9);
            }
        }
        let bad = Interference::CutSine {
            offset: 0.0,
            amplitude: 1.0,
            frequency: 0.0,
            phase: 0.0,
            min: 0.0,
            max: 1.0,
        };
        assert_eq!(
            bad.validate().expect_err("invalid").to_string(),
            "invalid cutsine parameters"
        );
    }

    /// LoHuWiKa#401 C3: without a rise time the burst is on at every start of a period.
    #[test]
    fn t401_c3_wifi_at_the_start_of_a_burst() {
        for delay in [0.0, 1e-3] {
            let w = Interference::Wifi {
                amp: 2.0,
                burst: 1e-6,
                duty: 0.1,
                rise: 0.0,
                delay,
            };
            for k in 0..500 {
                let start = delay + f64::from(k) * 1e-5;
                assert_eq!(w.at(start), 2.0, "{delay} {k}");
                assert_eq!(w.at(start + 5e-6), 0.0, "{delay} {k}");
            }
        }
    }

    #[test]
    fn invalid_wifi_duty_is_rejected() {
        let w = Interference::Wifi {
            amp: 1.0,
            burst: 1e-3,
            duty: 1.5,
            rise: 0.0,
            delay: 0.0,
        };
        assert_eq!(
            w.validate().expect_err("invalid").to_string(),
            "invalid wifi parameters"
        );
    }

    #[test]
    fn parameters_are_accepted_at_their_limit_and_refused_past_it() {
        use super::super::interference::Harmonic;
        let eft = |period, delay| Interference::Eft {
            level: 1.0,
            rep: 5e3,
            burst: 15e-3,
            period,
            delay,
        };
        let mains = |order| Interference::Mains {
            rms: 230.0,
            freq: 50.0,
            phase: 0.0,
            harmonics: vec![Harmonic {
                order,
                percent: 0.0,
                phase: 0.0,
            }],
            dips: Vec::new(),
        };
        let rf = |depth| Interference::RfAm {
            level: 1.0,
            freq: 9e3,
            fm: 0.0,
            depth,
            delay: 0.0,
        };
        let ripple = |frequency| Interference::Ripple {
            amplitude: 1.0,
            frequency,
            offset: 0.0,
            phase: 0.0,
            shape: RippleShape::Sine,
        };
        for (limit, past, name) in [
            (eft(15e-3, 0.0), eft(14.9e-3, 0.0), "eft"),
            (eft(0.3, 0.0), eft(0.3, -1e-9), "eft"),
            (mains(1.0), mains(0.999), "mains"),
            (rf(1.0), rf(1.000_001), "rfam"),
            (rf(0.0), rf(-1e-9), "rfam"),
            (ripple(1e-9), ripple(0.0), "ripple"),
        ] {
            limit.validate().expect(name);
            let e = past.validate().expect_err(name);
            assert_eq!(
                e.to_string(),
                format!("invalid {name} parameters"),
                "{past:?}"
            );
        }
    }
}
