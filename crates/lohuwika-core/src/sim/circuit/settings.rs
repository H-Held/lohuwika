// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Solver settings and device parameter structs (`sim/circuit.hpp`).

use crate::pattern::PatternSettings;
use crate::period_cache::PeriodCacheSettings;
use crate::sim::linear_solver::LinearBackend;

/// Numerical integration scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Method {
    /// Backward Euler.
    BackwardEuler,
    /// Trapezoid rule (default).
    #[default]
    Trapezoid,
    /// Variable-step BDF2.
    BDF2,
}

/// Local-truncation-error estimate of the adaptive step control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LteMethod {
    /// One full and two half steps per step (three solves); the historical default.
    #[default]
    StepDoubling,
    /// Quadratic predictor against the trapezoid corrector (one solve per step).
    Predictor,
}

/// Smallest absolute tolerance of a node voltage in the step control, in V: the rounding of a
/// 24 V circuit moved its nodes by up to 2e-11 V, and the steps followed that noise down to
/// 1e-13 s (LoHuWiKa#224).
const VOLT_TOL: f64 = 2e-11;

/// Transient solver settings (C++ `Settings`, same defaults).
///
/// ```
/// use lohuwika_core::sim::circuit::Settings;
/// let s = Settings { stop: 1e-3, adaptive: true, ..Settings::default() };
/// assert_eq!(s.max_step, 1e-5);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// End time in seconds.
    pub stop: f64,
    /// Largest (and initial) step in seconds.
    pub max_step: f64,
    /// Absolute tolerance of the local error control and of Newton's method, in A for currents
    /// and in V for node voltages. The local error of a node voltage gets at least 2e-11 V.
    pub abs_tol: f64,
    /// Relative tolerance of the local error control.
    pub rel_tol: f64,
    /// Adaptive step control.
    pub adaptive: bool,
    /// Reuse the LU factors of exactly identical MNA matrices.
    pub reuse_matrix: bool,
    /// Simplified Newton: reuse the LU of an earlier iteration while the update contracts.
    pub reuse_jacobian: bool,
    /// With `false`, `LinearBackend::Auto` always uses dense LU; with `true` it may pick the
    /// own sparse LU (see `LinearBackend::Auto`).
    pub prefer_sparse: bool,
    /// Linear-solver backend.
    pub linear_backend: LinearBackend,
    /// Integration method.
    pub method: Method,
    /// Solve a DC operating point at t = 0 first.
    pub operating_point: bool,
    /// Truncation-error tolerance factor (ngspice TRTOL).
    pub trtol: f64,
    /// Error estimate of the adaptive step control.
    pub lte_method: LteMethod,
    /// Newton iteration limit per transient attempt.
    pub newton_max: i32,
    /// Step reduction factor after a failed Newton attempt.
    pub newton_cut: f64,
    /// Start Newton from a linear extrapolation of the last two points.
    pub predict_guess: bool,
    /// SPICE CHGTOL in coulomb (0 keeps the voltage-only norm). Used only by
    /// [`LteMethod::Predictor`].
    pub lte_chgtol: f64,
    /// `lte_chgtol` applies only to nodes whose total capacitance is at most this value.
    pub lte_chgtol_cmax: f64,
    /// Diagnostics file for one CSV line per Newton attempt; empty disables it.
    pub steplog: String,
    /// Largest number of step attempts of a transient run (LoHuWiKa#118); `None`: the
    /// default of [`Settings::step_limit`].
    pub max_steps: Option<u64>,
    /// Turn the netlist into machine code before the run: same step control and tolerances,
    /// exact device derivatives. Needs the settings of `lohuwika run` (adaptive trapezoid with
    /// predictor); a circuit the compiled solver does not know uses the general one.
    pub compiled: bool,
    /// Fast mode (LoHuWiKa#164): looser tolerances, guarded against drifting oscillations.
    /// `None`: normal mode. Set it with [`Settings::set_fast`].
    pub fast: Option<Fast>,
    /// Most CPU cores of one run (LoHuWiKa#008); 0: automatic, all that
    /// [`std::thread::available_parallelism`] reports. An upper limit, never a must: only the
    /// compiled solver shares a run, and only when its work per Newton iteration pays for it;
    /// with 0 also only for runs of at least 1000 steps of `max_step` (LoHuWiKa#193)
    /// ([`SimResult::threads`] tells how many were used). The result is the same for every
    /// value, bit for bit.
    pub threads: usize,
    /// RAM budget of the results in bytes (LoHuWiKa#194, `lohuwika run --max-ram`); `None`:
    /// `auto`, see [`table::ram_budget`](super::table::ram_budget). Rows above the budget go
    /// packed to a temporary file; the values do not change. All tables of the process share
    /// one budget: give every run the same value.
    pub max_ram: Option<u64>,
    /// Look for a recurring pattern (LoHuWiKa#018); the report is in
    /// [`SimResult::pattern`](super::SimResult::pattern). Values and steps do not change; with
    /// `stop_after` the run can end early. Not for [`Transient`](super::Transient) and
    /// [`Circuit::run_rows`](super::Circuit::run_rows).
    pub pattern: Option<PatternSettings>,
    /// Repeat periods of a settled `pattern` instead of simulating them (LoHuWiKa#031). The result
    /// is approximate; what was done is in
    /// [`SimResult::period_cache`](super::SimResult::period_cache). Only on the compiled solver,
    /// else every period is simulated. Not for [`Transient`](super::Transient) and
    /// [`Circuit::run_rows`](super::Circuit::run_rows).
    pub period_cache: Option<PeriodCacheSettings>,
    /// Start in the periodic steady state (LoHuWiKa#030) instead of the operating point; it is
    /// in [`SimResult::shoot`](super::SimResult::shoot). The run is on the general solver in
    /// normal mode with at least 50 steps per period. Not for [`Transient`](super::Transient).
    pub shoot: Option<super::ShootSettings>,
    /// Plan of the compiled solver shared by runs with other element values (LoHuWiKa#198).
    /// Values and steps do not change.
    pub plans: Option<std::sync::Arc<super::Plans>>,
    /// Exact steps for a circuit that is linear as a whole (LoHuWiKa#081, `.options
    /// linexact=1`): steps of `max_step`, cut at source corners and breakpoints, by the
    /// matrix exponential of the circuit. Other circuits run as without it and get the
    /// notice `linexact: circuit not eligible: <reason>`.
    pub linexact: bool,
    /// Merge resistors in series, resistors in parallel and capacitors in parallel before a run
    /// (LoHuWiKa#358, `.options reduce=1`). The rows keep all columns: a node between merged
    /// resistors has its voltage from the voltage divider. One entry of
    /// [`SimResult::notices`](super::SimResult::notices) tells how many elements were merged. Not
    /// for [`Transient`](super::Transient).
    pub reduce: bool,
}

impl Settings {
    /// Every field as one line `name = value`, values exact (`{:?}` of `f64` gives the
    /// shortest text that reads back to the same bits). Key of the result cache
    /// (LoHuWiKa#166): the struct is taken apart without `..`, so a new field does not compile
    /// until it has its line here.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Settings;
    /// let text = Settings::default().key_text();
    /// assert!(text.starts_with("stop = 0.01\n"));
    /// assert_ne!(text, Settings { rel_tol: 1e-4 + 1e-19, ..Settings::default() }.key_text());
    /// ```
    #[must_use]
    pub fn key_text(&self) -> String {
        let Self {
            stop,
            max_step,
            abs_tol,
            rel_tol,
            adaptive,
            reuse_matrix,
            reuse_jacobian,
            prefer_sparse,
            linear_backend,
            method,
            operating_point,
            trtol,
            lte_method,
            newton_max,
            newton_cut,
            predict_guess,
            lte_chgtol,
            lte_chgtol_cmax,
            steplog,
            max_steps,
            compiled,
            fast,
            // Not part of the key: every number of cores gives the same bits (LoHuWiKa#008).
            threads: _,
            // Not part of the key: where the rows are kept does not change them (LoHuWiKa#194).
            max_ram: _,
            pattern,
            period_cache,
            shoot,
            // Not part of the key: a shared plan gives the same bits (LoHuWiKa#198).
            plans: _,
            linexact,
            reduce,
        } = self;
        let fast = fast.map(|f| {
            let Fast {
                level,
                rel_tol,
                abs_tol,
                normal_max_step,
            } = f;
            format!("{level} {rel_tol:?} {abs_tol:?} {normal_max_step:?}")
        });
        // Only the end of the run decides about the rows; the line is new, old keys stay valid.
        let pattern = match pattern {
            Some(p) if p.stop_after.is_some() => format!("pattern = {p:?}\n"),
            _ => String::new(),
        };
        let period_cache = match (period_cache, self.pattern.as_ref()) {
            (Some(c), Some(p)) => format!("period_cache = {c:?} {p:?}\n"),
            _ => String::new(),
        };
        let shoot = match shoot {
            Some(s) => format!("shoot = {s:?}\n"),
            None => String::new(),
        };
        // The line is new: old keys stay valid.
        let linexact = if *linexact { "linexact = true\n" } else { "" };
        let reduce = if *reduce { "reduce = true\n" } else { "" };
        format!(
            "stop = {stop:?}\nmax_step = {max_step:?}\nabs_tol = {abs_tol:?}\n\
             rel_tol = {rel_tol:?}\nadaptive = {adaptive}\nreuse_matrix = {reuse_matrix}\n\
             reuse_jacobian = {reuse_jacobian}\nprefer_sparse = {prefer_sparse}\n\
             linear_backend = {linear_backend:?}\nmethod = {method:?}\n\
             operating_point = {operating_point}\ntrtol = {trtol:?}\n\
             lte_method = {lte_method:?}\nnewton_max = {newton_max}\n\
             newton_cut = {newton_cut:?}\npredict_guess = {predict_guess}\n\
             lte_chgtol = {lte_chgtol:?}\nlte_chgtol_cmax = {lte_chgtol_cmax:?}\n\
             steplog = {steplog:?}\nmax_steps = {max_steps:?}\ncompiled = {compiled}\n\
             fast = {fast:?}\n{pattern}{period_cache}{shoot}{linexact}{reduce}"
        )
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            stop: 0.01,
            max_step: 1e-5,
            abs_tol: 1e-8,
            rel_tol: 1e-4,
            adaptive: false,
            reuse_matrix: false,
            reuse_jacobian: false,
            prefer_sparse: true,
            linear_backend: LinearBackend::Auto,
            method: Method::Trapezoid,
            operating_point: false,
            trtol: 1.0,
            lte_method: LteMethod::StepDoubling,
            newton_max: 200,
            newton_cut: 2.0,
            predict_guess: false,
            lte_chgtol: 0.0,
            lte_chgtol_cmax: f64::INFINITY,
            steplog: String::new(),
            max_steps: None,
            compiled: false,
            fast: None,
            threads: 0,
            max_ram: None,
            pattern: None,
            period_cache: None,
            shoot: None,
            plans: None,
            linexact: false,
            reduce: false,
        }
    }
}

/// `reltol`, `abstol` and points per period of an oscillation of the fast levels 1 to 3
/// (LoHuWiKa#164, measured on suite50: `docs/api/fast-mode.md`). Looser than level 3 is not
/// offered: with `reltol = 1e-2` two of 25 long circuits ended with a Newton failure.
pub const FAST_LEVELS: [(f64, f64, f64); 3] =
    [(3e-4, 1e-6, 200.0), (1e-3, 1e-6, 100.0), (3e-3, 1e-6, 50.0)];

/// `reltol` of the normal mode: the fast mode never steps finer than the normal mode would.
pub const NORMAL_REL_TOL: f64 = 1e-4;

/// Fast mode of [`Settings::fast`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fast {
    /// 1 (closest to normal) to 3 (fastest), see [`FAST_LEVELS`].
    pub level: u8,
    /// `reltol` and `abstol` given by the user: they win over the level.
    pub rel_tol: Option<f64>,
    /// See `rel_tol`.
    pub abs_tol: Option<f64>,
    /// Largest step of the normal mode, for a run that has to go back to it.
    pub normal_max_step: f64,
}

impl Fast {
    /// Fewest points per period of a lasting oscillation at this level.
    #[must_use]
    pub fn points(&self) -> f64 {
        FAST_LEVELS[usize::from(self.level.clamp(1, 3)) - 1].2
    }
}

/// Smallest default step limit of a transient run (the fixed limit before LoHuWiKa#118).
pub const MIN_DEFAULT_STEPS: u64 = 3_000_000;

impl Settings {
    /// Fast level `level` (1 to 3) with largest step `max_step`; `0` back to the normal mode.
    /// `reltol` and `abstol` the user gave (`Some`) stay; the others are the level's
    /// values, or the defaults in normal mode.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Settings;
    /// let mut s = Settings { max_step: 1e-6, ..Settings::default() };
    /// s.set_fast(3, 2e-5, Some(1e-5), None, 1e-6);
    /// assert_eq!((s.rel_tol, s.abs_tol, s.max_step), (1e-5, 1e-6, 2e-5));
    /// let finer = s.fast_level(2);
    /// assert_eq!(finer.fast.map(|f| f.level), Some(2));
    /// let normal = s.fast_level(0);
    /// assert_eq!((normal.fast, normal.rel_tol, normal.abs_tol, normal.max_step), (None, 1e-5, 1e-8, 1e-6));
    /// ```
    pub fn set_fast(
        &mut self,
        level: u8,
        max_step: f64,
        rel_tol: Option<f64>,
        abs_tol: Option<f64>,
        normal_max_step: f64,
    ) {
        let normal = Self::default();
        if level == 0 {
            self.fast = None;
            self.rel_tol = rel_tol.unwrap_or(normal.rel_tol);
            self.abs_tol = abs_tol.unwrap_or(normal.abs_tol);
            self.max_step = normal_max_step;
            return;
        }
        let level = level.min(3);
        let (rel, abs, _) = FAST_LEVELS[usize::from(level) - 1];
        self.fast = Some(Fast {
            level,
            rel_tol,
            abs_tol,
            normal_max_step,
        });
        self.rel_tol = rel_tol.unwrap_or(rel);
        self.abs_tol = abs_tol.unwrap_or(abs);
        self.max_step = max_step;
    }

    /// Absolute tolerance of the local error of an unknown: `abs_tol`, for a node voltage at
    /// least [`VOLT_TOL`].
    #[inline]
    pub(crate) fn abs_of(&self, voltage: bool) -> f64 {
        if voltage && self.abs_tol < VOLT_TOL {
            VOLT_TOL
        } else {
            self.abs_tol
        }
    }

    /// These settings at another fast level, `0`: normal mode. Without fast mode: a copy.
    #[must_use]
    pub fn fast_level(&self, level: u8) -> Self {
        let mut s = self.clone();
        if let Some(f) = self.fast {
            s.set_fast(
                level,
                self.max_step,
                f.rel_tol,
                f.abs_tol,
                f.normal_max_step,
            );
        }
        s
    }

    /// Step attempts a transient run may make: `max_steps`, or else the larger of
    /// [`MIN_DEFAULT_STEPS`] and `100 * stop / max_step` (saturating, LoHuWiKa#118).
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Settings;
    /// let s = Settings { stop: 8.0, max_step: 1e-7, ..Settings::default() };
    /// assert_eq!(s.step_limit(), 8_000_000_000);
    /// assert_eq!(Settings::default().step_limit(), 3_000_000);
    /// assert_eq!(Settings { max_steps: Some(5), ..s }.step_limit(), 5);
    /// ```
    #[must_use]
    pub fn step_limit(&self) -> u64 {
        if let Some(n) = self.max_steps {
            return n;
        }
        // `as` saturates: a huge ratio gives u64::MAX, NaN gives 0.
        let scaled = (100.0 * self.stop / self.max_step).ceil() as u64;
        scaled.max(MIN_DEFAULT_STEPS)
    }
}

/// Diode model parameters of `Circuit::diode` with a [`DiodeParams`] argument.
#[derive(Debug, Clone, PartialEq)]
pub struct DiodeParams {
    /// Saturation current IS in amperes.
    pub is: f64,
    /// Emission-scaled thermal voltage N*Vt in volts.
    pub vt: f64,
    /// Reverse breakdown voltage BV in volts (positive); 0 disables it.
    pub bv: f64,
    /// Current at breakdown IBV in amperes.
    pub ibv: f64,
    /// Breakdown emission coefficient NBV.
    pub nbv: f64,
    /// Zero-bias junction capacitance CJO in farads.
    pub cjo: f64,
    /// Grading coefficient M.
    pub m: f64,
    /// Junction potential VJ in volts.
    pub vj: f64,
    /// Forward-bias depletion coefficient FC.
    pub fc: f64,
    /// Transit time TT in seconds.
    pub tt: f64,
}

impl Default for DiodeParams {
    fn default() -> Self {
        Self {
            is: 1e-12,
            vt: 0.02585,
            bv: 0.0,
            ibv: 1e-3,
            nbv: 1.0,
            cjo: 0.0,
            m: 0.5,
            vj: 1.0,
            fc: 0.5,
            tt: 0.0,
        }
    }
}

/// Gummel-Poon subset of `Circuit::npn`/`pnp` with a [`BjtParams`] argument.
#[derive(Debug, Clone, PartialEq)]
pub struct BjtParams {
    /// Transport saturation current IS.
    pub is: f64,
    /// Forward current gain BF.
    pub bf: f64,
    /// Reverse current gain BR.
    pub br: f64,
    /// Emission-scaled thermal voltage in volts.
    pub vt: f64,
    /// Base-emitter zero-bias depletion capacitance CJE in farads.
    pub cje: f64,
    /// Base-emitter built-in potential VJE.
    pub vje: f64,
    /// Base-emitter grading coefficient MJE.
    pub mje: f64,
    /// Base-collector zero-bias depletion capacitance CJC in farads.
    pub cjc: f64,
    /// Base-collector built-in potential VJC.
    pub vjc: f64,
    /// Base-collector grading coefficient MJC.
    pub mjc: f64,
    /// Forward-bias depletion coefficient FC of both junctions.
    pub fc: f64,
    /// Forward transit time TF in seconds.
    pub tf: f64,
    /// Reverse transit time TR in seconds.
    pub tr: f64,
    /// Forward Early voltage VAF in volts, 0: no Early effect (LoHuWiKa#010).
    pub vaf: f64,
    /// Reverse Early voltage VAR in volts, 0: no Early effect (LoHuWiKa#010).
    pub var: f64,
}

impl Default for BjtParams {
    fn default() -> Self {
        Self {
            is: 1e-15,
            bf: 100.0,
            br: 1.0,
            vt: 0.02585,
            cje: 0.0,
            vje: 0.75,
            mje: 0.33,
            cjc: 0.0,
            vjc: 0.75,
            mjc: 0.33,
            fc: 0.5,
            tf: 0.0,
            tr: 0.0,
            vaf: 0.0,
            var: 0.0,
        }
    }
}

/// Fitted LED-strand curve `I(U,T) = k*(s*ln(1+exp((U-U0+tc*(T-20))/s)))^p`.
///
/// U in volts; `amps` returns amperes (the fit is in milliamperes).
#[derive(Debug, Clone, PartialEq)]
pub struct LedCurve {
    /// Scale factor k.
    pub k: f64,
    /// Threshold voltage U0 in volts.
    pub u0: f64,
    /// Softness s in volts.
    pub s: f64,
    /// Exponent p.
    pub p: f64,
    /// Strand temperature in degrees Celsius.
    pub temp_c: f64,
    /// Left shift of the curve per kelvin above 20 degC.
    pub tc_v_per_k: f64,
}

impl Default for LedCurve {
    fn default() -> Self {
        Self {
            k: 0.0,
            u0: 0.0,
            s: 0.0,
            p: 1.0,
            temp_c: 20.0,
            tc_v_per_k: 0.012,
        }
    }
}

impl LedCurve {
    /// Strand current in amperes at strand voltage `u` (anode minus cathode).
    #[must_use]
    pub fn amps(&self, u: f64) -> f64 {
        let x = (u - self.u0 + self.tc_v_per_k * (self.temp_c - 20.0)) / self.s;
        self.k * lohuwika_math::powf(self.s * super::device::softplus(x), self.p) * 1e-3
    }

    /// Analytic derivative dI/dU in siemens.
    #[must_use]
    pub fn siemens(&self, u: f64) -> f64 {
        let x = (u - self.u0 + self.tc_v_per_k * (self.temp_c - 20.0)) / self.s;
        let base = (self.s * super::device::softplus(x)).max(1e-300);
        self.k
            * self.p
            * lohuwika_math::powf(base, self.p - 1.0)
            * super::device::logistic(x)
            * 1e-3
    }
}

/// Behavioural low-side gate-driver channel (non-inverting).
#[derive(Debug, Clone, PartialEq)]
pub struct GateDriver {
    /// Output resistance to VDD while high, ohms.
    pub r_high: f64,
    /// Output resistance to GND while low, ohms.
    pub r_low: f64,
    /// Input switching threshold relative to the driver GND pin, volts.
    pub threshold: f64,
    /// Half width of the input hysteresis band, volts.
    pub hysteresis: f64,
    /// Input rising crossing to output switching high, seconds.
    pub delay_on: f64,
    /// Input falling crossing to output switching low, seconds.
    pub delay_off: f64,
}

impl Default for GateDriver {
    fn default() -> Self {
        Self {
            r_high: 7.0,
            r_low: 7.0,
            threshold: 1.6,
            hysteresis: 0.0,
            delay_on: 20e-9,
            delay_off: 40e-9,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Settings;

    /// LoHuWiKa#224: the step control never asks a node voltage for less than
    /// 2e-11 V. Negative: a current keeps the given tolerance, and a larger one stays as it is.
    #[test]
    fn a_small_abs_tol_holds_for_currents_only() {
        let s = |abs_tol| Settings {
            abs_tol,
            ..Settings::default()
        };
        assert_eq!(
            (s(1e-12).abs_of(true), s(1e-12).abs_of(false)),
            (2e-11, 1e-12)
        );
        for abs_tol in [2e-11, 1e-8, 1e-3] {
            assert_eq!(
                (s(abs_tol).abs_of(true), s(abs_tol).abs_of(false)),
                (abs_tol, abs_tol)
            );
        }
    }
}
