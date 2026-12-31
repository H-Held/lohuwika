// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Loop gain with the double injection of R. D. Middlebrook (LoHuWiKa#239): a voltage source
//! inside the loop injects a voltage, then a current, and the loop stays closed. Method and
//! limits: `docs/api/loop-gain.md`.

use lohuwika_math::complex::Complex;

use super::ac::{AcError, Linear, System};
use crate::error::invalid;

/// A loop gain below this part of the terms it is the difference of is only their rounding.
const CANCELLED: f64 = 1e-14;

/// Points per decade at least, between which the phase is followed (LoHuWiKa#327).
const PER_DECADE: f64 = 10.0;

/// Between two points the phase turns by at most this many degrees; else a point between them is
/// calculated, up to [`HALVINGS`] times. More would take long where a delay turns the phase many
/// times between two points.
const LARGEST_TURN: f64 = 90.0;
const HALVINGS: usize = 8;

/// Margin of a loop at the frequency where it applies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Margin {
    /// Frequency of the crossing in Hz.
    pub hz: f64,
    /// Phase margin in degrees, or gain margin in dB.
    pub value: f64,
    /// Number of crossings in the frequency range; the margin is that of one of them.
    pub crossings: usize,
}

/// Margins of a loop, from [`Linear::loop_gain`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LoopMargins {
    /// `180 - |phase|` degrees where the loop gain crosses 0 dB, the smallest one; `None`
    /// without a crossing.
    pub phase: Option<Margin>,
    /// `-gain` in dB where the phase crosses 180 degrees or an odd multiple, the one closest to
    /// 0; `None` without a crossing.
    pub gain: Option<Margin>,
    /// The signal seems to run through the probe against its direction: the result is not the
    /// loop gain.
    pub reversed: bool,
}

/// Loop gain at one frequency.
struct Gain {
    forward: Complex,
    /// With the nodes of the probe exchanged.
    backward: Complex,
    /// The way around the loop conducts more against the direction of the probe.
    against: bool,
}

/// The two injections at the probe.
struct Probe<'a> {
    system: System<'a>,
    /// Unknowns: voltages of the first node (end of the loop) and of the second one (its start),
    /// current through the probe.
    at: [usize; 3],
    x: Vec<Complex>,
}

impl Probe<'_> {
    /// Response to a value in the row `row`.
    fn inject(&mut self, row: usize) -> Result<[Complex; 3], AcError> {
        self.x.fill(Complex::ZERO);
        self.x[row] = Complex::ONE;
        self.system.solve(&mut self.x)?;
        Ok(self.at.map(|k| self.x[k]))
    }

    fn gain(&mut self, hz: f64) -> Result<Gain, AcError> {
        self.system.factor(hz)?;
        let [_, start, branch] = self.at;
        // Voltage: `end - start = 1`, the same current on both sides.
        let [v_end, v_start, i] = self.inject(branch)?;
        // Current into the start node: one voltage, two currents into the circuit.
        let [_, v, through] = self.inject(start)?;
        let (i_end, i_start) = (-through, Complex::ONE + through);
        // T = (Tv Ti - 1) / (Tv + Ti + 2) with Tv = -v_end / v_start and Ti = i_end / i_start,
        // without the quotients: an input without current has i_start = 0.
        let (a, b) = (v_end * i_end, v_start * i_start);
        let (p, q) = (v_start * i_end, v_end * i_start);
        let mut sum = -(a + b);
        if sum.size() < CANCELLED * (a.size() + b.size()) {
            sum = Complex::ZERO;
        }
        let forward = sum / (p - q + b * 2.0);
        let backward = sum / (q - p + a * 2.0);
        if !forward.is_finite() {
            return Err(AcError::Singular { hz });
        }
        // Transfer admittances of the way around the loop, times a common factor.
        let common = -(i * v);
        let onward = common - i_end * v_end;
        let against = common + i_start * v_start;
        Ok(Gain {
            forward,
            backward,
            against: against.abs() > onward.abs(),
        })
    }
}

/// `angle` plus full turns, close to `near`.
fn unwrap(angle: f64, near: f64) -> f64 {
    angle - 360.0 * ((angle - near) / 360.0).round()
}

/// One point of the curve; the phase has no jumps.
#[derive(Debug, Clone, Copy)]
struct Point {
    hz: f64,
    db: f64,
    phase: f64,
}

/// Interval with a crossing, and the margin there from a straight line.
#[derive(Debug, Clone, Copy)]
struct Crossing {
    from: Point,
    to: Point,
    value: f64,
    crossings: usize,
}

/// Half turn that `phase` belongs to: it changes at the odd multiples of 180 degrees.
fn turn(phase: f64) -> f64 {
    ((phase + 180.0) / 360.0).floor()
}

/// Finds the crossings while the curve is calculated.
#[derive(Debug, Default)]
struct Curve {
    last: Option<Point>,
    points: usize,
    phase: Option<Crossing>,
    gain: Option<Crossing>,
}

/// Full turn that belongs to the first point. The angle alone does not tell a lead from a lag
/// beyond 90 degrees, the slope does: a curve that rises with the frequency leads.
fn first_turn(first: Point, second: Point) -> f64 {
    let decades = lohuwika_math::ln(second.hz / first.hz) / std::f64::consts::LN_10;
    let rises = second.db - first.db > 10.0 * decades;
    if first.phase > 90.0 && !rises {
        -360.0
    } else if first.phase < -90.0 && rises {
        360.0
    } else {
        0.0
    }
}

impl Curve {
    /// Go on to the `gain` at `hz`, with more points on the way where the phase is not certain.
    fn follow(&mut self, probe: &mut Probe<'_>, hz: f64, gain: Complex) {
        if let Some(from) = self.last.filter(|p| p.hz > 0.0 && hz > p.hz) {
            let e = lohuwika_math::ln(hz / from.hz);
            // A little less, so that the 10 points per decade of `.ac` need no more.
            let steps = (PER_DECADE * e / std::f64::consts::LN_10 - 1e-6).ceil();
            let mut k = 1.0;
            while k < steps {
                let between = from.hz * lohuwika_math::exp(e * k / steps);
                // Without a solution there: only the points of `.ac` have to have one.
                if let Ok(gain) = probe.gain(between) {
                    self.turn_to(probe, between, gain.forward, HALVINGS);
                }
                k += 1.0;
            }
        }
        self.turn_to(probe, hz, gain, HALVINGS);
    }

    /// Add a point, before it others while the phase turns too far.
    fn turn_to(&mut self, probe: &mut Probe<'_>, hz: f64, gain: Complex, halvings: usize) {
        for left in (0..halvings).rev() {
            let Some(from) = self.last.filter(|_| gain.db().is_finite()) else {
                break;
            };
            let turned = unwrap(gain.degrees(), from.phase) - from.phase;
            let middle = from.hz * (hz / from.hz).sqrt();
            if turned.abs() <= LARGEST_TURN || !(middle > from.hz && middle < hz) {
                break;
            }
            let Ok(between) = probe.gain(middle) else {
                break;
            };
            self.turn_to(probe, middle, between.forward, left);
        }
        self.add(hz, gain);
    }

    fn add(&mut self, hz: f64, gain: Complex) {
        let (db, angle) = (gain.db(), gain.degrees());
        if !db.is_finite() {
            // No signal: neither a gain nor a phase.
            return;
        }
        self.points += 1;
        let Some(mut from) = self.last else {
            self.last = Some(Point {
                hz,
                db,
                phase: angle,
            });
            return;
        };
        let phase = unwrap(angle, from.phase);
        let mut to = Point { hz, db, phase };
        if self.points == 2 {
            let turn = first_turn(from, to);
            from.phase += turn;
            to.phase += turn;
        }
        self.last = Some(to);
        let between = |a: f64, b: f64, part: f64| a + (b - a) * part;
        if (from.db > 0.0) != (to.db > 0.0) {
            let phase = between(from.phase, to.phase, from.db / (from.db - to.db));
            let value = 180.0 - phase.abs();
            keep(&mut self.phase, [from, to], value, |new, old| new < old);
        }
        let (a, b) = (turn(from.phase), turn(to.phase));
        if a != b {
            let target = 360.0 * a.max(b) - 180.0;
            let part = (target - from.phase) / (to.phase - from.phase);
            let value = -between(from.db, to.db, part);
            keep(&mut self.gain, [from, to], value, |new, old| {
                new.abs() < old.abs()
            });
        }
    }
}

/// Count a crossing, and keep it when it is `worse` than the one before.
fn keep(
    place: &mut Option<Crossing>,
    [from, to]: [Point; 2],
    value: f64,
    worse: fn(f64, f64) -> bool,
) {
    let crossings = place.map_or(0, |c| c.crossings) + 1;
    match place {
        Some(old) if !worse(value, old.value) => old.crossings = crossings,
        _ => {
            *place = Some(Crossing {
                from,
                to,
                value,
                crossings,
            });
        }
    }
}

/// Halve the interval of `c` until the crossing is exact; `below` tells which points belong to
/// the first end.
fn refine(
    c: &Crossing,
    probe: &mut Probe<'_>,
    below: impl Fn(&Point) -> bool,
) -> Result<Point, AcError> {
    let (mut from, mut to) = (c.from, c.to);
    let side = below(&from);
    loop {
        let hz = from.hz * (to.hz / from.hz).sqrt();
        if to.hz / from.hz - 1.0 < 1e-12 || hz <= from.hz || hz >= to.hz {
            return Ok(to);
        }
        let gain = probe.gain(hz)?.forward;
        let phase = unwrap(gain.degrees(), 0.5 * (from.phase + to.phase));
        let db = gain.db();
        let middle = Point { hz, db, phase };
        if below(&middle) == side {
            from = middle;
        } else {
            to = middle;
        }
    }
}

impl Linear<'_> {
    /// Loop gain `T` at the voltage source `probe` inside the loop, for each of `frequencies` in
    /// Hz, rising; `row` takes the frequency and `T`. `T` is positive for a negative feedback:
    /// the closed loop has the factor `1 / (1 + T)`. The signal runs from the first node of the
    /// probe to the second one. All other sources are 0.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform};
    /// let mut c = Circuit::new();
    /// // Amplifier with gain -10 and 1 kOhm at the output, back to its input `x`.
    /// c.voltage("y", "x", Waveform::default(), "").unwrap();
    /// let probe = c.devices() - 1;
    /// c.behavioural_voltage("o", "0", &["x"], Box::new(|v| -10.0 * v[0]), None).unwrap();
    /// c.resistor("o", "y", 1e3).unwrap();
    /// c.resistor("x", "0", 1e3).unwrap();
    /// let linear = c.small_signal(&Settings::default()).unwrap();
    /// let mut gain = Vec::new();
    /// let margins = linear.loop_gain(probe, &[1.0, 2.0], &mut |_, t| gain.push(t.re)).unwrap();
    /// // 10, halved by the two resistors.
    /// assert!((gain[0] - 5.0).abs() < 1e-6);
    /// assert_eq!((margins.phase, margins.gain), (None, None));
    /// ```
    ///
    /// # Errors
    /// [`AcError::Singular`] at the first frequency without a solution; the rows before it are
    /// given out. [`AcError::Other`]: `loop gain: device <k> is no voltage source between two
    /// nets`.
    pub fn loop_gain(
        &self,
        probe: usize,
        frequencies: &[f64],
        row: &mut dyn FnMut(f64, Complex),
    ) -> Result<LoopMargins, AcError> {
        let Some(at) = self.floating_source(probe) else {
            return Ok(invalid(format!(
                "loop gain: device {probe} is no voltage source between two nets"
            ))?);
        };
        let mut probe = Probe {
            system: System::new(self)?,
            at,
            x: vec![Complex::ZERO; self.unknowns()],
        };
        let mut curve = Curve::default();
        let mut reversed = None;
        for &hz in frequencies {
            let gain = probe.gain(hz)?;
            row(hz, gain.forward);
            curve.follow(&mut probe, hz, gain.forward);
            if reversed.is_none() && gain.forward.abs().max(gain.backward.abs()) > 1.0 {
                reversed = Some(gain.against);
            }
        }
        let mut margins = LoopMargins {
            reversed: reversed == Some(true),
            ..LoopMargins::default()
        };
        if let Some(c) = &curve.phase {
            let at = refine(c, &mut probe, |p| p.db > 0.0)?;
            margins.phase = Some(Margin {
                hz: at.hz,
                value: 180.0 - at.phase.abs(),
                crossings: c.crossings,
            });
        }
        if let Some(c) = &curve.gain {
            let target = turn(c.from.phase).max(turn(c.to.phase));
            let at = refine(c, &mut probe, |p| turn(p.phase) < target)?;
            margins.gain = Some(Margin {
                hz: at.hz,
                value: -at.db,
                crossings: c.crossings,
            });
        }
        Ok(margins)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::circuit::{Circuit, Settings, Waveform};

    /// Amplifier with gain -10 between `x` and `y`; the last device is its load.
    fn amplifier() -> Circuit {
        let mut c = Circuit::new();
        c.voltage("y", "x", Waveform::default(), "").expect("probe");
        c.behavioural_current("y", "0", &["x"], Box::new(|v| 1e-2 * v[0]), "")
            .expect("amplifier");
        c.resistor("y", "0", 1e3).expect("load");
        c
    }

    fn rows(c: &Circuit, probe: usize) -> (Vec<Complex>, Result<LoopMargins, AcError>) {
        let linear = c.small_signal(&Settings::default()).expect("bias");
        let mut rows = Vec::new();
        let result = linear.loop_gain(probe, &[50.0, 100.0], &mut |_, t| rows.push(t));
        (rows, result)
    }

    #[test]
    fn only_a_voltage_source_between_two_nets_is_a_probe() {
        let mut c = amplifier();
        let (t, margins) = rows(&c, 0);
        assert!(t.iter().all(|t| (t.re - 10.0).abs() < 1e-6 && t.im == 0.0));
        assert_eq!(margins, Ok(LoopMargins::default()));
        c.voltage("s", "0", Waveform::default(), "")
            .expect("source");
        for k in [1, 2, 3, 4] {
            let (t, e) = rows(&c, k);
            let e = e.expect_err("no probe").to_string();
            let want = format!("loop gain: device {k} is no voltage source between two nets");
            assert_eq!((t.len(), e), (0, want));
        }
    }

    #[test]
    fn a_frequency_without_a_solution_ends_the_rows() {
        let mut c = amplifier();
        // The closed loop has 1 mS + 10 mS + GMIN: nothing is left of it at 100 Hz.
        c.resistor("x", "0", 1e3).expect("load");
        let y = |hz: f64| Complex::from(if hz > 99.0 { -1.1e-2 - 1e-12 } else { 1e-3 });
        c.small_signal_admittance(Box::new(y)).expect("last device");
        let (t, e) = rows(&c, 0);
        assert_eq!((t.len(), e), (1, Err(AcError::Singular { hz: 100.0 })));
    }

    #[test]
    fn a_phase_is_unwrapped_to_the_neighbour() {
        assert_eq!(unwrap(-170.0, 170.0), 190.0);
        assert_eq!(unwrap(170.0, -170.0), -190.0);
        assert_eq!(unwrap(10.0, 725.0), 730.0);
        // Turns count from -180 degrees.
        assert_eq!(
            (turn(-180.1), turn(-180.0), turn(179.9), turn(180.0)),
            (-1.0, 0.0, 0.0, 1.0)
        );
    }

    #[test]
    fn the_first_phase_moves_by_a_turn_only_against_the_slope() {
        let p = |hz, db, phase| Point { hz, db, phase };
        // One decade: up to 10 dB do not count as rising.
        let at = |phase, rise| first_turn(p(1.0, 0.0, phase), p(10.0, rise, phase));
        assert_eq!(at(170.0, -20.0), -360.0);
        assert_eq!(at(170.0, 20.0), 0.0);
        assert_eq!(at(-170.0, 20.0), 360.0);
        assert_eq!(at(-170.0, -20.0), 0.0);
        assert_eq!(at(90.0, -20.0), 0.0);
        // Both sides of the limit of 10 dB per decade, over one and over two decades.
        assert_eq!((at(-170.0, 9.9), at(-170.0, 10.1)), (0.0, 360.0));
        let two = |rise| first_turn(p(1.0, 0.0, -170.0), p(100.0, rise, -170.0));
        assert_eq!((two(19.9), two(20.1)), (0.0, 360.0));
    }

    #[test]
    fn the_worst_crossing_is_kept_and_all_are_counted() {
        let p = Point {
            hz: 1.0,
            db: 0.0,
            phase: 0.0,
        };
        let mut place = None;
        for value in [60.0, 30.0, 45.0] {
            keep(&mut place, [p, p], value, |new, old| new < old);
        }
        let got = place.map(|c| (c.value, c.crossings));
        assert_eq!(got, Some((30.0, 3)));
    }

    #[test]
    fn a_gain_without_signal_adds_no_point() {
        let mut curve = Curve::default();
        curve.add(1.0, Complex::ZERO);
        assert_eq!(curve.points, 0);
        assert!(curve.last.is_none());
        curve.add(2.0, Complex::ONE);
        assert_eq!(curve.points, 1);
        assert_eq!(curve.last.map(|p| (p.hz, p.db)), Some((2.0, 0.0)));
    }
}
