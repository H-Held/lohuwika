// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Directives: `.tran`, `.op`, `.options`, `.ic`; `.meas` and `.check` in [`super::measure`].

use lohuwika_core::sim::circuit::interference::format_g6;
use lohuwika_core::sim::circuit::{LteMethod, Method, Settings};

use super::diagnostic::{fail, Diagnostic, ImportError, Result};
use super::values::{is_positive, number};
use super::Importer;
use crate::netlist::{Directive, SourceLoc};
use crate::pins::pin_signal;

/// Values of a `.tran` directive.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Tran {
    pub step: f64,
    pub stop: f64,
    pub start: f64,
    pub max_step: f64,
    pub uic: bool,
    pub present: bool,
}

/// `.options` values that win over a fast level, and `.options fast` (LoHuWiKa#164).
#[derive(Debug, Clone, Default)]
pub(crate) struct Given {
    pub rel_tol: Option<f64>,
    pub abs_tol: Option<f64>,
    pub fast: Option<(u8, SourceLoc)>,
    /// `tmax` given in `.tran`.
    pub tmax: bool,
}

/// One `.ic v(net)=value` entry.
pub(crate) struct InitialCondition {
    pub net: String,
    pub volts: f64,
    pub loc: SourceLoc,
}

/// `std::min(a, b)` of the C++ importer: returns `a` unless `b < a`.
fn cpp_min(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

/// Step and Newton control of `.tran` (also for `.op` alone).
pub(crate) fn step_control(s: &mut Settings, adaptive: bool) {
    s.adaptive = adaptive;
    if adaptive {
        // SPICE-like step and Newton control (see Settings): one solve per step with a
        // predictor error estimate, at most 10 Newton iterations per attempt (ITL4), an
        // eightfold step cut after a failed attempt and an extrapolated Newton start.
        s.lte_method = LteMethod::Predictor;
        s.newton_max = 10;
        s.newton_cut = 8.0;
        s.predict_guess = true;
    }
    // Always asked first: settings it does not know (fixed step, another method) run on the
    // general solver with the reason in `--timing` (LoHuWiKa#162 R6).
    s.compiled = true;
}

/// Signals of `.save v(net) i(name) ...` (LoHuWiKa#165), the columns to write, or of `.probe`;
/// `lohuwika run` checks them against the result columns.
fn signals(d: &Directive) -> Result<Vec<(String, SourceLoc)>> {
    let t = &d.tokens;
    let bad = || fail(&d.loc, format!("{}: expected v(net) or i(name)", d.name));
    if t.len() < 2 {
        return bad();
    }
    let mut found = Vec::new();
    let mut k = 1;
    while k < t.len() {
        let kind = t[k].to_ascii_lowercase();
        let token = |n: usize| t.get(k + n).map(String::as_str);
        if !matches!(kind.as_str(), "v" | "i") || token(1) != Some("(") || token(3) != Some(")") {
            return bad();
        }
        let name = format!("{kind}({})", t[k + 2].to_ascii_lowercase());
        found.push((name, d.loc.clone()));
        k += 4;
    }
    Ok(found)
}

impl Importer<'_> {
    pub(super) fn directives(&mut self) -> Result<()> {
        let net = self.net;
        let mut method: Option<Method> = None;
        let mut measures = Vec::new();
        let mut ffts = Vec::new();
        let mut loops = Vec::new();
        let mut temperatures = Vec::new();
        for d in &net.directives {
            match d.name.as_str() {
                ".meas" | ".measure" | ".check" => measures.push(d),
                ".fft" => ffts.push(d),
                ".tran" => self.transient(d)?,
                ".options" | ".option" | ".opt" => {
                    if let Some(m) = self.options(d)? {
                        method = Some(m);
                    }
                }
                ".ic" => self.initial_conditions(d)?,
                // LoHuWiKa#062: `lohuwika run` runs the steps of the netlist file; one run
                // sees its values. In an include file the run would not see the step.
                ".step" => {
                    if net.files.first().is_some_and(|top| *top != d.loc.file)
                        && !crate::netlist::is_project_file(&d.loc.file)
                    {
                        return fail(&d.loc, ".step: only in the netlist file, not in an include");
                    }
                }
                // LoHuWiKa#063: `lohuwika run --mc` / `--wc` read `.tol`; a single run ignores it.
                ".tol" => {}
                // LoHuWiKa#012: read with the library parts.
                ".stim" => {}
                // LoHuWiKa#178: its values are in the elements.
                ".board" => {}
                ".save" => {
                    let signals = signals(d)?;
                    self.sim.save.extend(signals);
                }
                // LoHuWiKa#219: a pin current is no column unless something asks for it.
                ".probe" => {
                    let signals = signals(d)?;
                    if signals.iter().any(|(s, _)| pin_signal(s).is_none()) {
                        return fail(&d.loc, ".probe: expected i(<instance>.<pin>)");
                    }
                    self.probes.extend(signals);
                }
                ".dc" => self.sweep(d)?,
                ".ac" => self.frequencies(d)?,
                ".loop" => loops.push(d),
                ".noise" => self.noise_line(d)?,
                ".temp" => temperatures.push(d),
                ".pz" => self.pole_zero_line(d)?,
                ".hb" => self.harmonic_line(d)?,
                ".op" => {
                    if let Some(extra) = d.tokens.get(1) {
                        return fail(&d.loc, format!(".op: unexpected argument '{extra}'"));
                    }
                    self.sim.op = true;
                }
                _ => {
                    return fail(
                        &d.loc,
                        format!("{}: directive not supported by lohuwika run", d.name),
                    )
                }
            }
        }
        self.loop_line(&loops, &measures)?;
        self.sim.transient = self.tran.present;
        self.harmonic_alone(&measures, &ffts)?;
        self.temperature_lines(&temperatures)?;
        self.pole_zero_alone(&measures, &ffts)?;
        self.noise_setup(&measures, &ffts)?;
        if let Some(dc) = &self.sim.dc {
            if self.tran.present {
                return fail(&dc.loc, ".dc: not together with .tran in one netlist");
            }
            if let Some(d) = ffts.first() {
                return fail(&d.loc, ".fft: needs a .tran analysis, not .dc");
            }
            self.measurements(&measures)?;
        }
        if let Some(ac) = &self.sim.ac {
            for (other, given) in [(".tran", self.tran.present), (".dc", self.sim.dc.is_some())] {
                if given {
                    let text = format!(".ac: not together with {other} in one netlist");
                    return fail(&ac.loc, text);
                }
            }
            if let Some(d) = ffts.first() {
                return fail(&d.loc, ".fft: needs a .tran analysis, not .ac");
            }
            self.measurements(&measures)?;
        }
        let op_alone = self.sim.op && measures.is_empty() && ffts.is_empty();
        let small = self.sim.ac.is_some()
            || self.sim.noise.is_some()
            || self.sim.pz.is_some()
            || self.sim.hb.is_some();
        if !self.tran.present && (op_alone || small || self.sim.dc.is_some()) {
            // `.dc`, `.ac`, `.noise`, `.pz`, `.hb`, or `.op` alone (LoHuWiKa#061): default settings plus `.options`, Newton control
            // as with `.tran`, so the values equal the transient start.
            let s = &mut self.sim.settings;
            if let Some(m) = method {
                s.method = m;
            }
            s.operating_point = true;
            step_control(s, self.opt.adaptive);
            return Ok(());
        }
        if !self.tran.present {
            let file = self.net.files.first().cloned().unwrap_or_default();
            return Err(ImportError::new(vec![Diagnostic {
                file,
                line: 0,
                message: "no .tran directive; lohuwika run needs a transient analysis \
                          (.tran tstep tstop)"
                    .to_owned(),
            }]));
        }
        self.measurements(&measures)?;
        self.ffts(&ffts)?;
        let (uic, max_step, stop, adaptive) = (
            self.tran.uic,
            self.tran.max_step,
            self.tran.stop,
            self.opt.adaptive,
        );
        let s = &mut self.sim.settings;
        if let Some(m) = method {
            s.method = m;
        }
        s.stop = stop;
        // `--max-step` wins over tmax in both modes (LoHuWiKa#164 R5).
        let normal_max_step = self.opt.max_step.unwrap_or(max_step);
        s.max_step = normal_max_step;
        s.operating_point = !uic;
        step_control(s, adaptive);
        let fast = self.opt.fast.or(self.given.fast.as_ref().map(|f| f.0));
        if let Some(level) = fast {
            if !adaptive {
                let loc = self
                    .given
                    .fast
                    .as_ref()
                    .map(|f| f.1.clone())
                    .unwrap_or_default();
                return fail(
                    &loc,
                    ".options fast: fast mode cannot be used with --fixed-step",
                );
            }
            // Without tmax the print step does not limit the step (R4): other simulators
            // take it only as a hint. A tmax given in the netlist states an intention.
            let fast_max_step = match (self.opt.max_step, self.given.tmax) {
                (Some(m), _) => m,
                (None, true) => max_step,
                (None, false) => (self.tran.stop - self.tran.start) / 50.0,
            };
            let (rel_tol, abs_tol) = (self.given.rel_tol, self.given.abs_tol);
            let s = &mut self.sim.settings;
            s.set_fast(level, fast_max_step, rel_tol, abs_tol, normal_max_step);
        }
        self.tran.max_step = self.sim.settings.max_step;
        Ok(())
    }

    /// `.options key=value ...`: reltol, abstol, fast, linexact, reduce and method; returns the
    /// method if given.
    fn options(&mut self, d: &Directive) -> Result<Option<Method>> {
        let t = &d.tokens;
        let mut method = None;
        let mut k = 1;
        while k < t.len() {
            let key = t[k].as_str();
            if k + 2 >= t.len() || t[k + 1] != "=" {
                return fail(
                    &d.loc,
                    format!(".options: option '{key}' needs a value (key=value)"),
                );
            }
            let val = t[k + 2].as_str();
            match key {
                "reltol" => {
                    self.sim.settings.rel_tol = number(&d.loc, ".options reltol", val)?;
                    if !is_positive(self.sim.settings.rel_tol) {
                        return fail(&d.loc, ".options reltol: must be positive");
                    }
                    self.given.rel_tol = Some(self.sim.settings.rel_tol);
                }
                "abstol" => {
                    self.sim.settings.abs_tol = number(&d.loc, ".options abstol", val)?;
                    if !is_positive(self.sim.settings.abs_tol) {
                        return fail(&d.loc, ".options abstol: must be positive");
                    }
                    self.given.abs_tol = Some(self.sim.settings.abs_tol);
                }
                "linexact" => {
                    self.sim.settings.linexact = match val {
                        "0" => false,
                        "1" => true,
                        _ => return fail(&d.loc, ".options linexact: expected 0 or 1"),
                    };
                }
                "reduce" => {
                    self.sim.settings.reduce = match val {
                        "0" => false,
                        "1" => true,
                        _ => return fail(&d.loc, ".options reduce: expected 0 or 1"),
                    };
                }
                "fast" => {
                    let level = match val {
                        "1" => 1,
                        "2" => 2,
                        "3" => 3,
                        _ => return fail(&d.loc, ".options fast: expected 1, 2 or 3"),
                    };
                    self.given.fast = Some((level, d.loc.clone()));
                }
                "method" => {
                    method = Some(match val {
                        "trap" | "trapezoidal" => Method::Trapezoid,
                        "gear" => Method::BDF2,
                        "euler" | "be" => Method::BackwardEuler,
                        _ => {
                            return fail(
                                &d.loc,
                                format!(
                                    ".options method: expected trap, gear or euler, got '{val}'"
                                ),
                            )
                        }
                    });
                }
                _ => return fail(&d.loc, format!(".options: option '{key}' is not supported")),
            }
            k += 3;
        }
        Ok(method)
    }

    /// `.tran tstep tstop [tstart [tmax]] [uic]`
    fn transient(&mut self, d: &Directive) -> Result<()> {
        if self.tran.present {
            return fail(&d.loc, ".tran: only one .tran directive is supported");
        }
        let mut uic = false;
        let mut v = Vec::new();
        for tok in d.tokens.iter().skip(1) {
            if tok == "uic" {
                uic = true;
                continue;
            }
            v.push(number(&d.loc, ".tran", tok)?);
        }
        if v.len() < 2 || v.len() > 4 {
            return fail(&d.loc, ".tran: expected tstep tstop [tstart [tmax]] [uic]");
        }
        let mut tr = Tran {
            uic,
            present: true,
            step: v[0],
            stop: v[1],
            ..Tran::default()
        };
        tr.start = if v.len() > 2 { v[2] } else { 0.0 };
        if !is_positive(tr.step) || !is_positive(tr.stop) {
            return fail(&d.loc, ".tran: tstep and tstop must be positive");
        }
        // Here, before anything reads the stop time (LoHuWiKa#291).
        if let Some(stop) = self.opt.stop {
            tr.stop = stop;
        }
        if tr.start < 0.0 || tr.start >= tr.stop {
            return fail(&d.loc, ".tran: tstart must be at least 0 and below tstop");
        }
        // ngspice default for the largest step: min(tstep, (tstop - tstart) / 50).
        self.given.tmax = v.len() > 3;
        tr.max_step = if v.len() > 3 {
            v[3]
        } else {
            cpp_min(tr.step, (tr.stop - tr.start) / 50.0)
        };
        if !is_positive(tr.max_step) {
            return fail(&d.loc, ".tran: tmax must be positive");
        }
        self.tran = tr;
        Ok(())
    }

    /// `.ic v(net)=value ...`
    fn initial_conditions(&mut self, d: &Directive) -> Result<()> {
        let t = &d.tokens;
        let mut k = 1;
        while k < t.len() {
            if k + 5 >= t.len()
                || t[k] != "v"
                || t[k + 1] != "("
                || t[k + 3] != ")"
                || t[k + 4] != "="
            {
                return fail(&d.loc, ".ic: expected v(net)=value");
            }
            let net = t[k + 2].clone();
            let volts = number(&d.loc, &format!(".ic v({net})"), &t[k + 5])?;
            self.ic.push(InitialCondition {
                net,
                volts,
                loc: d.loc.clone(),
            });
            k += 6;
        }
        Ok(())
    }

    /// Apply the `.ic` entries; unknown nets and rejected values are errors.
    pub(super) fn apply_initial_conditions(&mut self) -> Result<()> {
        for ic in &self.ic {
            if !self.nets.knows(&ic.net) {
                return fail(&ic.loc, format!(".ic: unknown node '{}'", ic.net));
            }
            let sim = &mut self.sim;
            if sim.settings.operating_point && sim.circuit.fixed_by_source(&ic.net, ic.volts) {
                sim.notices.push(Diagnostic::new(
                    &ic.loc,
                    format!(
                        ".ic v({})={} ignored: the net is held by a voltage source",
                        ic.net,
                        format_g6(ic.volts)
                    ),
                ));
                continue;
            }
            if let Err(e) = self.sim.circuit.initial_voltage(&ic.net, ic.volts) {
                return fail(&ic.loc, format!(".ic v({}): {}", ic.net, e.message()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{import, problem};
    use super::*;

    const RC: &str = "V1 a 0 1\nR1 a 0 1k";

    fn refused(line: &str) -> String {
        problem(&format!("{RC}\n{line}")).1
    }

    #[test]
    fn options_need_a_positive_tolerance() {
        for key in ["reltol", "abstol"] {
            assert_eq!(
                refused(&format!(".op\n.options {key}=0")),
                format!(".options {key}: must be positive")
            );
        }
        assert!(import(&format!("{RC}\n.op\n.options reltol=1e-4 abstol=1e-9")).is_ok());
    }

    #[test]
    fn tran_takes_two_to_four_values_once() {
        for line in [".tran 1u", ".tran 1u 1m 0 1u 5"] {
            assert_eq!(
                refused(line),
                ".tran: expected tstep tstop [tstart [tmax]] [uic]",
                "{line}"
            );
        }
        assert_eq!(refused(".tran 1u 1m 0 0"), ".tran: tmax must be positive");
        assert_eq!(
            refused(".tran 1u 1m\n.tran 1u 2m"),
            ".tran: only one .tran directive is supported"
        );
    }

    #[test]
    fn the_largest_step_is_the_print_step_or_a_fiftieth_of_the_run() {
        let max = |line: &str| {
            let sim = import(&format!("{RC}\n{line}")).expect(line);
            sim.settings.max_step
        };
        // (1 m - 0) / 50 = 20 u, above the step of 1 u.
        assert_eq!(max(".tran 1u 1m"), 1e-6);
        // (1 m - 0.5 m) / 50 = 10 u, below the step of 100 u.
        assert!((max(".tran 100u 1m 0.5m") - 10e-6).abs() < 1e-18);
        assert_eq!(max(".tran 100u 1m 0 5u"), 5e-6);
        assert_eq!(cpp_min(1.0, f64::NAN), 1.0);
    }

    #[test]
    fn a_saved_signal_is_v_or_i_of_one_name() {
        let sim = import(&format!("{RC}\n.op\n.save V(A) i(v1)")).expect("valid");
        let names: Vec<&str> = sim.save.iter().map(|s| s.0.as_str()).collect();
        assert_eq!(names, ["v(a)", "i(v1)"]);
        for line in [".save", ".save w(a)", ".save v(a", ".save v a"] {
            assert_eq!(
                refused(&format!(".op\n{line}")),
                ".save: expected v(net) or i(name)",
                "{line}"
            );
        }
    }
}
