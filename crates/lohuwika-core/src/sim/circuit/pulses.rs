// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Steps that hide no pulse at a bus pin (LoHuWiKa#279).
//!
//! An edge at a pin is found from the two ends of a step. `PULSE`, `PWL` and drivers give a
//! point at every corner, so no pulse fits between two points. `SIN` and B sources of the time
//! have no corners: this module finds the ones that reach a pin, and the time at which they turn
//! from rising to falling or back. With a point there every step sees a monotone source.

use super::device::{Device, Kind, Term};
use super::transient::Controls;
use super::waveform::Waveform;
use super::Circuit;

/// Fractional part of the golden ratio: spreads the samples of [`scan`].
const GOLDEN: f64 = 0.618_033_988_749_894_9;

/// Source without corners that acts on a pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Source {
    /// Its device.
    device: usize,
    /// It sets the pin voltage itself. Otherwise parts in between can delay it.
    direct: bool,
}

/// What a source asks of the step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Demand {
    /// Longest step in s, infinity: no limit.
    pub(super) step: f64,
    /// The source is too fast to be followed.
    pub(super) lost: bool,
}

impl Demand {
    const NONE: Self = Self {
        step: f64::INFINITY,
        lost: false,
    };
}

/// How closely a pin is watched.
#[derive(Debug, Clone, Copy)]
pub(super) struct Watch {
    /// Largest step without a look at the B sources.
    pub(super) window: f64,
    /// Time between two looks.
    pub(super) spacing: f64,
    /// A sine at the pin with less between its peaks makes no edge.
    pub(super) swing: f64,
    /// Shortest pulse to follow behind other parts.
    pub(super) shortest: f64,
}

fn is_sine(w: &Waveform) -> bool {
    w.sine && w.special.is_none() && w.trace.is_empty() && w.freq > 0.0 && w.high != 0.0
}

/// The value changes with the time, and [`Waveform::next_event`] does not name the times.
fn without_corners(d: &Device) -> bool {
    match d.kind() {
        Kind::V => is_sine(&d.wave),
        Kind::I => d.shaped && d.drive.is_none() && is_sine(&d.wave),
        Kind::Bv | Kind::Bi => d.terms.contains(&Term::Time),
        _ => false,
    }
}

/// `d` alone sets the voltage of node `n` against ground.
fn fixes(d: &Device, n: usize) -> bool {
    let ends = (d.a == n && d.b == 0) || (d.b == n && d.a == 0);
    ends && matches!(d.kind(), Kind::V | Kind::Bv)
}

/// Nodes of `d` whose currents or voltages act on its other nodes.
fn terminals(d: &Device) -> Vec<usize> {
    match d.kind() {
        Kind::Nmos | Kind::Pmos | Kind::Npn | Kind::Pnp => vec![d.a, d.b, d.c],
        // The control pins of a switch and the input of a gate driver only sense.
        Kind::Drv => vec![d.b, d.c, d.d],
        _ => vec![d.a, d.b],
    }
}

/// Search for the sources that act on a pin.
struct Reach<'a> {
    circuit: &'a Circuit,
    /// Per node: visited, visited for its currents.
    seen: Vec<[bool; 2]>,
    taken: Vec<bool>,
    /// Nodes to visit; `true`: for the currents, also when a source sets the voltage.
    open: Vec<(usize, bool)>,
}

impl Reach<'_> {
    fn terms(&mut self, terms: &[Term]) {
        for &term in terms {
            match term {
                Term::Node(n) => self.open.push((n, false)),
                Term::Current(k) => {
                    let d = &self.circuit.devices[k];
                    self.open.extend([(d.a, true), (d.b, true)]);
                    self.take(k);
                }
                Term::Slot(_) => {
                    let all = self.circuit.machines.iter().flat_map(|m| m.controls());
                    let own: Vec<Term> = all
                        .filter(|t| !matches!(t, Term::Slot(_)))
                        .copied()
                        .collect();
                    self.terms(&own);
                }
                Term::Time => {}
            }
        }
    }

    /// Device `k` acts on the pin.
    fn take(&mut self, k: usize) {
        if std::mem::replace(&mut self.taken[k], true) {
            return;
        }
        let d = &self.circuit.devices[k];
        self.terms(&d.terms);
        if matches!(d.kind(), Kind::Sw | Kind::Drv) {
            let sensed = [d.a, d.b, d.c, d.d];
            self.open.extend(sensed.map(|n| (n, false)));
        }
        let couplings = self.circuit.couplings.iter().map(|m| (m.l1, m.l2));
        let cores = self.circuit.cores.iter().map(|m| (m.l1, m.l2));
        for (l1, l2) in couplings.chain(cores) {
            for (one, other) in [(l1, l2), (l2, l1)] {
                if one == k {
                    self.take(other);
                    let d = &self.circuit.devices[other];
                    self.open.extend([(d.a, false), (d.b, false)]);
                }
            }
        }
    }

    fn run(&mut self) {
        let c = self.circuit;
        while let Some((n, currents)) = self.open.pop() {
            if n == 0 || std::mem::replace(&mut self.seen[n][usize::from(currents)], true) {
                continue;
            }
            let fixed = c.devices.iter().position(|d| fixes(d, n));
            if let (Some(k), false) = (fixed, currents) {
                self.take(k);
                continue;
            }
            for (k, d) in c.devices.iter().enumerate() {
                let nodes = terminals(d);
                if nodes.contains(&n) {
                    self.take(k);
                    self.open.extend(nodes.iter().map(|&m| (m, false)));
                }
            }
        }
    }
}

/// Sources without corners that act on the voltage from `pin` to `ground`.
pub(super) fn sources(c: &Circuit, pin: usize, ground: usize) -> Vec<Source> {
    let mut reach = Reach {
        circuit: c,
        seen: vec![[false; 2]; c.names.len()],
        taken: vec![false; c.devices.len()],
        open: vec![(pin, false), (ground, false)],
    };
    reach.run();
    let devices = c.devices.iter().enumerate();
    devices
        .filter(|&(k, d)| reach.taken[k] && without_corners(d))
        .map(|(device, d)| Source {
            device,
            direct: ground == 0 && fixes(d, pin),
        })
        .collect()
}

impl Source {
    /// Largest step from time `t` with the solution `x`.
    pub(super) fn demand(
        &self,
        c: &Circuit,
        ctl: &Controls<'_>,
        (t, x): (f64, &[f64]),
        w: &Watch,
    ) -> Demand {
        let d = &c.devices[self.device];
        if matches!(d.kind(), Kind::V | Kind::I) {
            return self.sine(&d.wave, t, w);
        }
        // The other controls keep their values: what they do is seen at their own sources.
        let mut v: Vec<f64> = d.terms.iter().map(|&k| ctl.value(x, k, t)).collect();
        let f = super::transient::behaviour(d);
        let value = |s: f64| {
            for (v, term) in v.iter_mut().zip(&d.terms) {
                if *term == Term::Time {
                    *v = t + s;
                }
            }
            f(&v)
        };
        let window = if self.direct { 1.0 } else { 3.0 } * w.window;
        let Demand { step, lost } = scan(value, (t, window), w.spacing);
        Demand {
            step: self.part(step, 3.0 * w.spacing),
            lost,
        }
    }

    /// The step to a turn that is `turn` ahead. Behind other parts the pin turns later than the
    /// source, so there are points in between: up to `last` before the turn.
    fn part(&self, turn: f64, last: f64) -> f64 {
        if self.direct || turn <= last {
            turn
        } else {
            turn / 3.0
        }
    }

    fn sine(&self, wave: &Waveform, t: f64, w: &Watch) -> Demand {
        if t < wave.delay - 1e-14 {
            return Demand::NONE;
        }
        let half = 0.5 / wave.freq;
        if self.direct && wave.damping >= 0.0 && 2.0 * wave.high.abs() < w.swing {
            return Demand::NONE;
        }
        if !self.direct && half < w.shortest {
            return Demand {
                lost: true,
                ..Demand::NONE
            };
        }
        // A turn is where the derivative is 0: tan(angle) = omega / damping.
        let omega = std::f64::consts::TAU * wave.freq;
        let mut first = 0.5;
        if wave.damping != 0.0 {
            first = lohuwika_math::atan(omega / wave.damping) / std::f64::consts::PI;
            first += f64::from(u8::from(first < 0.0));
        }
        let place = (t - wave.delay) / half + wave.phase / 180.0 - first;
        // Not the turn that was just reached.
        let next = (place + 1e-3).floor() + 1.0;
        let turn = (next - place) * half;
        Demand {
            step: self.part(turn, 0.34 * half),
            lost: false,
        }
    }
}

/// First turn of `value` in a step of the length `window` from time `t`, from samples that are at most 1.5
/// `spacing` apart. Uneven distances: a source as fast as the samples does not look slow.
/// Less than a thousandth of the value on the way back is no turn.
fn scan(mut value: impl FnMut(f64) -> f64, (t, window): (f64, f64), spacing: f64) -> Demand {
    let count = (window / spacing).ceil();
    if !(count >= 2.0 && count.is_finite()) {
        return Demand::NONE;
    }
    let first = value(0.0);
    // Highest and lowest sample: value and time.
    let (mut high, mut low) = ((first, 0.0), (first, 0.0));
    let mut largest = first.abs();
    let mut before = [first; 2];
    let mut rising = None;
    for k in 1..=count as u64 {
        let k = k as f64;
        let s = if k < count {
            (k + 0.5 * (k * GOLDEN + t / spacing).fract()) * window / count
        } else {
            window
        };
        let v = value(s);
        largest = largest.max(v.abs());
        if v >= high.0 {
            high = (v, s);
        }
        if v <= low.0 {
            low = (v, s);
        }
        let back = 1e-3 * largest;
        if rising.is_none() && high.0 - low.0 > back {
            rising = Some(high.1 > low.1);
        }
        let turn = match rising {
            Some(true) if v < high.0 - back => high.1,
            Some(false) if v > low.0 + back => low.1,
            _ => {
                before = [before[1], v];
                continue;
            }
        };
        // A pulse that only one sample sees: the next one can fall between two samples. The
        // samples behind it tell how far the source goes.
        let (there, back) = (before[1] - before[0], v - before[1]);
        let mut lost = there * back < 0.0;
        if lost {
            let next = (1..=8).map(|k| value(s + f64::from(k) * spacing));
            let ends = next.fold((high.0, low.0), |(h, l), v| (h.max(v), l.min(v)));
            let whole = (ends.0 - ends.1).max(0.2 * largest);
            lost = there.abs().min(back.abs()) > 0.5 * whole;
        }
        return Demand { step: turn, lost };
    }
    Demand::NONE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, delay: f64, phase: f64, damping: f64) -> Waveform {
        Waveform {
            low: 1.65,
            high: 1.65,
            sine: true,
            freq,
            delay,
            phase,
            damping,
            ..Waveform::default()
        }
    }

    const WATCH: Watch = Watch {
        window: 1e-6,
        spacing: 12.5e-9,
        swing: 0.8,
        shortest: 25e-9,
    };
    const DIRECT: Source = Source {
        device: 0,
        direct: true,
    };
    const BEHIND: Source = Source {
        device: 0,
        direct: false,
    };

    /// Every step to a turn ends where the sine is highest or lowest.
    #[test]
    fn turns_of_a_sine() {
        for (freq, phase, damping) in [
            (1e6, -90.0, 0.0),
            (1e6, 0.0, 0.0),
            (3e5, 200.0, 0.0),
            (1e6, 30.0, 2e5),
            (1e6, 30.0, -2e5),
        ] {
            let w = sine(freq, 1e-6, phase, damping);
            let mut t = 1e-6;
            for _ in 0..40 {
                let d = DIRECT.sine(&w, t, &WATCH);
                assert!(!d.lost && d.step > 0.0 && d.step <= 0.5001 / freq);
                t += d.step;
                let e = 1e-3 / freq;
                let [a, b, c] = [t - e, t, t + e].map(|t| w.at(t));
                assert!((b - a) * (c - b) <= 0.0, "{freq} {phase} {damping} at {t}");
            }
            // Behind other parts: 4 points for each half period.
            let (mut s, mut n) = (t, 0);
            while s < t + 5.0 / freq * (1.0 - 1e-6) {
                s += BEHIND.sine(&w, s, &WATCH).step;
                n += 1;
            }
            assert_eq!(n, 40);
        }
    }

    #[test]
    fn sines_that_ask_for_nothing() {
        let w = sine(1e6, 1e-6, 0.0, 0.0);
        assert_eq!(DIRECT.sine(&w, 0.5e-6, &WATCH), Demand::NONE);
        let small = Waveform {
            high: 0.39,
            ..w.clone()
        };
        assert_eq!(DIRECT.sine(&small, 2e-6, &WATCH), Demand::NONE);
        // Behind other parts it can be amplified.
        assert!(BEHIND.sine(&small, 2e-6, &WATCH).step < 1e-6);
        let fast = sine(21e6, 0.0, 0.0, 0.0);
        assert!(BEHIND.sine(&fast, 0.0, &WATCH).lost);
        assert!(DIRECT.sine(&fast, 0.0, &WATCH).step < 25e-9);
    }

    /// Every pulse of 25 ns is found, whatever its place.
    #[test]
    fn scan_finds_short_pulses() {
        for k in 1..400 {
            let start = f64::from(k) * 2.4e-9;
            let pulse = |s: f64| f64::from(u8::from(s >= start && s < start + 25e-9));
            let d = scan(pulse, (0.0, 1e-6), 12.5e-9);
            let turn = d.step;
            assert!((start..start + 25e-9).contains(&turn), "{start}: {turn}");
        }
    }

    #[test]
    fn scan_tells_fast_sources_from_slow_ones() {
        let square = |f: f64| move |s: f64| f64::from(u8::from((s * f + 0.1).fract() < 0.5));
        let wave = |f: f64| move |s: f64| lohuwika_math::sin(std::f64::consts::TAU * f * s);
        for f in [1e5, 1e6, 3.7e6, 10e6] {
            for phase in 0..50 {
                let p = f64::from(phase) / 50.0 / f;
                assert!(!scan(|s| square(f)(s + p), (p, 1e-6), 12.5e-9).lost);
                assert!(!scan(|s| wave(f)(s + p), (p, 1e-6), 12.5e-9).lost);
            }
        }
        // Also at the frequency of the samples and its multiples.
        for f in [40e6, 80e6, 160e6, 1e9] {
            let lost = |f: f64| {
                let mut t = 0.0;
                (0..200).any(|_| {
                    let d = scan(|s| square(f)(s + t), (t, 1e-6), 12.5e-9);
                    t += d.step.min(1e-6);
                    d.lost
                })
            };
            assert!(lost(f), "{f}");
        }
        // A saw tooth turns twice within one sample, but that is no pulse.
        let saw = |s: f64| (s * 1e6 + 0.3).fract();
        assert!(!scan(saw, (0.0, 1e-6), 12.5e-9).lost);
        assert_eq!(scan(|_| 2.0, (0.0, 1e-6), 12.5e-9), Demand::NONE);
        assert_eq!(scan(|_| f64::NAN, (0.0, 1e-6), 12.5e-9), Demand::NONE);
        assert_eq!(scan(saw, (0.0, 1e-8), 12.5e-9), Demand::NONE);
    }

    /// `(name of the net with the source, direct)` for the pin `pin`.
    fn found(c: &Circuit, pin: &str) -> Vec<(String, bool)> {
        let n = c.mapping[pin];
        let all = sources(c, n, 0).into_iter();
        all.map(|s| (c.names[c.devices[s.device].a].clone(), s.direct))
            .collect()
    }

    #[test]
    fn sources_that_reach_a_pin() {
        let mut c = Circuit::new();
        let s = || sine(1e6, 0.0, 0.0, 0.0);
        c.voltage("osc", "0", s(), "").expect("osc");
        c.voltage("other", "0", s(), "").expect("other");
        let dc = Waveform {
            high: 3.3,
            ..Waveform::default()
        };
        c.voltage("vs", "0", dc, "").expect("vs");
        // The supply is fixed: `other` does not get through it.
        c.resistor("other", "vs", 1e3).expect("r");
        c.resistor("vs", "clk", 1e3).expect("r");
        c.capacitor("clk", "0", 1e-12).expect("c");
        assert_eq!(found(&c, "clk"), []);
        // The input of a switch acts on what it switches, not the other way round.
        c.voltage_switch("clk", "0", "osc", "0", 1.0, 1e9, 1.65, 0.1, false)
            .expect("switch");
        assert_eq!(found(&c, "clk"), [("osc".to_owned(), false)]);
        assert_eq!(found(&c, "osc"), [("osc".to_owned(), true)]);
        // Through a B source, and through the current of a voltage source.
        let first = || Box::new(|v: &[f64]| v[0]);
        c.behavioural_voltage("copy", "0", &["osc"], first(), None)
            .expect("copy");
        assert_eq!(found(&c, "copy"), [("osc".to_owned(), false)]);
        c.behavioural_voltage("own", "0", &[super::super::TIME_CONTROL], first(), None)
            .expect("own");
        assert_eq!(found(&c, "own"), [("own".to_owned(), true)]);
    }
}
