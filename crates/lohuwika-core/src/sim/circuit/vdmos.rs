// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Power MOSFET (VDMOS) laws: channel current and gate-drain charge (LoHuWiKa#221).
//!
//! Parameters and results as the VDMOS model of ngspice; equations and what was compared:
//! `docs/api/vdmos.md`. Series resistances, body diode and `cgs` are ordinary devices.

use super::device::{logistic, softplus, GMIN};
use super::{Behaviour, BehaviourGrad, Circuit};
use crate::error::{invalid, Result};
use std::f64::consts::{FRAC_PI_2, LN_2};

/// Channel of a VDMOS, see [`Circuit::vdmos_channel`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VdmosChannel {
    /// P-channel: all voltages and the current change sign.
    pub pmos: bool,
    /// Transconductance in A/V^2.
    pub kp: f64,
    /// Threshold voltage in V, negative for a usual P-channel.
    pub vto: f64,
    /// Channel length modulation in 1/V.
    pub lambda: f64,
    /// Mobility reduction by the gate voltage in 1/V.
    pub theta: f64,
    /// Slope of the weak inversion in V.
    pub ksubthres: f64,
    /// Shift of the weak inversion in V.
    pub subshift: f64,
    /// Factor on the drain-source voltage in the linear range.
    pub mtriode: f64,
}

/// Gate-drain capacitance of a VDMOS, see [`Circuit::vdmos_gate_drain`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VdmosGateDrain {
    /// P-channel: voltage and charge change sign.
    pub pmos: bool,
    /// Capacitance far below 0 V gate-drain in F.
    pub cgdmin: f64,
    /// Capacitance far above 0 V gate-drain in F.
    pub cgdmax: f64,
    /// Steepness of the change in 1/V.
    pub a: f64,
}

/// Value and slopes over `u` (drain-source) and `w` (gate voltage above the threshold) of the
/// channel current without `1 + lambda vds`; `u >= 0`.
fn channel(m: &VdmosChannel, u: f64, w: f64) -> (f64, f64, f64) {
    let x = (w - m.subshift) / m.ksubthres;
    let (ov, dov) = (m.ksubthres * softplus(x), logistic(x));
    let u = u * m.mtriode;
    let (k, du, dov_k) = if ov <= u {
        (0.5 * ov * ov, 0.0, ov)
    } else {
        (u * (ov - 0.5 * u), (ov - u) * m.mtriode, u)
    };
    let mobility = 1.0 + m.theta * w.max(0.0);
    let beta = m.kp / mobility;
    let less = if w > 0.0 { m.theta / mobility } else { 0.0 };
    (beta * k, beta * du, beta * (dov_k * dov - k * less))
}

/// Drain current and its slopes over the voltages `v` of drain, gate and source.
fn current(m: &VdmosChannel, v: &[f64]) -> (f64, [f64; 3]) {
    let sign = if m.pmos { -1.0 } else { 1.0 };
    let (vds, vgs) = (sign * (v[0] - v[2]), sign * (v[1] - v[2]));
    let vto = sign * m.vto;
    // ngspice takes the signed vds here, also in reverse. Below 0 it would turn the current round.
    let longer = 1.0 + m.lambda * vds;
    let (longer, slope) = if longer > 0.0 {
        (longer, m.lambda)
    } else {
        (0.0, 0.0)
    };
    // The slopes are over the potentials; the two signs of a P-channel cancel in them.
    let (i, drain, gate) = if vds >= 0.0 {
        let (i, du, dw) = channel(m, vds, vgs - vto);
        (i * longer, du * longer + i * slope, dw * longer)
    } else {
        // Drain and source change places.
        let (i, du, dw) = channel(m, -vds, vgs - vds - vto);
        (-i * longer, (du + dw) * longer - i * slope, -dw * longer)
    };
    (sign * i, [drain, gate, -(drain + gate)])
}

/// `ln(cosh(x))` without overflow.
fn ln_cosh(x: f64) -> f64 {
    let x = x.abs();
    x + lohuwika_math::ln_1p(lohuwika_math::exp(-2.0 * x)) - LN_2
}

/// Charge and capacitance at the gate-drain voltage `v` of an N-channel.
fn gate_drain(m: &VdmosGateDrain, v: f64) -> (f64, f64) {
    let s = (m.cgdmax - m.cgdmin) / (1.0 + FRAC_PI_2);
    let y = m.cgdmax - s;
    let x = m.a * v;
    if m.a == 0.0 {
        (y * v, y)
    } else if v > 0.0 {
        (y * v + s * ln_cosh(x) / m.a, y + s * lohuwika_math::tanh(x))
    } else {
        let angle = lohuwika_math::atan(x);
        let q = y * v + s * (v * angle - 0.5 * lohuwika_math::ln_1p(x * x) / m.a);
        (q, y + s * angle)
    }
}

fn not_negative(x: f64) -> bool {
    x >= 0.0 && x.is_finite()
}

fn above_zero(x: f64) -> bool {
    x > 0.0 && x.is_finite()
}

impl Circuit {
    /// Channel of a VDMOS: the current from `drain` to `source`, with weak inversion, in both
    /// directions. The body diode is a [`diode_model`](Self::diode_model) beside it. The channel
    /// itself has no conductance `GMIN`: the diode has it, as in ngspice.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, OpOutcome, VdmosChannel, Waveform};
    /// let mut c = Circuit::new();
    /// let dc = |high| Waveform { high, ..Waveform::default() };
    /// c.voltage("d", "0", dc(10.0), "id").unwrap();
    /// c.voltage("g", "0", dc(5.0), "").unwrap();
    /// let m = VdmosChannel {
    ///     pmos: false, kp: 2.0, vto: 3.0, lambda: 0.0, theta: 0.0,
    ///     ksubthres: 0.1, subshift: 0.0, mtriode: 1.0,
    /// };
    /// c.vdmos_channel("d", "g", "0", &m).unwrap();
    /// let OpOutcome::Converged(op) = c.operating_point(&Default::default()).unwrap() else { panic!() };
    /// // kp / 2 (vgs - vto)^2 = 4 A into the drain.
    /// assert!((op.currents[0].1 + 4.0).abs() < 1e-6);
    /// ```
    ///
    /// # Errors
    /// `kp`, `ksubthres` or `mtriode` not positive, `lambda` or `theta` negative, or a value that
    /// is not finite.
    pub fn vdmos_channel(
        &mut self,
        drain: &str,
        gate: &str,
        source: &str,
        m: &VdmosChannel,
    ) -> Result<()> {
        let ok = above_zero(m.kp)
            && above_zero(m.ksubthres)
            && above_zero(m.mtriode)
            && not_negative(m.lambda)
            && not_negative(m.theta)
            && m.vto.is_finite()
            && m.subshift.is_finite();
        if !ok {
            return invalid("invalid VDMOS channel parameters");
        }
        let m = *m;
        // The solver puts GMIN across every behavioural source. It is taken off again here.
        let f: Behaviour = Box::new(move |v| current(&m, v).0 - GMIN * (v[0] - v[2]));
        let g: BehaviourGrad = Box::new(move |v, slopes| {
            let (i, s) = current(&m, v);
            slopes.copy_from_slice(&[s[0] - GMIN, s[1], s[2] + GMIN]);
            i - GMIN * (v[0] - v[2])
        });
        self.behavioural_current_grad(drain, source, &[drain, gate, source], f, Some(g), "")
    }

    /// Gate-drain (Miller) capacitance of a VDMOS as a charge between `gate` and `drain`: from
    /// `cgdmin` at a high drain voltage to `cgdmax` with the gate above the drain.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, VdmosGateDrain};
    /// let m = VdmosGateDrain { pmos: false, cgdmin: 20e-12, cgdmax: 2e-9, a: 1.0 };
    /// let mut c = Circuit::new();
    /// assert!(c.vdmos_gate_drain("g", "d", &m).is_ok());
    /// assert!(c.vdmos_gate_drain("g", "d", &VdmosGateDrain { cgdmin: 3e-9, ..m }).is_err());
    /// ```
    ///
    /// # Errors
    /// `cgdmin > cgdmax`, or a value that is negative or not finite.
    pub fn vdmos_gate_drain(&mut self, gate: &str, drain: &str, m: &VdmosGateDrain) -> Result<()> {
        let ok = not_negative(m.cgdmin)
            && not_negative(m.cgdmax)
            && not_negative(m.a)
            && m.cgdmin <= m.cgdmax;
        if !ok {
            return invalid("invalid VDMOS gate-drain parameters");
        }
        let m = *m;
        let sign = if m.pmos { -1.0 } else { 1.0 };
        let q: Behaviour = Box::new(move |v| sign * gate_drain(&m, sign * (v[0] - v[1])).0);
        let g: BehaviourGrad = Box::new(move |v, slopes| {
            let (q, c) = gate_drain(&m, sign * (v[0] - v[1]));
            slopes.copy_from_slice(&[c, -c]);
            sign * q
        });
        self.charge(gate, drain, &[gate, drain], q, Some(g))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: VdmosChannel = VdmosChannel {
        pmos: false,
        kp: 2.0,
        vto: 3.0,
        lambda: 0.02,
        theta: 0.05,
        ksubthres: 0.1,
        subshift: 0.1,
        mtriode: 0.7,
    };
    const CGD: VdmosGateDrain = VdmosGateDrain {
        pmos: false,
        cgdmin: 20e-12,
        cgdmax: 2e-9,
        a: 0.7,
    };

    /// Points in weak and strong inversion, linear range, saturation and reverse.
    fn points() -> Vec<[f64; 3]> {
        let mut out = Vec::new();
        for vd in [-2.0, -0.3, 0.2, 1.1, 9.0] {
            for vg in [2.2, 2.95, 3.3, 6.0] {
                out.push([vd + 0.4, vg + 0.4, 0.4]);
            }
        }
        out
    }

    #[test]
    fn slopes_are_the_derivatives() {
        const H: f64 = 1e-6;
        for m in [N, VdmosChannel { lambda: 0.0, ..N }] {
            for v in points() {
                let (_, slopes) = current(&m, &v);
                for k in 0..3 {
                    let at = |h: f64| {
                        let mut v = v;
                        v[k] += h;
                        current(&m, &v).0
                    };
                    let want = (at(H) - at(-H)) / (2.0 * H);
                    let limit = 1e-6 * want.abs().max(1e-3);
                    assert!(
                        (slopes[k] - want).abs() < limit,
                        "{v:?} {k}: {slopes:?} {want}"
                    );
                }
            }
        }
        for v in [-30.0, -1.0, -1e-3, 1e-3, 1.0, 30.0] {
            let want = (gate_drain(&CGD, v + H).0 - gate_drain(&CGD, v - H).0) / (2.0 * H);
            let got = gate_drain(&CGD, v).1;
            assert!((got - want).abs() < 1e-6 * got, "{v}: {got} {want}");
        }
    }

    #[test]
    fn p_channel_is_the_mirror() {
        let p = VdmosChannel {
            pmos: true,
            vto: -3.0,
            ..N
        };
        for v in points() {
            let (n, ns) = current(&N, &v);
            let (i, s) = current(&p, &v.map(|x| -x));
            assert_eq!((i, s), (-n, ns));
        }
        // Not with the threshold of an N-channel.
        let v = [5.0, 5.0, 0.0];
        let (i, _) = current(&VdmosChannel { vto: 3.0, ..p }, &v.map(|x| -x));
        assert_ne!(i, -current(&N, &v).0);
    }

    #[test]
    fn gate_drain_capacitance_has_its_limits() {
        assert!((gate_drain(&CGD, 1e4).1 - CGD.cgdmax).abs() < 1e-14);
        assert!((gate_drain(&CGD, -1e6).1 - CGD.cgdmin).abs() < 1e-14);
        assert_eq!(gate_drain(&CGD, 0.0).0, 0.0);
        // Large voltages do not overflow.
        assert!(gate_drain(&CGD, 1e6).0.is_finite());
        // Without a steepness the capacitance is the one at 0 V.
        let flat = VdmosGateDrain { a: 0.0, ..CGD };
        assert_eq!(gate_drain(&flat, 5.0).1, gate_drain(&CGD, 0.0).1);
    }

    #[test]
    fn wrong_parameters_are_refused() {
        let mut c = Circuit::new();
        let wrong = [
            VdmosChannel { kp: 0.0, ..N },
            VdmosChannel { kp: f64::NAN, ..N },
            VdmosChannel {
                ksubthres: 0.0,
                ..N
            },
            VdmosChannel { mtriode: -1.0, ..N },
            VdmosChannel { lambda: -0.1, ..N },
            VdmosChannel { theta: -0.1, ..N },
            VdmosChannel {
                vto: f64::INFINITY,
                ..N
            },
        ];
        for m in wrong {
            let e = c.vdmos_channel("d", "g", "s", &m).expect_err("refused");
            assert_eq!(e.message(), "invalid VDMOS channel parameters", "{m:?}");
        }
        let wrong = [
            VdmosGateDrain {
                cgdmin: 3e-9,
                ..CGD
            },
            VdmosGateDrain {
                cgdmin: -1e-12,
                ..CGD
            },
            VdmosGateDrain { a: -1.0, ..CGD },
            VdmosGateDrain {
                cgdmax: f64::NAN,
                ..CGD
            },
        ];
        for m in wrong {
            let e = c.vdmos_gate_drain("g", "d", &m).expect_err("refused");
            assert_eq!(e.message(), "invalid VDMOS gate-drain parameters", "{m:?}");
        }
        assert_eq!(c.devices(), 0);
        c.vdmos_channel("d", "g", "s", &N).expect("valid");
        c.vdmos_gate_drain("g", "d", &CGD).expect("valid");
        assert_eq!(c.devices(), 2);
    }
}
