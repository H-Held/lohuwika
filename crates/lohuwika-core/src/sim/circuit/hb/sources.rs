// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Fourier coefficients of the source waveforms in the steady state, long after every delay.
//! They are exact formulas, not samples: the edge of a pulse has no error of a time grid.

use std::f64::consts::{PI, SQRT_2, TAU};

use lohuwika_math::complex::Complex;

use super::super::interference::{Interference, RippleShape};
use super::super::Waveform;

/// Two frequencies closer than this, relative, are the same.
const SAME: f64 = 1e-6;

/// Why a waveform has no Fourier series with the wanted harmonics.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Problem {
    /// This frequency in Hz is no harmonic.
    NotHarmonic(f64),
    /// This frequency is the harmonic with this number, above the last one.
    TooHigh(f64, usize),
    /// The waveform has an end or happens once.
    NoRepeat(&'static str),
}

/// Fourier coefficient by its order, from 1 on.
type Coefficient = Box<dyn Fn(usize) -> Complex>;

/// A periodic waveform.
enum Series {
    /// Mean value and sines: frequency in Hz and coefficient.
    Tones(f64, Vec<(f64, Complex)>),
    /// Mean value, frequency and all coefficients.
    Endless(f64, f64, Coefficient),
}

/// `size * sin(2 pi hz (t - delay) + degrees)` as `(hz, coefficient)`.
fn sine(size: f64, hz: f64, delay: f64, degrees: f64) -> (f64, Complex) {
    let turns = (hz * delay) % 1.0;
    (hz, Complex::polar(size, degrees - 90.0 - 360.0 * turns))
}

/// `sin(x) / x`
fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-4 {
        1.0 - x * x / 6.0
    } else {
        lohuwika_math::sin(x) / x
    }
}

/// Trapezoid from `low` by `height`: rise, flat top and fall in s.
fn trapezoid(low: f64, height: f64, times: [f64; 3], period: f64, delay: f64) -> Series {
    let [rise, on, fall] = times;
    let mean = low + height * (rise / 2.0 + on + fall / 2.0) / period;
    let shift = (delay / period) % 1.0;
    let coefficient = move |order: usize| {
        let order = order as f64;
        // An edge of the width w at the time a: exp(-j v (a + w/2)) sinc(v w/2).
        let edge = |at: f64, width: f64| {
            let turns = order * ((at + width / 2.0) / period + shift);
            let size = sinc(PI * order * width / period);
            Complex::polar(size, -360.0 * (turns % 1.0))
        };
        let both = edge(0.0, rise) - edge(rise + on, fall);
        // Divided by j: a turn by -90 degrees.
        Complex::new(both.im, -both.re) * (height / (PI * order))
    };
    Series::Endless(mean, 1.0 / period, Box::new(coefficient))
}

/// Coefficients of a waveform with bends at `bends` (rising, from the first one one period on) by
/// Gauss's method between them.
fn integrated(value: impl Fn(f64) -> f64 + 'static, bends: Vec<f64>, hz: f64) -> Series {
    /// Places and weights of 8 points in -1 to 1.
    const GAUSS: [(f64, f64); 4] = [
        (0.183_434_642_495_649_8, 0.362_683_783_378_362),
        (0.525_532_409_916_329, 0.313_706_645_877_887_3),
        (0.796_666_477_413_626_7, 0.222_381_034_453_374_48),
        (0.960_289_856_497_536_3, 0.101_228_536_290_376_26),
    ];
    let points = move |order: usize| {
        let mut points = Vec::new();
        for ends in bends.windows(2) {
            let width = ends[1] - ends[0];
            // At most a third of a turn of the coefficient per part.
            let parts = (width * hz * order as f64 * 3.0).ceil().max(4.0);
            for part in 0..parts as usize {
                let half = width / parts / 2.0;
                let middle = ends[0] + (2 * part + 1) as f64 * half;
                for (place, weight) in GAUSS {
                    for t in [middle - half * place, middle + half * place] {
                        points.push((t * hz, weight * half * hz * value(t)));
                    }
                }
            }
        }
        points
    };
    let mean = points(1).iter().map(|p| p.1).sum();
    let coefficient = move |order: usize| {
        let mut sum = Complex::ZERO;
        for (turns, part) in points(order) {
            let angle = TAU * ((order as f64 * turns) % 1.0);
            let turn = Complex::new(lohuwika_math::cos(angle), -lohuwika_math::sin(angle));
            sum += turn * (2.0 * part);
        }
        sum
    };
    Series::Endless(mean, hz, Box::new(coefficient))
}

fn special(source: &Interference) -> Result<Series, Problem> {
    let once = Err(Problem::NoRepeat("it happens once"));
    Ok(match source {
        Interference::Mains {
            rms,
            freq,
            phase,
            harmonics,
            dips,
        } => {
            if !dips.is_empty() {
                return Err(Problem::NoRepeat("it has dips"));
            }
            let peak = SQRT_2 * rms;
            let mut tones = vec![sine(peak, *freq, 0.0, *phase)];
            for h in harmonics {
                tones.push(sine(peak * h.percent / 100.0, h.order * freq, 0.0, h.phase));
            }
            Series::Tones(0.0, tones)
        }
        Interference::RfAm {
            level,
            freq,
            fm,
            depth,
            delay,
        } => {
            // sin a sin b = (cos(a - b) - cos(a + b)) / 2
            let side = SQRT_2 * level * depth / 2.0;
            Series::Tones(
                0.0,
                vec![
                    sine(SQRT_2 * level, *freq, *delay, 0.0),
                    sine(side, freq - fm, *delay, 90.0),
                    sine(-side, freq + fm, *delay, 90.0),
                ],
            )
        }
        Interference::Wifi {
            amp,
            burst,
            duty,
            rise,
            delay,
        } => {
            if *duty <= 0.0 {
                return Ok(Series::Tones(0.0, Vec::new()));
            }
            if *duty >= 1.0 {
                return Ok(Series::Tones(*amp, Vec::new()));
            }
            let period = burst / duty;
            if burst + rise > period || rise > burst {
                return Err(Problem::NoRepeat("its edges are longer than its pauses"));
            }
            trapezoid(0.0, *amp, [*rise, burst - rise, *rise], period, *delay)
        }
        Interference::Ripple {
            amplitude,
            frequency,
            offset,
            phase,
            shape,
        } => {
            let (amplitude, offset, degrees) = (*amplitude, *offset, phase.to_degrees());
            // Even orders 2 n of |sin|: -4 / (pi (4 n^2 - 1)).
            let even = move |order: usize, size: f64| {
                let n = order as f64;
                Complex::polar(-4.0 * size / (PI * (n * n - 1.0)), n * (degrees % 360.0))
            };
            match shape {
                RippleShape::Sine => {
                    Series::Tones(offset, vec![sine(amplitude, *frequency, 0.0, degrees)])
                }
                RippleShape::FullWave => Series::Endless(
                    offset + amplitude * 2.0 / PI,
                    2.0 * frequency,
                    Box::new(move |order| even(2 * order, amplitude)),
                ),
                RippleShape::HalfWave => Series::Endless(
                    offset + amplitude / PI,
                    *frequency,
                    Box::new(move |order| match order {
                        1 => sine(amplitude / 2.0, 0.0, 0.0, degrees).1,
                        _ if order % 2 == 0 => even(order, amplitude / 2.0),
                        _ => Complex::ZERO,
                    }),
                ),
            }
        }
        Interference::CutSine {
            offset,
            amplitude,
            frequency,
            phase,
            min,
            max,
        } => {
            let size = amplitude.abs();
            if offset - size >= *min && offset + size <= *max {
                let tone = sine(*amplitude, *frequency, 0.0, 360.0 * (phase % 1.0));
                return Ok(Series::Tones(*offset, vec![tone]));
            }
            if *frequency <= 0.0 {
                return Ok(Series::Tones(source.at(0.0), Vec::new()));
            }
            let first = source.next_event(0.0);
            let end = first + 1.0 / frequency;
            let mut bends = vec![first];
            let mut t = source.next_event(first);
            while t < end * (1.0 - 1e-9) {
                bends.push(t);
                t = source.next_event(t);
            }
            bends.push(end);
            let source = source.clone();
            integrated(move |t| source.at(t), bends, *frequency)
        }
        Interference::Eft { .. } => {
            return Err(Problem::NoRepeat(
                "its pulses are far shorter than a period",
            ))
        }
        Interference::Pulses { .. } => return Err(Problem::NoRepeat("it ends")),
        Interference::Surge { .. } | Interference::Esd { .. } => return once,
    })
}

fn series(w: &Waveform) -> Result<Series, Problem> {
    if let Some(source) = &w.special {
        return special(source);
    }
    if let Some(first) = w.trace.first() {
        // After its last point a trace is constant.
        if w.trace.iter().any(|p| p.volts != first.volts) {
            return Err(Problem::NoRepeat("a pwl source has an end"));
        }
        return Ok(Series::Tones(first.volts, Vec::new()));
    }
    if w.sine {
        if w.freq == 0.0 || w.high == 0.0 {
            return Ok(Series::Tones(w.at(0.0), Vec::new()));
        }
        if w.damping != 0.0 {
            return Err(Problem::NoRepeat("it is damped"));
        }
        let tone = sine(w.high, w.freq, w.delay, w.phase);
        return Ok(Series::Tones(w.low, vec![tone]));
    }
    if !w.pulse {
        return Ok(Series::Tones(w.high, Vec::new()));
    }
    if w.high == w.low {
        return Ok(Series::Tones(w.low, Vec::new()));
    }
    if w.cycles > 0 {
        return Err(Problem::NoRepeat("it ends after its last pulse"));
    }
    if !(w.period > 0.0 && w.period.is_finite()) {
        return Err(Problem::NoRepeat("the pulse has no period"));
    }
    let times = [w.rise, w.on, w.fall];
    Ok(trapezoid(w.low, w.high - w.low, times, w.period, w.delay))
}

/// Number of the harmonic of `base` at `hz`, both in Hz.
fn order(hz: f64, base: f64, harmonics: usize) -> Result<usize, Problem> {
    let ratio = hz / base;
    let whole = ratio.round();
    if whole < 1.0 || (ratio - whole).abs() > SAME * whole {
        return Err(Problem::NotHarmonic(hz));
    }
    if whole > harmonics as f64 {
        return Err(Problem::TooHigh(hz, whole as usize));
    }
    Ok(whole as usize)
}

/// The coefficients `0..=harmonics` of `w` over the period `1 / hz`: `w(t)` is the real part of
/// the sum of `c[k] exp(2 pi j k hz t)`. `true`: there are more harmonics.
pub(super) fn spectrum(
    w: &Waveform,
    hz: f64,
    harmonics: usize,
) -> Result<(Vec<Complex>, bool), Problem> {
    let mut c = vec![Complex::ZERO; harmonics + 1];
    match series(w)? {
        Series::Tones(mean, tones) => {
            c[0].re = mean;
            for (tone, part) in tones {
                let (tone, part) = if tone < 0.0 {
                    // The other half of the spectrum.
                    (-tone, Complex::new(part.re, -part.im))
                } else {
                    (tone, part)
                };
                if part == Complex::ZERO {
                    continue;
                }
                if tone <= SAME * hz {
                    c[0].re += part.re;
                    continue;
                }
                c[order(tone, hz, harmonics)?] += part;
            }
            Ok((c, false))
        }
        Series::Endless(mean, own, coefficient) => {
            c[0].re = mean;
            let step = order(own, hz, harmonics)?;
            for (own_order, k) in (step..=harmonics).step_by(step).enumerate() {
                c[k] = coefficient(own_order + 1);
            }
            Ok((c, true))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::interference::{Dip, Harmonic};
    use super::super::super::WavePoint;
    use super::*;

    /// The coefficients against sums over `points` samples of `w` after `skip` periods.
    fn check(w: &Waveform, hz: f64, points: usize, limit: f64) {
        let harmonics = 12;
        let (c, _) = spectrum(w, hz, harmonics).expect("periodic");
        let size = c.iter().fold(0.0_f64, |a, c| a.max(c.abs()));
        for (k, got) in c.iter().enumerate() {
            let mut sum = Complex::ZERO;
            for i in 0..points {
                // The middle of a step, so that an edge counts to both sides.
                let turns = (i as f64 + 0.5) / points as f64;
                let value = w.at((3.0 + turns) / hz);
                sum += Complex::polar(value, -360.0 * ((k as f64 * turns) % 1.0));
            }
            let want = sum * (if k == 0 { 1.0 } else { 2.0 } / points as f64);
            assert!(
                (*got - want).abs() <= limit * size,
                "{w:?} {k}: {got:?} for {want:?}"
            );
        }
    }

    fn of(special: Interference) -> Waveform {
        Waveform {
            special: Some(special),
            ..Waveform::default()
        }
    }

    #[test]
    fn coefficients_equal_the_sums_of_the_waveform() {
        let sine = Waveform {
            sine: true,
            low: 0.5,
            high: 2.0,
            freq: 3e3,
            delay: 0.13e-3,
            phase: 40.0,
            ..Waveform::default()
        };
        check(&sine, 1e3, 4096, 1e-11);
        let pulse = Waveform {
            pulse: true,
            low: -1.0,
            high: 3.0,
            delay: 0.21e-3,
            rise: 0.05e-3,
            on: 0.2e-3,
            fall: 0.11e-3,
            period: 1e-3,
            ..Waveform::default()
        };
        check(&pulse, 1e3, 40_000, 1e-7);
        // Edges without a length, and the second harmonic as pulse frequency.
        let square = Waveform {
            rise: 0.0,
            fall: 0.0,
            period: 0.5e-3,
            ..pulse
        };
        check(&square, 1e3, 40_000, 1e-4);
        let mains = Interference::Mains {
            rms: 230.0,
            freq: 50.0,
            phase: 20.0,
            harmonics: vec![Harmonic {
                order: 5.0,
                percent: 6.0,
                phase: 180.0,
            }],
            dips: Vec::new(),
        };
        check(&of(mains), 50.0, 4096, 1e-11);
        let rf = Interference::RfAm {
            level: 3.0,
            freq: 9e3,
            fm: 1e3,
            depth: 0.8,
            delay: 0.3e-3,
        };
        check(&of(rf), 1e3, 4096, 1e-11);
        let wifi = Interference::Wifi {
            amp: 0.4,
            burst: 0.3e-3,
            duty: 0.3,
            rise: 0.02e-3,
            delay: 0.1e-3,
        };
        check(&of(wifi), 1e3, 40_000, 1e-7);
        for shape in [
            RippleShape::Sine,
            RippleShape::FullWave,
            RippleShape::HalfWave,
        ] {
            let ripple = Interference::Ripple {
                amplitude: 2.0,
                frequency: 2e3,
                offset: 0.3,
                phase: 0.7,
                shape,
            };
            check(&of(ripple), 1e3, 40_000, 1e-7);
        }
        for (min, max) in [(-0.4, 1.1), (f64::NEG_INFINITY, 1.1), (-9.0, 9.0)] {
            let cut = Interference::CutSine {
                offset: 0.2,
                amplitude: 1.5,
                frequency: 1e3,
                phase: 0.17,
                min,
                max,
            };
            check(&of(cut), 1e3, 40_000, 1e-7);
        }
    }

    #[test]
    fn waveforms_that_do_not_repeat_are_refused() {
        let point = |time, volts| WavePoint { time, volts };
        let trace = |last| Waveform {
            trace: vec![point(0.0, 1.0), point(1e-3, last)],
            ..Waveform::default()
        };
        assert_eq!(
            spectrum(&trace(1.0), 1e3, 3).expect("constant").0[0].re,
            1.0
        );
        let once = spectrum(&trace(2.0), 1e3, 3).expect_err("ramp");
        assert_eq!(once, Problem::NoRepeat("a pwl source has an end"));
        let sine = |freq, damping| Waveform {
            sine: true,
            high: 1.0,
            freq,
            damping,
            ..Waveform::default()
        };
        let of = |w: &Waveform| spectrum(w, 1e3, 3).expect_err("refused");
        assert_eq!(of(&sine(1.5e3, 0.0)), Problem::NotHarmonic(1.5e3));
        assert_eq!(of(&sine(10.0, 0.0)), Problem::NotHarmonic(10.0));
        assert_eq!(of(&sine(4e3, 0.0)), Problem::TooHigh(4e3, 4));
        assert_eq!(of(&sine(1e3, 1.0)), Problem::NoRepeat("it is damped"));
        assert!(spectrum(&sine(3e3 * (1.0 + 1e-7), 0.0), 1e3, 3).is_ok());
    }

    #[test]
    fn every_waveform_that_happens_once_names_why() {
        let dips = Interference::Mains {
            rms: 230.0,
            freq: 50.0,
            phase: 0.0,
            harmonics: Vec::new(),
            dips: vec![Dip {
                start: 0.0,
                duration: 1.0,
                residual: 0.5,
            }],
        };
        let wifi = |duty, rise| Interference::Wifi {
            amp: 1.0,
            burst: 1e-3,
            duty,
            rise,
            delay: 0.0,
        };
        let eft = Interference::Eft {
            level: 1.0,
            rep: 5e3,
            burst: 15e-3,
            period: 0.3,
            delay: 0.0,
        };
        let surge = Interference::Surge {
            level: 1.0,
            scale: 1.0,
            delay: 0.0,
        };
        let esd = Interference::Esd {
            level: 1.0,
            delay: 0.0,
        };
        let pulses = Interference::Pulses {
            peak: 1.0,
            rise: 1e-9,
            decay: 1e-6,
            delay: 0.0,
            interval: 1e-3,
            count: 3.0,
        };
        let edges = "its edges are longer than its pauses";
        for (source, why) in [
            (dips, "it has dips"),
            // Pause of 0.11 ms, edge of 0.2 ms; and an edge longer than the burst.
            (wifi(0.9, 0.2e-3), edges),
            (wifi(0.1, 2e-3), edges),
            (eft, "its pulses are far shorter than a period"),
            (surge, "it happens once"),
            (esd, "it happens once"),
            (pulses, "it ends"),
        ] {
            let got = spectrum(&of(source.clone()), 1e3, 3).expect_err("once");
            assert_eq!(got, Problem::NoRepeat(why), "{source:?}");
        }
        let square = Waveform {
            pulse: true,
            high: 1.0,
            on: 0.5e-3,
            period: 1e-3,
            ..Waveform::default()
        };
        for (w, why) in [
            (
                Waveform {
                    cycles: 1,
                    ..square.clone()
                },
                "it ends after its last pulse",
            ),
            (
                Waveform {
                    period: 0.0,
                    ..square
                },
                "the pulse has no period",
            ),
        ] {
            assert_eq!(
                spectrum(&w, 1e3, 3).expect_err("once"),
                Problem::NoRepeat(why)
            );
        }
    }

    #[test]
    fn a_waveform_without_a_swing_has_only_a_mean() {
        let wifi = |duty| {
            of(Interference::Wifi {
                amp: 0.4,
                burst: 1e-3,
                duty,
                rise: 0.0,
                delay: 0.0,
            })
        };
        let flat = Waveform {
            pulse: true,
            low: 2.0,
            high: 2.0,
            ..Waveform::default()
        };
        for (w, mean) in [(wifi(0.0), 0.0), (wifi(1.0), 0.4), (flat, 2.0)] {
            let (c, more) = spectrum(&w, 1e3, 3).expect("constant");
            assert!(!more);
            assert_eq!(c[0], Complex::from(mean));
            assert_eq!(c[1..], [Complex::ZERO; 3]);
        }
    }

    #[test]
    fn a_square_wave_has_the_odd_harmonics_only() {
        // 0 to 1, half the period: 1/2 + (2 / (pi k)) sin(k w t) for odd k.
        let square = Waveform {
            pulse: true,
            high: 1.0,
            on: 0.5e-3,
            period: 1e-3,
            ..Waveform::default()
        };
        let (c, more) = spectrum(&square, 1e3, 3).expect("periodic");
        assert!(more);
        assert_eq!(c[0].re, 0.5);
        // sin(x) = cos(x - 90 deg): the coefficient is -j times the size. A few roundings.
        for k in [1, 3] {
            let want = Complex::new(0.0, -2.0 / (PI * k as f64));
            assert!((c[k] - want).abs() < 1e-15, "{k}: {:?}", c[k]);
        }
        assert!(c[2].abs() < 1e-15);
    }
}
