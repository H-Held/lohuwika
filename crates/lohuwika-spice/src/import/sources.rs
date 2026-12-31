// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Source waveforms of V and I elements: DC, AC (for `.ac`), PULSE, SIN, PWL and the interference
//! functions of [`super::interference`].

use lohuwika_core::sim::circuit::{WavePoint, Waveform};

use super::diagnostic::{fail, Diagnostic, Result};
use super::values::number;
use super::Importer;
use crate::expr::parse_spice_number;
use crate::netlist::FlatElement;

impl Importer<'_> {
    /// Numbers of a source function `fn` from `args[*i]` on: in parentheses, or bare until
    /// the next keyword. Advances `i` past them.
    fn function_args(e: &FlatElement, func: &str, i: &mut usize) -> Result<Vec<f64>> {
        let a = &e.args;
        let mut v = Vec::new();
        if a.get(*i).map(String::as_str) == Some("(") {
            *i += 1;
            while *i < a.len() && a[*i] != ")" {
                v.push(number(&e.loc, &format!("{} {func}", e.name), &a[*i])?);
                *i += 1;
            }
            if *i >= a.len() {
                return fail(&e.loc, format!("{}: missing ')' after {func}(", e.name));
            }
            *i += 1;
        } else {
            while *i < a.len() && parse_spice_number(&a[*i]).is_some() {
                v.push(number(&e.loc, &format!("{} {func}", e.name), &a[*i])?);
                *i += 1;
            }
        }
        Ok(v)
    }

    /// Waveform of an independent V or I source.
    pub(super) fn waveform(&mut self, e: &FlatElement) -> Result<Waveform> {
        let mut w = Waveform::default();
        let mut dc: Option<f64> = None;
        let mut shaped = false;
        let mut driven = None;
        let a = &e.args;
        let mut i = 0;
        if a.is_empty() {
            return fail(&e.loc, format!("{}: value missing", e.name));
        }
        while i < a.len() {
            let tok = a[i].as_str();
            if tok == "dc" {
                i += 1;
                if i >= a.len() {
                    return fail(&e.loc, format!("{}: value missing after dc", e.name));
                }
                dc = Some(number(&e.loc, &e.name, &a[i])?);
                i += 1;
            } else if tok == "ac" {
                i += 1;
                if self.sim.ac.is_some() || self.sim.noise.is_some() || self.sim.pz.is_some() {
                    // `V1 in 0 ac 1` alone has the DC value 0.
                    driven = Some(super::ac::stimulus(e, &mut i)?);
                    continue;
                }
                for _ in 0..2 {
                    if i < a.len() && parse_spice_number(&a[i]).is_some() {
                        i += 1;
                    }
                }
                self.sim.warnings.push(Diagnostic::new(
                    &e.loc,
                    format!("{}: ac specification ignored (transient only)", e.name),
                ));
            } else if tok == "pulse" || tok == "sin" || tok == "pwl" {
                if shaped {
                    return fail(&e.loc, format!("{}: more than one source function", e.name));
                }
                shaped = true;
                i += 1;
                let args = Self::function_args(e, tok, &mut i)?;
                match tok {
                    "pulse" => self.pulse(e, &args, &mut w)?,
                    "sin" => self.sine(e, &args, &mut w)?,
                    _ => self.pwl(e, &args, &mut w)?,
                }
            } else if super::interference::FUNCTIONS.contains(&tok) {
                if shaped {
                    return fail(&e.loc, format!("{}: more than one source function", e.name));
                }
                shaped = true;
                i += 1;
                self.interference(e, tok, &mut i, &mut w)?;
            } else if matches!(tok, "exp" | "sffm" | "am" | "trnoise" | "trrandom") {
                return fail(
                    &e.loc,
                    format!("{}: source function {tok} is not supported", e.name),
                );
            } else if dc.is_none() && !shaped && parse_spice_number(tok).is_some() {
                dc = Some(number(&e.loc, &e.name, tok)?);
                i += 1;
            } else {
                if tok == "(" || tok == ")" {
                    return fail(&e.loc, format!("{}: unexpected '{tok}'", e.name));
                }
                if parse_spice_number(tok).is_none() {
                    return fail(&e.loc, format!("{}: invalid number '{tok}'", e.name));
                }
                return fail(&e.loc, format!("{}: unexpected argument '{tok}'", e.name));
            }
        }
        // As with `dc`, the last value counts.
        if let Some(value) = driven {
            self.drive(e, value);
        }
        if !shaped {
            match dc {
                Some(v) => w.high = v,
                None if driven.is_some() => {}
                None => return fail(&e.loc, format!("{}: value missing", e.name)),
            }
        }
        Ok(w)
    }

    /// `PULSE(v1 v2 [td [tr [tf [pw [per [np]]]]]])` with ngspice defaults.
    fn pulse(&mut self, e: &FlatElement, a: &[f64], w: &mut Waveform) -> Result<()> {
        if a.len() < 2 || a.len() > 8 {
            return fail(
                &e.loc,
                format!(
                    "{}: pulse expects 2 to 8 values (v1 v2 td tr tf pw per np)",
                    e.name
                ),
            );
        }
        let step = self.tran.step;
        // Without an end: later than any run, but a number that still adds.
        let stop = if self.opt.open_end {
            1e9
        } else {
            self.tran.stop
        };
        w.pulse = true;
        w.low = a[0];
        w.high = a[1];
        w.delay = a.get(2).copied().unwrap_or(0.0);
        w.rise = match a.get(3) {
            Some(&v) if v > 0.0 => v,
            _ => step,
        };
        w.fall = match a.get(4) {
            Some(&v) if v > 0.0 => v,
            _ => step,
        };
        w.on = a.get(5).copied().unwrap_or(stop);
        w.period = match a.get(6) {
            Some(&v) if v > 0.0 => v,
            _ => {
                if w.low != w.high {
                    self.no_period.push((e.loc.clone(), e.name.clone()));
                }
                cpp_max(stop, w.rise + w.on + w.fall)
            }
        };
        if let Some(&n) = a.get(7) {
            if n < 0.0 || n != n.floor() {
                return fail(
                    &e.loc,
                    format!("{}: pulse count must be a non-negative integer", e.name),
                );
            }
            w.cycles = n as i64;
        }
        if w.delay < 0.0 || w.on < 0.0 || w.rise + w.on + w.fall > w.period {
            return fail(
                &e.loc,
                format!(
                    "{}: invalid pulse timing (tr + pw + tf must not exceed per)",
                    e.name
                ),
            );
        }
        Ok(())
    }

    /// `SIN(vo va [freq [td [theta [phase]]]])` with ngspice defaults.
    fn sine(&mut self, e: &FlatElement, a: &[f64], w: &mut Waveform) -> Result<()> {
        if a.len() < 2 || a.len() > 6 {
            return fail(
                &e.loc,
                format!(
                    "{}: sin expects 2 to 6 values (vo va freq td theta phase)",
                    e.name
                ),
            );
        }
        if let (None, Some(hb)) = (a.get(2), &self.sim.hb) {
            // It would get the end time of a transient, as a pulse without a period.
            let (name, hz) = (&e.name, hb.setup.hz);
            let text = format!(
                "E1153: source {name} does not repeat with {hz} Hz: the sine has no frequency"
            );
            return fail(&e.loc, text);
        }
        w.sine = true;
        w.low = a[0];
        w.high = a[1];
        w.freq = a.get(2).copied().unwrap_or(1.0 / self.tran.stop);
        w.delay = a.get(3).copied().unwrap_or(0.0);
        w.damping = a.get(4).copied().unwrap_or(0.0);
        w.phase = a.get(5).copied().unwrap_or(0.0);
        if w.delay < 0.0 || w.freq < 0.0 {
            return fail(
                &e.loc,
                format!("{}: sin frequency and delay must not be negative", e.name),
            );
        }
        Ok(())
    }

    /// `PWL(t1 v1 t2 v2 ...)`.
    fn pwl(&mut self, e: &FlatElement, a: &[f64], w: &mut Waveform) -> Result<()> {
        if a.len() < 2 || a.len() % 2 != 0 {
            return fail(
                &e.loc,
                format!("{}: pwl expects pairs of time and value", e.name),
            );
        }
        for k in (0..a.len()).step_by(2) {
            if a[k] < 0.0 || (k > 0 && a[k] < a[k - 2]) {
                return fail(
                    &e.loc,
                    format!(
                        "{}: pwl times must be non-negative and non-decreasing",
                        e.name
                    ),
                );
            }
            w.trace.push(WavePoint {
                time: a[k],
                volts: a[k + 1],
            });
        }
        Ok(())
    }
}

/// `std::max(a, b)` of the C++ importer: returns `b` unless `a < b`.
fn cpp_max(a: f64, b: f64) -> f64 {
    if a < b {
        b
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{import, problem};

    fn source(value: &str) -> String {
        format!("V1 a 0 {value}\nR1 a 0 1k\n.tran 1u 1m")
    }

    fn refused(value: &str) -> String {
        let (line, message) = problem(&source(value));
        assert_eq!(line, 2, "{value}");
        message
    }

    #[test]
    fn a_source_has_one_value_and_one_shape() {
        assert!(import(&source("dc 1 sin(0 1 1k)")).is_ok());
        for (value, want) in [
            ("dc", "v1: value missing after dc"),
            ("sin(0 1) pwl(0 0)", "v1: more than one source function"),
            (
                "sin(0 1) esd(level=2000)",
                "v1: more than one source function",
            ),
            ("1 2", "v1: unexpected argument '2'"),
        ] {
            assert_eq!(refused(value), want, "{value}");
        }
    }

    #[test]
    fn a_pulse_must_fit_into_its_period() {
        // tr + pw + tf = 1 + 2 + 1 = 4 u: a period of 4 u fits, 3.9 u does not.
        assert!(import(&source("pulse(0 1 0 1u 1u 2u 4u)")).is_ok());
        assert_eq!(
            refused("pulse(0 1 0 1u 1u 2u 3.9u)"),
            "v1: invalid pulse timing (tr + pw + tf must not exceed per)"
        );
        for count in ["-1", "1.5"] {
            assert_eq!(
                refused(&format!("pulse(0 1 0 1u 1u 2u 4u {count})")),
                "v1: pulse count must be a non-negative integer",
                "{count}"
            );
        }
    }

    #[test]
    fn a_sine_refuses_negative_frequency_delay_and_seven_values() {
        for value in ["sin(0 1 -1k)", "sin(0 1 1k -1u)"] {
            assert_eq!(
                refused(value),
                "v1: sin frequency and delay must not be negative",
                "{value}"
            );
        }
        assert_eq!(
            refused("sin(0 1 1 1 1 1 1)"),
            "v1: sin expects 2 to 6 values (vo va freq td theta phase)"
        );
    }

    #[test]
    fn pwl_takes_pairs_with_times_that_do_not_fall() {
        assert!(import(&source("pwl(0 0 1u 1 1u 2)")).is_ok());
        for value in ["pwl(0 0 1u)", "pwl(0)"] {
            assert_eq!(
                refused(value),
                "v1: pwl expects pairs of time and value",
                "{value}"
            );
        }
        for value in ["pwl(-1u 0 0 1)", "pwl(0 0 2u 1 1u 2)"] {
            assert_eq!(
                refused(value),
                "v1: pwl times must be non-negative and non-decreasing",
                "{value}"
            );
        }
    }
}
