// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Interference source functions of V and I elements (LoHuWiKa#104): `mains`, `eft`, `surge`,
//! `esd`, `rfam`, `wifi` and `telegraph`. Arguments are `key=value` pairs in parentheses;
//! list values are numbers in parentheses, e.g.
//! `V1 l n mains(rms=230 f=50 harm=(3 5 0 5 3 0) dips=(0.1 0.1 50))`.
//!
//! Errors: E1340 harmonics above 100 %, E1341 any other invalid argument. Notices (the run
//! continues): test level outside the levels of the standard, and a `.tran` maximum step
//! larger than the source needs (the solver then limits the step near the pulses).

use lohuwika_core::noise::Random;
use lohuwika_core::sim::circuit::interference::{
    format_g6, EFT_BURST_PERIOD, EFT_PULSES_PER_BURST,
};
use lohuwika_core::sim::circuit::{Dip, Harmonic, Interference, WavePoint, Waveform};

use super::diagnostic::{fail, Diagnostic, Result};
use super::values::number;
use super::Importer;
use crate::netlist::FlatElement;

/// Default `rms` of `mains` in V; also the level that drift scales (`crate::fault`).
pub(crate) const MAINS_RMS: f64 = 230.0;
/// Default `amp` of `wifi`.
pub(crate) const WIFI_AMP: f64 = 1.0;
/// Default `low` and `high` of `telegraph`.
pub(crate) const TELEGRAPH_LOW: f64 = 0.0;
pub(crate) const TELEGRAPH_HIGH: f64 = 1.0;

/// Names of the interference source functions.
pub(super) const FUNCTIONS: &[&str] =
    &["mains", "eft", "surge", "esd", "rfam", "wifi", "telegraph"];

/// One `key=value` argument; `value` holds one number or a list.
struct Arg {
    key: String,
    values: Vec<f64>,
    list: bool,
}

/// Arguments of one function call with the element for messages.
struct Args<'a> {
    e: &'a FlatElement,
    func: &'static str,
    args: Vec<Arg>,
}

/// E1341 error at the element.
fn bad<T>(e: &FlatElement, func: &str, reason: impl AsRef<str>) -> Result<T> {
    fail(
        &e.loc,
        format!("E1341: {}: {func}: {}", e.name, reason.as_ref()),
    )
}

impl Args<'_> {
    /// Single number `key`, or `default`.
    fn num(&self, key: &str, default: f64) -> Result<f64> {
        match self.args.iter().find(|a| a.key == key) {
            None => Ok(default),
            Some(a) if a.list || a.values.len() != 1 => {
                bad(self.e, self.func, format!("{key} needs one number"))
            }
            Some(a) => Ok(a.values[0]),
        }
    }

    /// Required single number `key`.
    fn required(&self, key: &str) -> Result<f64> {
        if self.args.iter().any(|a| a.key == key) {
            self.num(key, 0.0)
        } else {
            bad(self.e, self.func, format!("{key} missing"))
        }
    }

    /// List `key` (empty when absent), in groups of `n`.
    fn list(&self, key: &str, n: usize, what: &str) -> Result<Vec<f64>> {
        match self.args.iter().find(|a| a.key == key) {
            None => Ok(Vec::new()),
            Some(a) if a.values.len() % n != 0 || a.values.is_empty() => bad(
                self.e,
                self.func,
                format!("{key} needs groups of {n} numbers ({what})"),
            ),
            Some(a) => Ok(a.values.clone()),
        }
    }

    /// A value that must be positive.
    fn positive(&self, key: &str, v: f64) -> Result<f64> {
        if v > 0.0 {
            Ok(v)
        } else {
            bad(self.e, self.func, format!("{key} must be positive"))
        }
    }

    /// A value that must not be negative.
    fn non_negative(&self, key: &str, v: f64) -> Result<f64> {
        if v >= 0.0 {
            Ok(v)
        } else {
            bad(self.e, self.func, format!("{key} must not be negative"))
        }
    }
}

/// Keys allowed per function.
fn known_keys(func: &str) -> &'static [&'static str] {
    match func {
        "mains" => &["rms", "f", "phase", "harm", "dips"],
        "eft" => &["level", "rep", "burst", "period", "delay"],
        "surge" => &["level", "scale", "delay"],
        "esd" => &["level", "delay"],
        "rfam" => &["level", "f", "fm", "depth", "delay"],
        "wifi" => &["amp", "burst", "duty", "rise", "delay"],
        _ => &["seed", "ton", "toff", "low", "high"],
    }
}

/// Defined test levels (V, absolute values) of the standards.
fn standard_levels(func: &str) -> Option<(&'static [f64], &'static str)> {
    match func {
        // IEC 61000-4-4 levels 1 to 4, power and signal ports.
        "eft" => Some((&[250.0, 500.0, 1000.0, 2000.0, 4000.0], "IEC 61000-4-4")),
        // IEC 61000-4-5 levels 1 to 4.
        "surge" => Some((&[500.0, 1000.0, 2000.0, 4000.0], "IEC 61000-4-5")),
        // IEC 61000-4-2 contact discharge levels 1 to 4.
        "esd" => Some((&[2000.0, 4000.0, 6000.0, 8000.0], "IEC 61000-4-2")),
        // IEC 61000-4-6 levels 1 to 3 (RMS EMF).
        "rfam" => Some((&[1.0, 3.0, 10.0], "IEC 61000-4-6")),
        _ => None,
    }
}

/// Most toggles a `telegraph` source may have up to the `.tran` stop time (LoHuWiKa#129).
/// Each toggle is 2 trace points of 16 bytes: the limit caps the trace at about 32 MB.
/// The waveform is built before the run, so without a limit `ton=1n toff=1n` with
/// `.tran 1n 1` would allocate about 2e9 points.
const TELEGRAPH_MAX_TOGGLES: usize = 1_000_000;

/// Toggle times of a `telegraph` source: start of each edge, below `stop`. Holds are
/// exponentially distributed around `ton` / `toff` (starting off), at least `2 * edge`.
fn telegraph_toggles(
    seed: u64,
    ton: f64,
    toff: f64,
    edge: f64,
    stop: f64,
) -> impl Iterator<Item = f64> {
    let mut rng = Random::new(seed);
    let mut t = 0.0;
    let mut on = false;
    std::iter::from_fn(move || {
        let mean = if on { ton } else { toff };
        let hold = rng.exponential(mean).max(2.0 * edge);
        t += hold;
        if t >= stop {
            return None;
        }
        let at = t;
        t += edge;
        on = !on;
        Some(at)
    })
}

impl Importer<'_> {
    /// `key=value` arguments of `func` in parentheses from `args[*i]` on.
    fn keyword_args<'e>(e: &'e FlatElement, func: &'static str, i: &mut usize) -> Result<Args<'e>> {
        let a = &e.args;
        if a.get(*i).map(String::as_str) != Some("(") {
            return bad(e, func, "arguments must be key=value pairs in parentheses");
        }
        *i += 1;
        let known = known_keys(func);
        let mut out: Vec<Arg> = Vec::new();
        loop {
            let Some(key) = a.get(*i) else {
                return fail(&e.loc, format!("{}: missing ')' after {func}(", e.name));
            };
            if key == ")" {
                *i += 1;
                break;
            }
            if a.get(*i + 1).map(String::as_str) != Some("=") {
                return bad(e, func, format!("expected key=value, found '{key}'"));
            }
            if !known.contains(&key.as_str()) {
                return bad(
                    e,
                    func,
                    format!("unknown parameter '{key}'; known: {}", known.join(", ")),
                );
            }
            if out.iter().any(|x| &x.key == key) {
                return bad(e, func, format!("{key} given twice"));
            }
            *i += 2;
            let mut values = Vec::new();
            let list = a.get(*i).map(String::as_str) == Some("(");
            if list {
                *i += 1;
                while *i < a.len() && a[*i] != ")" {
                    values.push(number(&e.loc, &format!("{} {func} {key}", e.name), &a[*i])?);
                    *i += 1;
                }
                if *i >= a.len() {
                    return fail(&e.loc, format!("{}: missing ')' after {func}(", e.name));
                }
                *i += 1;
            } else {
                let Some(tok) = a.get(*i) else {
                    return bad(e, func, format!("{key} needs a value"));
                };
                values.push(number(&e.loc, &format!("{} {func} {key}", e.name), tok)?);
                *i += 1;
            }
            out.push(Arg {
                key: key.clone(),
                values,
                list,
            });
        }
        Ok(Args { e, func, args: out })
    }

    /// Parse interference function `func` at `args[*i]` (after the name) into `w`.
    pub(super) fn interference(
        &mut self,
        e: &FlatElement,
        func: &str,
        i: &mut usize,
        w: &mut Waveform,
    ) -> Result<()> {
        let func: &'static str = FUNCTIONS
            .iter()
            .find(|f| **f == func)
            .copied()
            .unwrap_or("mains");
        let p = Self::keyword_args(e, func, i)?;
        let special = match func {
            "mains" => Self::mains(&p)?,
            "eft" => {
                let rep = p.positive("rep", p.num("rep", 5e3)?)?;
                let burst = p.positive("burst", p.num("burst", EFT_PULSES_PER_BURST / rep)?)?;
                let period = p.num("period", EFT_BURST_PERIOD)?;
                if period < burst {
                    return bad(e, func, "period must not be shorter than burst");
                }
                Interference::Eft {
                    level: p.required("level")?,
                    rep,
                    burst,
                    period,
                    delay: p.non_negative("delay", p.num("delay", 0.0)?)?,
                }
            }
            "surge" => Interference::Surge {
                level: p.required("level")?,
                scale: p.num("scale", 1.0)?,
                delay: p.non_negative("delay", p.num("delay", 0.0)?)?,
            },
            "esd" => Interference::Esd {
                level: p.required("level")?,
                delay: p.non_negative("delay", p.num("delay", 0.0)?)?,
            },
            "rfam" => {
                let depth = p.num("depth", 0.8)?;
                if !(0.0..=1.0).contains(&depth) {
                    return bad(e, func, "depth must lie between 0 and 1");
                }
                Interference::RfAm {
                    level: p.required("level")?,
                    freq: p.positive("f", p.required("f")?)?,
                    fm: p.non_negative("fm", p.num("fm", 1e3)?)?,
                    depth,
                    delay: p.non_negative("delay", p.num("delay", 0.0)?)?,
                }
            }
            "wifi" => {
                let duty = p.num("duty", 30.0)?;
                if !(0.0..=100.0).contains(&duty) {
                    return bad(e, func, "duty must lie between 0 and 100 %");
                }
                let burst = p.positive("burst", p.num("burst", 1e-3)?)?;
                let rise = p.non_negative("rise", p.num("rise", 1e-6)?)?;
                if duty > 0.0 && duty < 100.0 && burst + rise > burst / (duty / 100.0) {
                    return bad(e, func, "burst plus rise must fit into one period");
                }
                Interference::Wifi {
                    amp: p.num("amp", WIFI_AMP)?,
                    burst,
                    duty: duty / 100.0,
                    rise,
                    delay: p.non_negative("delay", p.num("delay", 0.0)?)?,
                }
            }
            _ => return self.telegraph(&p, w),
        };
        self.level_notice(e, &special);
        self.step_notice(e, &special);
        w.special = Some(special);
        Ok(())
    }

    /// `mains(rms= f= phase= harm=(order % phase ...) dips=(start duration residual% ...))`.
    fn mains(p: &Args<'_>) -> Result<Interference> {
        let e = p.e;
        let h = p.list("harm", 3, "order, % of fundamental, phase in degrees")?;
        let mut harmonics = Vec::new();
        let mut sum = 0.0;
        for c in h.chunks(3) {
            if c[0] < 2.0 || c[0] != c[0].floor() {
                return bad(
                    e,
                    "mains",
                    format!(
                        "harmonic order {} must be an integer of at least 2",
                        format_g6(c[0])
                    ),
                );
            }
            if c[1] < 0.0 {
                return bad(e, "mains", "harmonic amplitude must not be negative");
            }
            sum += c[1];
            harmonics.push(Harmonic {
                order: c[0],
                percent: c[1],
                phase: c[2],
            });
        }
        if sum > 100.0 {
            return fail(
                &e.loc,
                format!(
                    "E1340: {}: harmonics sum {} % exceeds 100 %",
                    e.name,
                    format_g6(sum)
                ),
            );
        }
        let d = p.list(
            "dips",
            3,
            "start in s, duration in s, residual voltage in %",
        )?;
        let mut dips: Vec<Dip> = Vec::new();
        for c in d.chunks(3) {
            if c[0] < 0.0 || c[1] <= 0.0 || !(0.0..=100.0).contains(&c[2]) {
                return bad(
                    e,
                    "mains",
                    "dip needs start >= 0, duration > 0 and residual 0 to 100 %",
                );
            }
            dips.push(Dip {
                start: c[0],
                duration: c[1],
                residual: c[2],
            });
        }
        dips.sort_by(|a, b| a.start.total_cmp(&b.start));
        for pair in dips.windows(2) {
            if pair[1].start < pair[0].start + pair[0].duration {
                return bad(e, "mains", "dips must not overlap");
            }
        }
        Ok(Interference::Mains {
            rms: p.positive("rms", p.num("rms", MAINS_RMS)?)?,
            freq: p.positive("f", p.num("f", 50.0)?)?,
            phase: p.num("phase", 0.0)?,
            harmonics,
            dips,
        })
    }

    /// `telegraph(seed= ton= toff= low= high=)`: random switching between `low` and `high`
    /// with exponentially distributed times (means `ton`, `toff`), as a PWL trace up to the
    /// `.tran` stop time. Starts at `low`.
    fn telegraph(&mut self, p: &Args<'_>, w: &mut Waveform) -> Result<()> {
        let seed = p.num("seed", 1.0)?;
        if seed < 0.0 || seed != seed.floor() {
            return bad(p.e, "telegraph", "seed must be a non-negative integer");
        }
        let ton = p.positive("ton", p.required("ton")?)?;
        let toff = p.positive("toff", p.required("toff")?)?;
        let low = p.num("low", TELEGRAPH_LOW)?;
        let high = p.num("high", TELEGRAPH_HIGH)?;
        // Edges take 1 % of the shorter mean time, at most 1 us.
        let edge = (0.01 * ton.min(toff)).min(1e-6);
        let stop = self.tran.stop;
        let toggles = || telegraph_toggles(seed as u64, ton, toff, edge, stop);
        // Count first (no allocation), then build (LoHuWiKa#129).
        if toggles().take(TELEGRAPH_MAX_TOGGLES + 1).count() > TELEGRAPH_MAX_TOGGLES {
            // Mean time per toggle: half a period plus the edge.
            let expected = (stop / (0.5 * (ton + toff) + edge)).round();
            let expected = expected.max((TELEGRAPH_MAX_TOGGLES + 1) as f64);
            return bad(
                p.e,
                "telegraph",
                format!(
                    "more than {TELEGRAPH_MAX_TOGGLES} toggles up to the .tran stop time \
                     (expected about {expected:.0}); use longer ton and toff or a shorter .tran"
                ),
            );
        }
        w.trace.push(WavePoint {
            time: 0.0,
            volts: low,
        });
        if self.opt.open_end {
            self.sim
                .notices
                .push(super::random_ends(&p.e.loc, &p.e.name));
        }
        let mut on = false;
        for t in toggles() {
            let (from, to) = if on { (high, low) } else { (low, high) };
            w.trace.push(WavePoint {
                time: t,
                volts: from,
            });
            w.trace.push(WavePoint {
                time: t + edge,
                volts: to,
            });
            on = !on;
        }
        Ok(())
    }

    /// Notice when the test level is not one of the levels of the standard.
    fn level_notice(&mut self, e: &FlatElement, s: &Interference) {
        let (level, func) = match s {
            Interference::Eft { level, .. } => (*level, "eft"),
            Interference::Surge { level, .. } => (*level, "surge"),
            Interference::Esd { level, .. } => (*level, "esd"),
            Interference::RfAm { level, .. } => (*level, "rfam"),
            _ => return,
        };
        let Some((levels, standard)) = standard_levels(func) else {
            return;
        };
        let v = level.abs();
        if !levels.iter().any(|l| (v - l).abs() <= 1e-9 * l) {
            self.sim.notices.push(Diagnostic::new(
                &e.loc,
                format!(
                    "{}: level {} V outside {standard} levels",
                    e.name,
                    format_g6(v)
                ),
            ));
        }
    }

    /// Notice when the `.tran` maximum step is too large for the source's rise time; the
    /// solver limits the step near the pulses (see [`Interference::step_limit`]).
    fn step_notice(&mut self, e: &FlatElement, s: &Interference) {
        let fine = s.fine_step();
        if !self.tran.present || !fine.is_finite() || self.tran.max_step <= fine {
            return;
        }
        self.sim.notices.push(Diagnostic::new(
            &e.loc,
            format!(
                "{}: max step {} too large for rise time {}; reduced",
                e.name,
                format_g6(self.tran.max_step),
                format_g6(s.rise_time())
            ),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{import, problem};
    use super::*;

    fn source(call: &str) -> String {
        format!("V1 a 0 {call}\nR1 a 0 1k\n.tran 1u 1m")
    }

    fn refused(call: &str) -> String {
        problem(&source(call)).1
    }

    #[test]
    fn a_value_at_the_edge_of_its_range_is_taken() {
        for call in [
            "eft(level=250 burst=1m period=1m)",
            "rfam(level=1 f=1meg depth=1)",
            "rfam(level=1 f=1meg depth=0 fm=0)",
            "wifi(duty=100)",
            "wifi(duty=50 burst=1m rise=1m)",
            "mains(dips=(0 1m 0 1m 1m 100))",
            "telegraph(seed=0 ton=1m toff=1m)",
        ] {
            assert!(import(&source(call)).is_ok(), "{call}");
        }
    }

    #[test]
    fn a_value_outside_its_range_is_refused() {
        for (call, func, reason) in [
            (
                "eft(level=250 burst=2m period=1m)",
                "eft",
                "period must not be shorter than burst",
            ),
            (
                "rfam(level=1 f=1meg depth=1.01)",
                "rfam",
                "depth must lie between 0 and 1",
            ),
            (
                "wifi(duty=101)",
                "wifi",
                "duty must lie between 0 and 100 %",
            ),
            // The period is 1 ms / 0.5 = 2 ms.
            (
                "wifi(duty=50 burst=1m rise=1.1m)",
                "wifi",
                "burst plus rise must fit into one period",
            ),
            (
                "mains(harm=(3 -1 0))",
                "mains",
                "harmonic amplitude must not be negative",
            ),
            (
                "mains(dips=(0 0 50))",
                "mains",
                "dip needs start >= 0, duration > 0 and residual 0 to 100 %",
            ),
            (
                "telegraph(seed=1.5 ton=1 toff=1)",
                "telegraph",
                "seed must be a non-negative integer",
            ),
        ] {
            let want = format!("E1341: v1: {func}: {reason}");
            assert_eq!(refused(call), want, "{call}");
        }
    }

    #[test]
    fn an_argument_is_one_key_with_the_right_number_of_values() {
        for (call, reason) in [
            ("esd(level)", "expected key=value, found 'level'"),
            ("esd(level=(1 2))", "level needs one number"),
            ("esd(delay=0)", "level missing"),
        ] {
            assert_eq!(refused(call), format!("E1341: v1: esd: {reason}"), "{call}");
        }
    }

    #[test]
    fn a_telegraph_edge_holds_for_at_least_two_edges() {
        // Mean times far below the edge: every hold is 2 edges and the edge follows it.
        let times: Vec<f64> = telegraph_toggles(1, 1e-12, 1e-12, 1.0, 10.0).collect();
        assert_eq!(times, [2.0, 5.0, 8.0]);
        // A toggle exactly at the stop is none.
        assert_eq!(telegraph_toggles(1, 1e-12, 1e-12, 1.0, 8.0).count(), 2);
    }
}
