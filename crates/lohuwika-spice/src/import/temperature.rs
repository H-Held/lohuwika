// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Circuit temperature `.temp` / `--temp` and the values of the devices at it (LoHuWiKa#218).
//! Formulas, sources and limits: `docs/api/temperature.md`.
//!
//! At 27 degC every factor here is exactly 1 and every shift exactly 0: the results keep their
//! bits.

use lohuwika_core::sim::circuit::{BOLTZMANN, ELECTRON_CHARGE, NOISE_KELVIN};
use lohuwika_math::{exp, ln};

use super::diagnostic::{fail, Diagnostic, Result};
use super::elements::{is_vdmos, THERMAL_VOLTAGE};
use super::sweep::DcTarget;
use super::values::number;
use super::Importer;
use crate::netlist::{Directive, SourceLoc};
use crate::parts::Plan;

/// Circuit temperature without `.temp`, and default of `tnom`, in degC.
pub const NOMINAL_CELSIUS: f64 = 27.0;
/// 0 K in degC.
pub const ABSOLUTE_ZERO: f64 = -273.15;

/// Default of the diode parameter `eg` in eV.
pub(crate) const EG: f64 = 1.11;
/// Default of the diode parameter `xti`.
pub(crate) const XTI: f64 = 3.0;
/// Default of the MOSFET parameter `phi` in V.
pub(crate) const PHI: f64 = 0.6;

/// Most names in a notice.
const SHOWN: usize = 10;

/// E0510 for a temperature without a physical meaning.
#[must_use]
pub fn temperature_problem(celsius: f64) -> Option<String> {
    (celsius <= ABSOLUTE_ZERO).then(|| format!("temperature below absolute zero: {celsius}"))
}

/// Keys of a resistor after its value.
pub(crate) const RESISTOR_KEYS: [&str; 3] = ["tc1", "tc2", "tnom"];

/// The words `args` of a resistor go on with one of [`RESISTOR_KEYS`] after the value.
pub(crate) fn has_resistor_keys(args: &[String]) -> bool {
    matches!(args, [_, key, eq, ..] if eq == "=" && RESISTOR_KEYS.contains(&key.as_str()))
}

/// Band gap of silicon in eV at `kelvin`.
fn band_gap(kelvin: f64) -> f64 {
    1.16 - 7.02e-4 * kelvin * kelvin / (kelvin + 1108.0)
}

/// A temperature in degC.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Celsius(pub f64);

impl Default for Celsius {
    fn default() -> Self {
        Self(NOMINAL_CELSIUS)
    }
}

impl Celsius {
    pub(crate) fn kelvin(self) -> f64 {
        NOISE_KELVIN + (self.0 - NOMINAL_CELSIUS)
    }

    /// `T / Tnom`, exactly 1 at `tnom`.
    fn ratio(self, tnom: Self) -> f64 {
        1.0 + (self.0 - tnom.0) / tnom.kelvin()
    }

    /// Thermal voltage of the diode, tied to the fixed value at 27 degC.
    pub(crate) fn thermal_voltage(self) -> f64 {
        THERMAL_VOLTAGE * self.ratio(Self::default())
    }

    /// `R(T) / R(tnom)`.
    pub(crate) fn resistance(self, tc1: f64, tc2: f64, tnom: Self) -> f64 {
        let d = self.0 - tnom.0;
        1.0 + tc1 * d + tc2 * d * d
    }

    /// `Is(T) / Is(tnom)` of a diode.
    pub(crate) fn diode_current(self, n: f64, eg: f64, xti: f64, tnom: Self) -> f64 {
        let r = self.ratio(tnom);
        exp((r - 1.0) * eg / (n * self.thermal_voltage()) + xti / n * ln(r))
    }

    /// `k T / q` in V, with the constants of the noise analysis.
    fn volts(self) -> f64 {
        BOLTZMANN * self.kelvin() / ELECTRON_CHARGE
    }

    /// `kp(T) / kp(tnom)` of a MOSFET.
    pub(crate) fn transconductance(self, tnom: Self) -> f64 {
        let r = self.ratio(tnom);
        1.0 / (r * r.sqrt())
    }

    /// `vto(T) - vto(tnom)` of a MOSFET without body effect.
    pub(crate) fn threshold_shift(self, phi: f64, pmos: bool, tnom: Self) -> f64 {
        let r = self.ratio(tnom);
        let (old, new) = (band_gap(tnom.kelvin()), band_gap(self.kelvin()));
        // phi(T) - phi, with the terms that cancel at tnom together.
        let phi = (phi - old) * (r - 1.0) - 3.0 * self.volts() * ln(r) + (new - old);
        let sign = if pmos { -1.0 } else { 1.0 };
        0.5 * (old - new) + sign * 0.5 * phi
    }

    /// `is(T) / is(27 degC)` of the body diode of a MOSFET.
    pub(crate) fn body_current(self) -> f64 {
        let nominal = Self::default();
        let r = self.ratio(nominal);
        let (old, new) = (band_gap(nominal.kelvin()), band_gap(self.kelvin()));
        exp((old * (r - 1.0) + (old - new)) / self.volts())
    }
}

/// `a, b, c`, long lists cut.
fn list(names: &[String]) -> String {
    let shown = names[..names.len().min(SHOWN)].join(", ");
    match names.len().checked_sub(SHOWN) {
        Some(more) if more > 0 => format!("{shown} and {more} more"),
        _ => shown,
    }
}

impl Importer<'_> {
    /// `tnom` of an element or model.
    pub(super) fn tnom(loc: &SourceLoc, name: &str, celsius: Option<&f64>) -> Result<Celsius> {
        let tnom = celsius.map_or(Celsius::default(), |&c| Celsius(c));
        if let Some(text) = temperature_problem(tnom.0) {
            return fail(loc, format!("E0510: {name}: tnom: {text}"));
        }
        Ok(tnom)
    }

    /// Check the `.temp` lines and take the temperature the netlist was flattened with.
    pub(super) fn temperature_lines(&mut self, lines: &[&Directive]) -> Result<()> {
        if let [first, second, ..] = lines {
            let (a, b) = (first.loc.line, second.loc.line);
            let text = format!("E0511: .temp given twice (line {a}, line {b})");
            return fail(&second.loc, text);
        }
        let given = self.opt.temperature.or(self.net.temperature);
        let given = given.unwrap_or(NOMINAL_CELSIUS);
        if let Some(d) = lines.first() {
            let [_, celsius] = d.tokens.as_slice() else {
                return fail(&d.loc, ".temp: expected one temperature in degC");
            };
            let celsius = number(&d.loc, ".temp", celsius)?;
            if let Some(text) = temperature_problem(celsius) {
                return fail(&d.loc, format!("E0510: {text}"));
            }
            self.temperature_at = Some((d.loc.clone(), celsius));
        }
        if let Some(text) = temperature_problem(given) {
            let loc = SourceLoc {
                file: self.net.files.first().cloned().unwrap_or_default(),
                ..SourceLoc::default()
            };
            return fail(&loc, format!("E0510: {text}"));
        }
        self.sim.temperature = given;
        self.sim.circuit.set_temperature(given);
        Ok(())
    }

    /// What does not follow the temperature: notices, unless it is 27 degC.
    pub(super) fn temperature_notices(&mut self, plan: Option<&Plan>) {
        let swept = (self.sim.dc.as_ref())
            .filter(|dc| dc.axes.iter().any(|a| a.target == DcTarget::Temp))
            .map(|dc| dc.loc.clone());
        let away = self.sim.temperature != NOMINAL_CELSIUS;
        let line = self.temperature_at.clone();
        // The value of `.temp` when `--temp` or a sweep is taken instead.
        let unused = line.as_ref().is_some_and(|l| l.1 != self.sim.temperature);
        if !away && !unused && swept.is_none() {
            return;
        }
        let loc = swept.clone().or(line.map(|l| l.0));
        let loc = loc.unwrap_or_else(|| SourceLoc {
            file: self.net.files.first().cloned().unwrap_or_default(),
            ..SourceLoc::default()
        });
        let mut texts = Vec::new();
        if swept.is_some() {
            if away || unused {
                texts.push(".dc temp sets the temperature, not .temp or --temp".to_owned());
            }
        } else if unused {
            texts.push(".temp is not used, --temp sets the temperature".to_owned());
        }
        if away || swept.is_some() {
            self.without_temperature(plan, &mut texts);
        }
        let texts = texts.iter().map(|t| Diagnostic::new(&loc, t));
        self.sim.temperature_notices = texts.collect();
    }

    /// Texts about the devices and drives that do not follow the temperature.
    fn without_temperature(&self, plan: Option<&Plan>, texts: &mut Vec<String>) {
        let elements = self.net.elements.iter();
        let mut fixed: Vec<String> = elements
            .filter(|e| matches!(e.kind, 'q' | 's') || is_vdmos(self.net, e))
            .map(|e| format!("{} ({})", e.name, e.model))
            .collect();
        fixed.extend(plan.iter().flat_map(|p| p.without_temperature.clone()));
        if !fixed.is_empty() {
            texts.push(format!("the temperature has no effect on {}", list(&fixed)));
        }
        if let Some(plan) = plan.filter(|p| !p.own_temperature.is_empty()) {
            texts.push(format!(
                "these drives do not follow the circuit temperature, set them with .stim: {}",
                list(&plan.own_temperature)
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_changes_at_27_degrees() {
        let t = Celsius::default();
        assert_eq!(t.kelvin().to_bits(), 300.15_f64.to_bits());
        assert_eq!(t.thermal_voltage().to_bits(), THERMAL_VOLTAGE.to_bits());
        assert_eq!(t.resistance(1e-3, 1e-6, t), 1.0);
        assert_eq!(t.diode_current(1.7, EG, XTI, t), 1.0);
        assert_eq!(t.transconductance(t), 1.0);
        for pmos in [false, true] {
            assert_eq!(t.threshold_shift(PHI, pmos, t), 0.0);
        }
        assert_eq!(t.body_current(), 1.0);
        // Not at another temperature.
        assert_ne!(Celsius(28.0).thermal_voltage(), THERMAL_VOLTAGE);
    }

    #[test]
    fn long_lists_are_cut() {
        let names = |n: usize| (0..n).map(|k| format!("q{k}")).collect::<Vec<_>>();
        assert_eq!(list(&names(2)), "q0, q1");
        assert!(list(&names(10)).ends_with("q8, q9"));
        assert!(list(&names(12)).ends_with("q9 and 2 more"));
    }

    #[test]
    fn absolute_zero_itself_is_no_temperature() {
        assert_eq!(temperature_problem(-273.14), None);
        let text = "temperature below absolute zero: -273.15";
        assert_eq!(temperature_problem(ABSOLUTE_ZERO).as_deref(), Some(text));
    }

    #[test]
    fn only_a_known_key_after_the_value_counts_for_a_resistor() {
        let has = |args: &str| {
            let args: Vec<String> = args.split(' ').map(str::to_owned).collect();
            has_resistor_keys(&args)
        };
        assert!(has("1k tc1 = 1"));
        for args in ["tc1 = 1", "1k tc3 = 1", "1k tc1 1", "1k"] {
            assert!(!has(args), "{args}");
        }
    }
}
