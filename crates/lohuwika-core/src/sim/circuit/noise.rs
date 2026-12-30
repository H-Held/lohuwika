// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Noise analysis (LoHuWiKa#066): density of the noise at an output, from the noise currents of
//! the devices at the operating point. Formulas and limits: `docs/api/noise-analysis.md`.
//!
//! One solve with the transposed matrix gives the way from every node to the output at once.

use lohuwika_math::complex::Complex;

use super::ac::{AcError, Linear, SmallSignal, System};
use super::device::{bjt_terminal, Device, Kind};
use super::transient::{diode_law, mosfet_law, v_at};
use super::Circuit;
use crate::error::{invalid, Result};

/// Boltzmann constant in J/K, exact in the SI.
pub const BOLTZMANN: f64 = 1.380_649e-23;
/// Elementary charge in C, exact in the SI.
pub const ELECTRON_CHARGE: f64 = 1.602_176_634e-19;
/// Default temperature in K: 27 degC.
pub const NOISE_KELVIN: f64 = 300.15;

/// A gain below this part of the terms it is the sum of is only their rounding: the two voltages
/// of the output, and the terms of the equations behind them (LoHuWiKa#327).
const CANCELLED: f64 = 1e-14;

/// A gain that still changes by more than half after so many refinements is only the rounding of
/// the factors: each one makes it smaller by many decades (LoHuWiKa#327).
const REFINEMENTS: usize = 3;

/// Power density of a noise current in A^2/Hz.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Density {
    /// `white + flicker / f`
    Current { white: f64, flicker: f64 },
    /// `4 k T Re(Y)` of the [`Admittance`](super::Admittance) of the device, or of the resistor
    /// of a ferrite bead with tables.
    Form,
}

/// Noise current between two nodes.
#[derive(Debug, Clone, Copy)]
struct Source {
    /// Place of its device in the list of the noisy devices.
    place: usize,
    from: usize,
    to: usize,
    density: Density,
}

/// What [`Linear::noise`] calculates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoiseSetup {
    /// Nodes of the output voltage, first minus second; 0 is ground.
    pub output: [usize; 2],
    /// Device index of the voltage or current source that is the input.
    pub input: usize,
    /// Temperature of the resistances and channels in K.
    pub kelvin: f64,
}

/// Noise at one frequency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoisePoint<'a> {
    /// Frequency in Hz.
    pub hz: f64,
    /// Power density at the output in V^2/Hz: the sum of `parts`.
    pub output: f64,
    /// Magnitude of the gain from the input to the output, in V/V or V/A; 0 when the output does
    /// not see the input.
    pub gain: f64,
    /// Contribution of each device of [`Linear::noisy_devices`] in V^2/Hz.
    pub parts: &'a [f64],
}

impl NoisePoint<'_> {
    /// Noise at the output in V/sqrt(Hz).
    #[must_use]
    pub fn at_output(&self) -> f64 {
        self.output.sqrt()
    }

    /// The same noise as a signal of the input, in V/sqrt(Hz) or A/sqrt(Hz); infinite without a
    /// gain.
    #[must_use]
    pub fn at_input(&self) -> f64 {
        if self.gain == 0.0 {
            f64::INFINITY
        } else {
            self.at_output() / self.gain
        }
    }
}

/// Integral of a density over the frequency. Between two points the density is a power of the
/// frequency, a line in a plot with two logarithmic axes: exact for white and for 1/f noise.
#[derive(Debug, Default)]
struct Power {
    last: Option<(f64, f64)>,
    total: f64,
}

impl Power {
    fn add(&mut self, hz: f64, density: f64) {
        if let Some((f, s)) = self.last {
            self.total += if s > 0.0 && density > 0.0 && hz > f {
                let octaves = lohuwika_math::ln(hz / f);
                // Integral of s (x / f)^m dx, with e = (m + 1) ln(hz / f).
                let e = lohuwika_math::ln(density / s) + octaves;
                let part = if e.abs() < 1e-6 {
                    1.0 + 0.5 * e
                } else {
                    (lohuwika_math::exp(e) - 1.0) / e
                };
                s * f * octaves * part
            } else {
                0.5 * (s + density) * (hz - f)
            };
        }
        self.last = Some((hz, density));
    }
}

/// White noise of the channel as the conductance `gamma gd0` that has it as thermal noise, for
/// the drain current law of the engine. `gd0` is the conductance at 0 V between drain and
/// source; `gamma` falls from 1 there to 2/3 in saturation (van der Ziel).
fn channel_siemens(d: &Device, v: [f64; 3]) -> f64 {
    let (v, threshold) = if d.kind() == Kind::Nmos {
        (v, d.p)
    } else {
        (v.map(|v| -v), -d.p)
    };
    let source = v[0].min(v[2]);
    let (overdrive, across) = (v[1] - source - threshold, (v[0] - v[2]).abs());
    if overdrive <= 0.0 {
        return 0.0;
    }
    let open = (1.0 - across / overdrive).max(0.0);
    let gamma = 2.0 / 3.0 * (1.0 + open + open * open) / (1.0 + open);
    gamma * d.v * overdrive * (1.0 + d.q * across)
}

impl Linear<'_> {
    /// Noise currents of all devices, in the order of the devices.
    fn noise_sources(&self, kelvin: f64) -> (Vec<Source>, Vec<usize>) {
        let (mut sources, mut devices) = (Vec::new(), Vec::new());
        let thermal = 4.0 * BOLTZMANN * kelvin;
        let x = &self.bias.x[..];
        for (k, d) in self.circuit.devices.iter().enumerate() {
            let white = |white: f64| Density::Current {
                white,
                flicker: 0.0,
            };
            let shot = |amps: f64| white(2.0 * ELECTRON_CHARGE * amps.abs());
            let v = [d.a, d.c, d.b].map(|n| v_at(x, n));
            let across = v[0] - v[2];
            let on = self.bias.on[k];
            let own: [Option<(usize, usize, Density)>; 2] = match d.kind() {
                _ if matches!(d.small, SmallSignal::Admittance(_)) => {
                    [Some((d.a, d.b, Density::Form)), None]
                }
                Kind::R if matches!(d.small, SmallSignal::Bead(_)) => {
                    [Some((d.a, d.b, Density::Form)), None]
                }
                Kind::R => [Some((d.a, d.b, white(thermal / d.v.abs()))), None],
                Kind::Sw => {
                    let ohms = if on { d.v } else { d.p };
                    [Some((d.a, d.b, white(thermal / ohms))), None]
                }
                Kind::Drv if on => [Some((d.c, d.d, white(thermal / d.v))), None],
                Kind::Drv => [Some((d.c, d.b, white(thermal / d.p))), None],
                Kind::D => [Some((d.a, d.b, shot(diode_law(d, across).0))), None],
                Kind::Led => [Some((d.a, d.b, shot(d.led.amps(across)))), None],
                Kind::Npn | Kind::Pnp => [
                    Some((d.a, d.b, shot(bjt_terminal(d, &v, false)))),
                    Some((d.c, d.b, shot(bjt_terminal(d, &v, true)))),
                ],
                Kind::Nmos | Kind::Pmos => {
                    let amps = mosfet_law(d, &v).abs();
                    let flicker = if d.r > 0.0 && amps > 0.0 {
                        d.r * lohuwika_math::powf(amps, d.s)
                    } else {
                        0.0
                    };
                    let density = Density::Current {
                        white: thermal * channel_siemens(d, v),
                        flicker,
                    };
                    [Some((d.a, d.b, density)), None]
                }
                Kind::C | Kind::L | Kind::V | Kind::I | Kind::Bi | Kind::Bv | Kind::Charge => {
                    continue
                }
            };
            for (from, to, density) in own.into_iter().flatten() {
                sources.push(Source {
                    place: devices.len(),
                    from,
                    to,
                    density,
                });
            }
            devices.push(k);
        }
        (sources, devices)
    }

    /// Index of every device with a noise of its own, also when it is 0 at the operating point.
    #[must_use]
    pub fn noisy_devices(&self) -> Vec<usize> {
        self.noise_sources(NOISE_KELVIN).1
    }

    /// Noise density at the output for each of `frequencies` in Hz, rising; `row` takes the
    /// points. Returns the noise voltage over the whole range in V rms.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, NoiseSetup, Settings, NOISE_KELVIN};
    /// let mut c = Circuit::new();
    /// c.current("0", "out", 0.0).unwrap();
    /// c.resistor("out", "0", 1e3).unwrap();
    /// let linear = c.small_signal(&Settings::default()).unwrap();
    /// let setup = NoiseSetup { output: [1, 0], input: 0, kelvin: NOISE_KELVIN };
    /// let mut nv = 0.0;
    /// let rms = linear.noise(&setup, &[1.0, 101.0], &mut |p| nv = p.at_output() * 1e9).unwrap();
    /// // sqrt(4 k T R)
    /// assert!((nv - 4.071).abs() < 1e-3);
    /// assert!((rms * 1e9 - 10.0 * nv).abs() < 1e-6);
    /// ```
    ///
    /// # Errors
    /// [`AcError::Singular`] at the first frequency without a solution; the points before it are
    /// given out. [`AcError::Other`]: the input is no source, a node does not exist, or the
    /// temperature is not a positive number.
    pub fn noise(
        &self,
        setup: &NoiseSetup,
        frequencies: &[f64],
        row: &mut dyn FnMut(&NoisePoint<'_>),
    ) -> std::result::Result<f64, AcError> {
        let n = self.unknowns();
        let nodes = self.circuit.names.len();
        if setup.output.iter().any(|&k| k >= nodes) {
            invalid("noise: no such output node")?;
        }
        if !(setup.kelvin > 0.0 && setup.kelvin.is_finite()) {
            invalid("noise: the temperature must be positive")?;
        }
        let mut drive = vec![Complex::ZERO; n];
        self.drive(setup.input, Complex::ONE, &mut drive)?;
        let mut output = vec![Complex::ZERO; n];
        let [plus, minus] = setup.output;
        if plus > 0 {
            output[plus - 1] += Complex::ONE;
        }
        if minus > 0 {
            output[minus - 1] += -Complex::ONE;
        }
        let (sources, devices) = self.noise_sources(setup.kelvin);
        let mut parts = vec![0.0; devices.len()];
        let mut system = System::new(self)?;
        let (mut way, mut x) = (Vec::new(), Vec::new());
        let mut power = Power::default();
        let at = |x: &[Complex], node: usize| match node {
            0 => Complex::ZERO,
            _ => x[node - 1],
        };
        for &hz in frequencies {
            system.factor(hz)?;
            x.clone_from(&drive);
            system.solve(&mut x)?;
            way.clone_from(&output);
            system.solve_transposed(&mut way)?;
            let mut gain = at(&x, plus) - at(&x, minus);
            let mut settled = false;
            for _ in 0..REFINEMENTS {
                system.refine(&drive, &mut x)?;
                let better = at(&x, plus) - at(&x, minus);
                settled = (better - gain).abs() <= 0.5 * better.abs();
                if settled {
                    break;
                }
                gain = better;
            }
            let (a, b) = (at(&x, plus), at(&x, minus));
            let mut gain = if settled { gain.abs() } else { 0.0 };
            if gain < CANCELLED * (a.abs() + b.abs()).max(system.terms(&way, &x)) {
                gain = 0.0;
            }
            parts.fill(0.0);
            for s in &sources {
                let density = match s.density {
                    Density::Current { white, flicker } => white + flicker / hz,
                    Density::Form => {
                        let device = devices[s.place];
                        let siemens = match &self.circuit.devices[device].small {
                            SmallSignal::Admittance(form) => form(hz).re.max(0.0),
                            SmallSignal::Bead(bead) => self.bead_value(device, bead, hz).re,
                            _ => 0.0,
                        };
                        4.0 * BOLTZMANN * setup.kelvin * siemens
                    }
                };
                let ohms = (at(&way, s.to) - at(&way, s.from)).abs();
                parts[s.place] += density * ohms * ohms;
            }
            let sum = parts.iter().sum();
            power.add(hz, sum);
            row(&NoisePoint {
                hz,
                output: sum,
                gain,
                parts: &parts,
            });
        }
        Ok(power.total.sqrt())
    }
}

impl Circuit {
    /// Flicker noise of the MOSFET added last, only for [`Linear::noise`]: the power density of
    /// its drain current gets `kf |Id|^af / f` in A^2/Hz.
    ///
    /// # Errors
    /// The last device is no MOSFET; `kf` is negative; `af` is not positive.
    pub fn mosfet_flicker(&mut self, kf: f64, af: f64) -> Result<()> {
        if !(kf >= 0.0 && kf.is_finite() && af > 0.0 && af.is_finite()) {
            return invalid("kf must not be negative, af must be positive");
        }
        match self.devices.last_mut() {
            Some(d) if matches!(d.kind(), Kind::Nmos | Kind::Pmos) => {
                (d.r, d.s) = (kf, af);
                Ok(())
            }
            _ => invalid("flicker noise needs a MOSFET as last device"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::circuit::{Settings, Waveform};

    fn near(got: f64, want: f64, relative: f64) {
        assert!(
            (got - want).abs() <= relative * want.abs(),
            "{got} for {want}"
        );
    }

    #[test]
    fn power_of_white_flicker_and_steep_noise() {
        let total = |f: &dyn Fn(f64) -> f64, at: &[f64]| {
            let mut p = Power::default();
            at.iter().for_each(|&hz| p.add(hz, f(hz)));
            p.total
        };
        let at = [1.0, 3.0, 100.0];
        near(total(&|_| 2.0, &at), 198.0, 1e-12);
        near(
            total(&|f| 2.0 / f, &at),
            2.0 * lohuwika_math::ln(100.0),
            1e-12,
        );
        near(total(&|f| 2.0 / (f * f), &at), 2.0 * 0.99, 1e-12);
        // Around the exponent -1 the two forms meet.
        near(
            total(&|f| lohuwika_math::powf(f, -1.0 + 3e-7), &[1.0, 10.0]),
            lohuwika_math::ln(10.0) * (1.0 + 1.5e-7 * lohuwika_math::ln(10.0)),
            1e-9,
        );
        assert_eq!(
            total(&|f| if f > 1.0 { 2.0 } else { 0.0 }, &[1.0, 2.0]),
            1.0
        );
        assert_eq!(total(&|_| 2.0, &[5.0]), 0.0);
    }

    /// The channel is a resistor without a voltage and has 2/3 gm in saturation.
    #[test]
    fn noise_of_the_channel() {
        for (kind, sign) in [(Kind::Nmos, 1.0), (Kind::Pmos, -1.0)] {
            let mut d = Device::new(kind, 1, 0);
            (d.v, d.p, d.q) = (2e-3, sign, 0.1);
            let siemens = |v: [f64; 3]| channel_siemens(&d, v.map(|v| v * sign));
            near(siemens([0.0, 3.0, 0.0]), 4e-3, 1e-12);
            near(siemens([5.0, 3.0, 0.0]), 2.0 / 3.0 * 4e-3 * 1.5, 1e-12);
            // Half of the saturation voltage: 2/3 (1 + 1/2 + 1/4) / (3/2) = 7/9.
            near(siemens([1.0, 3.0, 0.0]), 7.0 / 9.0 * 4e-3 * 1.1, 1e-12);
            // Drain and source exchanged.
            near(siemens([0.0, 3.0, 5.0]), 2.0 / 3.0 * 4e-3 * 1.5, 1e-12);
            near(siemens([0.0, 3.0, 1.0]), siemens([1.0, 3.0, 0.0]), 1e-12);
            assert_eq!(siemens([5.0, 0.9, 0.0]), 0.0);
        }
    }

    fn divider() -> Circuit {
        let mut c = Circuit::new();
        c.voltage("in", "0", Waveform::default(), "")
            .expect("source");
        c.resistor("in", "out", 1e3).expect("resistor");
        c.resistor("out", "0", 1e3).expect("resistor");
        c
    }

    /// Density and gain at the output `out`.
    fn point(c: &Circuit, hz: f64) -> (f64, f64) {
        let linear = c.small_signal(&Settings::default()).expect("bias");
        let setup = NoiseSetup {
            output: [2, 0],
            input: 0,
            kelvin: NOISE_KELVIN,
        };
        let mut found = (0.0, 0.0);
        linear
            .noise(&setup, &[hz], &mut |p| found = (p.output, p.gain))
            .expect("noise");
        found
    }

    /// An admittance has the thermal noise of its real part, and its own gain.
    #[test]
    fn an_admittance_that_depends_on_the_frequency() {
        let mut c = divider();
        // No way from the input at 100 Hz.
        let y = |hz: f64| Complex::new(if hz == 100.0 { 0.0 } else { 1e-3 }, 0.0);
        c.devices[1].small = SmallSignal::Admittance(Box::new(y));
        let thermal = 4.0 * BOLTZMANN * NOISE_KELVIN;
        let (s, gain) = point(&c, 50.0);
        near(s, thermal * 500.0, 1e-12);
        near(gain, 0.5, 1e-12);
        let (s, gain) = point(&c, 100.0);
        near(s, thermal * 1e3, 1e-12);
        assert_eq!(gain, 0.0);
    }

    #[test]
    fn wrong_setups_are_refused() {
        let mut c = divider();
        {
            let linear = c.small_signal(&Settings::default()).expect("bias");
            for (output, input, kelvin, text) in [
                (
                    [2, 0],
                    1,
                    300.0,
                    "ac: device 1 is no voltage or current source",
                ),
                ([9, 0], 0, 300.0, "noise: no such output node"),
                ([2, 0], 0, 0.0, "noise: the temperature must be positive"),
            ] {
                let setup = NoiseSetup {
                    output,
                    input,
                    kelvin,
                };
                let e = linear.noise(&setup, &[1.0], &mut |_| panic!("no point"));
                assert_eq!(e.expect_err("refused").to_string(), text);
            }
        }
        let e = c.mosfet_flicker(1e-12, 1.0).expect_err("no MOSFET");
        assert_eq!(e.message(), "flicker noise needs a MOSFET as last device");
        c.nmos("out", "in", "0", 1e-3, 1.0, 0.0).expect("nmos");
        for (kf, af) in [(-1.0, 1.0), (f64::NAN, 1.0), (1.0, 0.0)] {
            let e = c.mosfet_flicker(kf, af).expect_err("parameters");
            assert_eq!(e.message(), "kf must not be negative, af must be positive");
        }
        c.mosfet_flicker(1e-12, 1.0).expect("valid");
    }
}
