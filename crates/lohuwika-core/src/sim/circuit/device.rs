// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Device records of a [`Circuit`](super::Circuit) and the device-law helpers.
//!
//! Node indices: 0 is ground, node `k` is unknown `k - 1` of the MNA vector. A device
//! record keeps the terminals and parameters the C++ `Circuit::Part` kept; the meaning of
//! each numeric field per kind is documented on [`Device`].

use super::settings::LedCurve;
use super::waveform::Waveform;
use crate::ext::LongDouble;
use std::fmt;
use std::rc::Rc;

/// Conductance across every nonlinear branch (SPICE GMIN).
pub(crate) const GMIN: f64 = 1e-12;
/// Largest node-voltage change per Newton iteration in nonlinear circuits.
pub(crate) const NEWTON_STEP_LIMIT: f64 = 0.3;
/// Conservative variable-step BDF2 growth bound, below 1 + sqrt(2).
pub(crate) const BDF2_MAX_RATIO: f64 = 2.0;
/// Infinity used for "no event" times.
pub(crate) const HUGE: f64 = f64::INFINITY;

/// A behavioural control: a node, the current of a voltage source (by device index), or
/// time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Term {
    /// Potential of node `k` (0 = ground).
    Node(usize),
    /// Branch current of the voltage-like device with this index in the device list.
    Current(usize),
    /// Simulation time.
    Time,
    /// Slot of a state machine, constant during a step (LoHuWiKa#229).
    Slot(usize),
}

/// Kind of device; the variants correspond to the C++ `Circuit::Type` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Resistor.
    R,
    /// Capacitor.
    C,
    /// Inductor (branch unknown).
    L,
    /// Voltage source (branch unknown).
    V,
    /// Current source.
    I,
    /// Diode.
    D,
    /// N-channel MOSFET.
    Nmos,
    /// NPN transistor.
    Npn,
    /// PNP transistor.
    Pnp,
    /// P-channel MOSFET.
    Pmos,
    /// Voltage-controlled switch.
    Sw,
    /// Behavioural gate driver.
    Drv,
    /// Fitted LED strand.
    Led,
    /// Behavioural current source.
    Bi,
    /// Behavioural voltage source (branch unknown).
    Bv,
    /// Nonlinear charge `q(controls)` between two nodes, current `dq/dt` (LoHuWiKa#216).
    Charge,
}

/// Behavioural expression `f(v)` on plain values.
pub type Behaviour = Box<dyn Fn(&[f64]) -> f64>;
/// Exact gradient of a behavioural expression: returns `f(v)` and writes `df/dv_k`.
pub type BehaviourGrad = Box<dyn Fn(&[f64], &mut [f64]) -> f64>;
/// Reference evaluation of a behavioural expression in emulated x87 `long double` (the C++
/// long-double path; used by the gradient checks, not by the solver).
pub type BehaviourRef = Box<dyn Fn(&[LongDouble]) -> LongDouble>;

/// One device of the circuit with its terminals and parameters.
///
/// Field use per kind (`a`, `b`, `c`, `d` are node indices):
///
/// - `R`, `C`, `L`: `a`, `b`; `v` = ohms, farads or henries.
/// - `V`: `a`, `b`; `wave`.
/// - `I`: `a`, `b`; `v` = amperes, or `wave` when `shaped`.
/// - `D`: `a` anode, `b` cathode; `v` = IS, `p` = VT, `r` = breakdown knee (0 none),
///   `s` = breakdown slope (NBV*VT), `t` = BV and `u` = IBV as given, `q` = NBV
///   (`diode_model`).
/// - `Nmos`/`Pmos`: `a` drain, `b` source, `c` gate; `v` = k, `p` = VTO, `q` = lambda,
///   `r` = KF and `s` = AF of the flicker noise (LoHuWiKa#066; no other analysis reads them).
/// - `Npn`/`Pnp`: `a` collector, `b` emitter, `c` base; `v` = IS, `p` = BF, `q` = BR,
///   `s` = VT, `r` = 1/VAF and `t` = 1/VAR (0: no Early effect).
/// - `Sw`: `a`, `b` switch terminals, `c`/`d` control; `v` = Ron, `p` = Roff, `q` = threshold,
///   `r` = hysteresis, `initial` state, `settles` in the operating point.
/// - `Drv`: `a` input, `b` GND, `c` output, `d` VDD; `v` = r_high, `p` = r_low,
///   `q` = threshold, `r` = hysteresis, `s` = delay on, `t` = delay off.
/// - `Led`: `a` anode, `b` cathode; `led`.
/// - `Bi`, `Bv`: `a`, `b`; `terms` (controls), `fn_`, `fg`, `tape`.
/// - `Charge`: `a`, `b`; `terms` (controls), `fn_` = charge in C, `fg` its gradient. The
///   current `dq/dt` flows from `a` through the element to `b`; the transient keeps it in
///   `cap_current`.
#[derive(Default)]
pub(crate) struct Device {
    pub kind: Option<Kind>,
    pub a: usize,
    pub b: usize,
    pub c: usize,
    pub d: usize,
    pub v: f64,
    pub p: f64,
    pub q: f64,
    pub r: f64,
    pub s: f64,
    pub t: f64,
    pub u: f64,
    pub wave: Waveform,
    pub shaped: bool,
    pub initial: bool,
    pub led: LedCurve,
    pub probe: String,
    pub terms: Vec<Term>,
    /// Shared with the smaller circuit of a run (LoHuWiKa#358).
    pub fn_: Option<Rc<Behaviour>>,
    pub fg: Option<Rc<BehaviourGrad>>,
    /// Reference evaluation in emulated `long double`, when the source was built from an
    /// [`Expression`](super::Expression).
    pub fr: Option<BehaviourRef>,
    /// Netlist-export instance index (`None`: top level).
    pub instance: Option<usize>,
    /// Saturation curve of an `L` (LoHuWiKa#109); `None`: linear with `v` henries.
    pub curve: Option<crate::magnetics::InductorCurve>,
    /// Pin driver index of a driven `I` (LoHuWiKa#057); its value follows the run's schedule.
    pub drive: Option<usize>,
    /// The state of an `Sw` follows its control voltage in the operating point
    /// (LoHuWiKa#010); otherwise it keeps `initial` there.
    pub settles: bool,
    /// Controlled source (SPICE E, G): gain from `terms[0]` minus `terms[1]` to the output.
    pub gain: Option<f64>,
    /// `Bv` whose output is its input this many seconds ago (LoHuWiKa#078), with its number
    /// among these sources.
    pub delay: Option<(usize, f64)>,
    /// Small-signal form (LoHuWiKa#065); the transient does not read it.
    pub small: super::ac::SmallSignal,
    /// Formula of a `Bi` or `Bv` from the tape API (LoHuWiKa#192): `fn_` and `fg` evaluate
    /// it, the compiled solver runs it in its own loops with the same bits.
    pub tape: Option<crate::expr::Tape>,
}

impl Device {
    /// Kind of this device (always set by the builders).
    pub(crate) fn kind(&self) -> Kind {
        self.kind.unwrap_or(Kind::R)
    }

    /// The current of this device is a result column.
    pub(crate) fn is_probed(&self) -> bool {
        let branch = matches!(
            self.kind(),
            Kind::Led | Kind::Bi | Kind::V | Kind::Bv | Kind::L
        );
        branch && !self.probe.is_empty()
    }

    /// New device of `kind` between nodes `a` and `b` with the given parameters.
    pub(crate) fn new(kind: Kind, a: usize, b: usize) -> Self {
        Self {
            kind: Some(kind),
            a,
            b,
            ..Self::default()
        }
    }
}

impl fmt::Debug for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Device")
            .field("kind", &self.kind)
            .field("a", &self.a)
            .field("b", &self.b)
            .field("v", &self.v)
            .field("probe", &self.probe)
            .finish()
    }
}

/// A PN junction charge `q(v) = depletion(v) + tt * I(v)` between `a` (anode) and `b`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Junction {
    /// Anode node.
    pub a: usize,
    /// Cathode node.
    pub b: usize,
    /// Zero-bias depletion capacitance CJO.
    pub cj0: f64,
    /// Junction potential VJ.
    pub vj: f64,
    /// Grading coefficient M.
    pub m: f64,
    /// Forward-bias coefficient FC.
    pub fc: f64,
    /// Transit time of the diffusion charge.
    pub tt: f64,
    /// Junction current law IS.
    pub is: f64,
    /// Junction current law VT.
    pub vt: f64,
    /// Breakdown knee (diode only; 0 = none).
    pub knee: f64,
    /// Breakdown slope (diode only).
    pub slope: f64,
    /// Owning device index.
    pub part: usize,
    /// Export prefix: "" (diode), "be", "bc".
    pub role: &'static str,
}

/// Stable approximate N-channel drain-to-source current.
pub(crate) fn mos_id(vd: f64, vg: f64, vs: f64, k: f64, threshold: f64, lambda: f64) -> f64 {
    let vgs = vg - vs;
    let vds = vd - vs;
    if vds < 0.0 {
        return -mos_id(vs, vg, vd, k, threshold, lambda);
    }
    if vgs <= threshold {
        return 0.0;
    }
    let ov = vgs - threshold;
    let current = if vds < ov {
        k * (ov * vds - 0.5 * vds * vds)
    } else {
        0.5 * k * ov * ov
    };
    current * (1.0 + lambda * vds)
}

/// P-channel drain-to-source current as the voltage-mirrored N-channel law.
pub(crate) fn pmos_id(vd: f64, vg: f64, vs: f64, k: f64, threshold: f64, lambda: f64) -> f64 {
    -mos_id(-vd, -vg, -vs, k, -threshold, lambda)
}

/// Current into the collector, or with `base` into the base, of a bipolar transistor
/// (Ebers-Moll transport model); `v` = collector, base, emitter potentials. The PNP is the
/// mirror: junction voltages and terminal currents change sign.
#[inline]
pub(crate) fn bjt_terminal(d: &Device, v: &[f64], base: bool) -> f64 {
    let sgn = if d.kind() == Kind::Npn { 1.0 } else { -1.0 };
    let vbe = sgn * (v[1] - v[2]);
    let vbc = sgn * (v[1] - v[0]);
    let icc = d.v * (limited_exp(vbe / d.s) - 1.0);
    let iec = d.v * (limited_exp(vbc / d.s) - 1.0);
    sgn * if base {
        icc / d.p + iec / d.q
    } else if d.r != 0.0 || d.t != 0.0 {
        // Early effect (SPICE Gummel-Poon with IKF = IKR = infinity).
        (icc - iec) * (1.0 - vbc * d.r - vbe * d.t) - iec / d.q
    } else {
        icc - iec * (1.0 + 1.0 / d.q)
    }
}

/// Numerically stable `ln(1 + exp(x))`.
pub(crate) fn softplus(x: f64) -> f64 {
    if x > 30.0 {
        x + lohuwika_math::ln_1p(lohuwika_math::exp(-x))
    } else {
        lohuwika_math::ln_1p(lohuwika_math::exp(x))
    }
}

/// Numerically stable logistic function `1 / (1 + exp(-x))`.
pub(crate) fn logistic(x: f64) -> f64 {
    if x >= 0.0 {
        1.0 / (1.0 + lohuwika_math::exp(-x))
    } else {
        let e = lohuwika_math::exp(x);
        e / (1.0 + e)
    }
}

/// Exponent above which [`limited_exp`] goes on as a straight line.
pub(crate) const EXP_TOP: f64 = 100.0;

/// Overflow-safe exponential: linear continuation above 100 keeps value and slope.
pub(crate) fn limited_exp(a: f64) -> f64 {
    const TOP: f64 = EXP_TOP;
    if a > TOP {
        lohuwika_math::exp(TOP) * (1.0 + a - TOP)
    } else {
        lohuwika_math::exp(a.max(-50.0))
    }
}

/// [`limited_exp`] of `a` and its slope, with one exponential in the usual range.
pub(crate) fn limited_exp_slope(a: f64) -> (f64, f64) {
    if (-50.0..=100.0).contains(&a) {
        let e = lohuwika_math::exp(a);
        (e, e)
    } else {
        (limited_exp(a), lohuwika_math::exp(a.clamp(-50.0, 100.0)))
    }
}

/// Junction charge `q(v)` and capacitance `dq/dv` (SPICE dioload/bjtload).
///
/// Depletion charge with the SPICE forward linearisation above `fc * vj`, plus the diffusion
/// charge `tt * I(v)` with the junction current law (reverse breakdown below `-knee`).
/// Returns `(q, cap)`.
pub(crate) fn junction_charge(j: &Junction, v: f64) -> (f64, f64) {
    let mut q = 0.0;
    let mut cap = 0.0;
    if j.cj0 > 0.0 {
        let fcv = j.fc * j.vj;
        if v < fcv {
            let arg = 1.0 - v / j.vj;
            let sarg = lohuwika_math::exp(-j.m * lohuwika_math::ln(arg));
            q = j.vj * j.cj0 * (1.0 - arg * sarg) / (1.0 - j.m);
            cap = j.cj0 * sarg;
        } else {
            let f1 = j.vj * (1.0 - lohuwika_math::powf(1.0 - j.fc, 1.0 - j.m)) / (1.0 - j.m);
            let f2 = lohuwika_math::powf(1.0 - j.fc, 1.0 + j.m);
            let f3 = 1.0 - j.fc * (1.0 + j.m);
            let czof2 = j.cj0 / f2;
            q = j.cj0 * f1 + czof2 * (f3 * (v - fcv) + j.m / (2.0 * j.vj) * (v * v - fcv * fcv));
            cap = czof2 * (f3 + j.m * v / j.vj);
        }
    }
    if j.tt > 0.0 {
        let (e, slope) = limited_exp_slope(v / j.vt);
        let mut current = j.is * (e - 1.0);
        let mut g = j.is * slope / j.vt;
        if j.knee > 0.0 && v < -j.knee {
            let ar = -(v + j.knee) / j.slope;
            current = -j.is * limited_exp(ar);
            g = j.is * lohuwika_math::exp(ar.clamp(-50.0, 100.0)) / j.slope;
        }
        q += j.tt * current;
        cap += j.tt * g;
    }
    (q, cap)
}

/// Validate the depletion and transit parameters of one junction charge.
pub(crate) fn valid_charge(cj0: f64, vj: f64, m: f64, fc: f64, tt: f64) -> bool {
    cj0 >= 0.0
        && cj0.is_finite()
        && vj > 0.0
        && vj.is_finite()
        && (0.0..1.0).contains(&m)
        && (0.0..1.0).contains(&fc)
        && tt >= 0.0
        && tt.is_finite()
}

/// Ground test of a net name: `0` or `GND` (any case).
pub(crate) fn is_ground(name: &str) -> bool {
    name == "0" || name.eq_ignore_ascii_case("GND")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LoHuWiKa#263: the shared exponential gives the same bits as two of them.
    #[test]
    fn limited_exp_slope_keeps_the_bits() {
        let edges = [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.0,
            -50.0,
            100.0,
        ];
        let around = [-50.0, 100.0f64].map(|v| [v * (1.0 - 1e-15), v * (1.0 + 1e-15)]);
        let grid = (-600..1200).map(|k| f64::from(k) * 0.1);
        for a in grid.chain(edges).chain(around.concat()) {
            let (value, slope) = limited_exp_slope(a);
            assert_eq!(value.to_bits(), limited_exp(a).to_bits(), "{a}");
            let want = lohuwika_math::exp(a.clamp(-50.0, 100.0));
            assert_eq!(slope.to_bits(), want.to_bits(), "{a}");
        }
    }
}
