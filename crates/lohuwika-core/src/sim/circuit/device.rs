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

    #[test]
    fn a_mosfet_follows_the_square_law_in_every_region() {
        // k = 2, VTO = 1, no lambda: off, triode k (ov vds - vds^2 / 2), saturation k ov^2 / 2.
        for (vd, vg, want) in [
            (5.0, 1.0, 0.0),
            (1.0, 3.0, 3.0),
            (2.5, 3.0, 4.0),
            (5.0, 3.0, 4.0),
        ] {
            assert_eq!(mos_id(vd, vg, 0.0, 2.0, 1.0, 0.0), want, "vd {vd} vg {vg}");
        }
        // lambda adds the factor 1 + 0.1 * 5.
        assert_eq!(mos_id(5.0, 3.0, 0.0, 2.0, 1.0, 0.1), 6.0);
        // Drain and source exchanged: the same current, reversed.
        assert_eq!(mos_id(0.0, 3.0, 5.0, 2.0, 1.0, 0.0), -4.0);
        // The P channel is the mirror of the N channel.
        assert_eq!(pmos_id(-5.0, -3.0, 0.0, 2.0, -1.0, 0.0), -4.0);
        assert_eq!(pmos_id(-5.0, -1.0, 0.0, 2.0, -1.0, 0.0), 0.0);
    }

    #[test]
    fn the_exponential_goes_on_as_a_line_and_stops_at_the_bottom() {
        let top = lohuwika_math::exp(EXP_TOP);
        assert_eq!(limited_exp(EXP_TOP), top);
        assert_eq!(limited_exp(EXP_TOP + 2.0), 3.0 * top);
        assert_eq!(limited_exp(-80.0), lohuwika_math::exp(-50.0));
    }

    #[test]
    fn softplus_and_logistic_stay_finite_for_large_arguments() {
        // ln 2 and 1/2 at 0; x and 1 far right, 0 far left.
        assert_eq!(softplus(0.0), core::f64::consts::LN_2);
        assert_eq!(logistic(0.0), 0.5);
        assert_eq!(softplus(1000.0), 1000.0);
        assert_eq!(logistic(1000.0), 1.0);
        assert_eq!(softplus(-1000.0), 0.0);
        assert_eq!(logistic(-1000.0), 0.0);
        // logistic(x) + logistic(-x) = 1, within one rounding.
        assert!((logistic(3.0) + logistic(-3.0) - 1.0).abs() <= f64::EPSILON);
    }

    fn transistor(kind: Kind, early: f64) -> Device {
        Device {
            v: 1e-12,
            p: 100.0,
            q: 2.0,
            s: 0.025,
            r: early,
            ..Device::new(kind, 1, 2)
        }
    }

    #[test]
    fn a_bipolar_transistor_has_the_ebers_moll_currents() {
        let npn = transistor(Kind::Npn, 0.0);
        // Forward: vbe = 0.6, vbc = -4.4. icc = IS (e^24 - 1), iec = -IS.
        let v = [5.0, 0.6, 0.0];
        let icc = 1e-12 * (lohuwika_math::exp(0.6 / 0.025) - 1.0);
        let iec = -1e-12;
        let ic = bjt_terminal(&npn, &v, false);
        let ib = bjt_terminal(&npn, &v, true);
        // A few roundings.
        assert!((ic / (icc - iec * 1.5) - 1.0).abs() < 1e-12);
        assert!((ib / (icc / 100.0 + iec / 2.0) - 1.0).abs() < 1e-12);
        // The PNP mirrors voltages and currents.
        let pnp = transistor(Kind::Pnp, 0.0);
        assert_eq!(bjt_terminal(&pnp, &v.map(|x| -x), false), -ic);
        assert_eq!(bjt_terminal(&pnp, &v.map(|x| -x), true), -ib);
        // Without junction voltage nothing flows.
        assert_eq!(bjt_terminal(&npn, &[0.0; 3], false), 0.0);
    }

    #[test]
    fn the_early_effect_raises_the_collector_current_only() {
        let v = [5.0, 0.6, 0.0];
        let ic = |early, base| bjt_terminal(&transistor(Kind::Npn, early), &v, base);
        // 1 - vbc / VAF with vbc = -4.4 and VAF = 100: factor 1.044 (iec is negligible).
        assert!((ic(0.01, false) / ic(0.0, false) - 1.044).abs() < 1e-9);
        assert_eq!(ic(0.01, true), ic(0.0, true));
    }

    fn junction(cj0: f64, tt: f64, knee: f64) -> Junction {
        Junction {
            a: 1,
            b: 0,
            cj0,
            vj: 1.0,
            m: 0.5,
            fc: 0.5,
            tt,
            is: 1e-14,
            vt: 0.025,
            knee,
            slope: 0.025,
            part: 0,
            role: "",
        }
    }

    #[test]
    fn the_depletion_charge_follows_the_spice_law_on_both_sides_of_fc() {
        let j = junction(2e-12, 0.0, 0.0);
        // v = -3, m = 0.5: q = 2 cj0 (1 - sqrt(4)) = -2 cj0, cap = cj0 / 2.
        let (q, cap) = junction_charge(&j, -3.0);
        assert!((q + 4e-12).abs() < 1e-24 && (cap - 1e-12).abs() < 1e-24);
        // Charge and capacitance are continuous at fc * vj.
        let below = junction_charge(&j, 0.5 - 1e-9);
        let above = junction_charge(&j, 0.5);
        // The step of 1 nV changes q by cap * 1e-9, cap by less than 1e-8 of itself.
        assert!((above.0 - below.0).abs() < 4e-21);
        assert!((above.1 / below.1 - 1.0).abs() < 1e-8);
        assert_eq!(junction_charge(&junction(0.0, 0.0, 0.0), 0.3), (0.0, 0.0));
    }

    #[test]
    fn breakdown_reverses_the_diffusion_charge_below_the_knee() {
        let j = junction(0.0, 1e-9, 5.0);
        // At the knee: the reverse saturation current. 2 slopes below: -IS e^2.
        let (q, _) = junction_charge(&j, -5.0);
        assert!((q / (-1e-9 * 1e-14) - 1.0).abs() < 1e-12);
        let (q, cap) = junction_charge(&j, -5.05);
        let e2 = lohuwika_math::exp(2.0);
        assert!((q / (-1e-9 * 1e-14 * e2) - 1.0).abs() < 1e-12);
        assert!((cap / (1e-9 * 1e-14 * e2 / 0.025) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn a_charge_is_valid_only_inside_its_ranges() {
        assert!(valid_charge(0.0, 1.0, 0.0, 0.0, 0.0));
        for (cj0, vj, m, fc, tt) in [
            (-1e-12, 1.0, 0.5, 0.5, 0.0),
            (f64::INFINITY, 1.0, 0.5, 0.5, 0.0),
            (0.0, 0.0, 0.5, 0.5, 0.0),
            (0.0, 1.0, 1.0, 0.5, 0.0),
            (0.0, 1.0, 0.5, 1.0, 0.0),
            (0.0, 1.0, 0.5, 0.5, -1e-9),
            (0.0, 1.0, f64::NAN, 0.5, 0.0),
        ] {
            assert!(
                !valid_charge(cj0, vj, m, fc, tt),
                "{cj0} {vj} {m} {fc} {tt}"
            );
        }
    }

    #[test]
    fn only_zero_and_gnd_name_ground() {
        for name in ["0", "GND", "gnd", "Gnd"] {
            assert!(is_ground(name), "{name}");
        }
        for name in ["", "00", "AGND", "gnd1"] {
            assert!(!is_ground(name), "{name}");
        }
    }

    #[test]
    fn a_current_is_a_column_only_for_a_named_branch_device() {
        let with = |kind, probe: &str| Device {
            probe: probe.into(),
            ..Device::new(kind, 1, 0)
        };
        assert!(with(Kind::V, "v1").is_probed());
        assert!(with(Kind::L, "l1").is_probed());
        assert!(!with(Kind::V, "").is_probed());
        assert!(!with(Kind::R, "r1").is_probed());
    }
}
