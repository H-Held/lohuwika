// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[thermal]`, `[[heat_source]]` and `[[fixed_temperature]]` of `lohuwika-layout.toml`
//! (LoHuWiKa#037). Format: `docs/api/layout.md`.

use std::path::Path;

use lohuwika_libformat::toml::Table;

use super::{ABSOLUTE_ZERO_C, MAX_C};
use crate::board::Board;
use crate::config::{
    invalid, number, only_keys, point, positive, req_str, unknown, unknown_key, DcPlace,
};
use crate::LayoutError;

/// `[[heat_source]]`: loss of a part, spread over the area of its footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatSource {
    pub reference: String,
    pub power_w: f64,
}

/// `[[fixed_temperature]]`: a heat sink or a screw that holds its place at one temperature.
#[derive(Clone, Debug, PartialEq)]
pub struct FixedTemperature {
    pub name: String,
    pub place: DcPlace,
    /// `None`: ambient.
    pub temperature_c: Option<f64>,
}

/// `[thermal]` and its lists. The defaults are assumed values, typical for FR4.
#[derive(Clone, Debug, PartialEq)]
pub struct ThermalConfig {
    /// Thermal conductivity, W/(m·K).
    pub k_copper: f64,
    pub k_fr4_in_plane: f64,
    pub k_fr4_through: f64,
    /// Heat capacity per volume, J/(m³·K).
    pub cv_copper: f64,
    pub cv_fr4: f64,
    /// Temperature coefficient of the copper resistance at 20 °C, 1/K.
    pub tempco: f64,
    /// Convection on both sides, W/(m²·K).
    pub h: f64,
    pub emissivity: f64,
    pub ambient_c: f64,
    /// Temperature at t = 0; `None`: ambient.
    pub start_c: Option<f64>,
    /// Time step, s.
    pub dt: f64,
    /// Time between two saved states, s; `None`: a tenth of the run.
    pub save_every: Option<f64>,
    /// Colour scale of the images; `None`: lowest to highest temperature of each image.
    pub png_range_c: Option<(f64, f64)>,
    pub heat_sources: Vec<HeatSource>,
    pub fixed: Vec<FixedTemperature>,
}

impl Default for ThermalConfig {
    fn default() -> Self {
        ThermalConfig {
            k_copper: 390.0,
            k_fr4_in_plane: 0.8,
            k_fr4_through: 0.3,
            cv_copper: 3.45e6,
            cv_fr4: 2.0e6,
            tempco: 0.00393,
            h: 10.0,
            emissivity: 0.9,
            ambient_c: 25.0,
            start_c: None,
            dt: 0.1,
            save_every: None,
            png_range_c: None,
            heat_sources: Vec::new(),
            fixed: Vec::new(),
        }
    }
}

/// A temperature the model can start from or hold.
fn is_temperature(v: f64) -> bool {
    v > ABSOLUTE_ZERO_C && v <= MAX_C
}

fn temperature(path: &Path, t: &Table, key: &str) -> Result<Option<f64>, LayoutError> {
    let v = number(path, t, key)?;
    if v.is_some_and(|v| !is_temperature(v)) {
        let what = format!("{key} must be above {ABSOLUTE_ZERO_C} and at most {MAX_C}");
        return Err(invalid(path, t.span.start.line, &what));
    }
    Ok(v)
}

impl ThermalConfig {
    pub(crate) fn settings(&mut self, path: &Path, t: &Table) -> Result<(), LayoutError> {
        for e in &t.entries {
            let line = e.key_span.start.line;
            let bad = |what: &str| invalid(path, line, &format!("{} must be {what}", e.key));
            // Where the value goes, and whether it may be 0.
            let (slot, zero) = match e.key.as_str() {
                "k_copper" => (&mut self.k_copper, true),
                "k_fr4_in_plane" => (&mut self.k_fr4_in_plane, true),
                "tempco" => (&mut self.tempco, true),
                "h" => (&mut self.h, true),
                "emissivity" => (&mut self.emissivity, true),
                "k_fr4_through" => (&mut self.k_fr4_through, false),
                "cv_copper" => (&mut self.cv_copper, false),
                "cv_fr4" => (&mut self.cv_fr4, false),
                "ambient_c" => {
                    self.ambient_c = temperature(path, t, "ambient_c")?.unwrap_or(self.ambient_c);
                    continue;
                }
                "start_c" => {
                    self.start_c = temperature(path, t, "start_c")?;
                    continue;
                }
                "dt" => {
                    let dt = number(path, t, "dt")?.unwrap_or(self.dt);
                    if dt <= 0.0 {
                        return Err(LayoutError::input("E0912", "dt must be > 0".to_owned()));
                    }
                    self.dt = dt;
                    continue;
                }
                "save_every" => {
                    self.save_every = positive(path, t, "save_every", line)?;
                    continue;
                }
                "png_range_c" => {
                    let range = point(path, t, "png_range_c", line)
                        .ok()
                        .filter(|(lo, hi)| lo < hi);
                    let range = range.ok_or_else(|| bad("[lowest, highest] in degrees"))?;
                    self.png_range_c = Some(range);
                    continue;
                }
                other => return Err(unknown_key(path, other, line)),
            };
            let ok = |v: &f64| v.is_finite() && (*v > 0.0 || zero && *v == 0.0);
            let sign = if zero { ">=" } else { ">" };
            let v = e.value.as_f64().filter(ok);
            *slot = v.ok_or_else(|| bad(&format!("a number {sign} 0")))?;
            if e.key == "emissivity" && *slot > 1.0 {
                return Err(bad("at most 1"));
            }
        }
        Ok(())
    }

    pub(crate) fn add_heat_source(&mut self, path: &Path, t: &Table) -> Result<(), LayoutError> {
        only_keys(path, t, &["ref", "power_w"])?;
        let line = t.span.start.line;
        let reference = req_str(path, t, "ref", line)?;
        let what = |why: &str| invalid(path, line, &format!("heat_source '{reference}' {why}"));
        if self.heat_sources.iter().any(|s| s.reference == reference) {
            return Err(what("given twice"));
        }
        let power_w = positive(path, t, "power_w", line)?;
        let power_w = power_w.ok_or_else(|| what("needs 'power_w'"))?;
        self.heat_sources.push(HeatSource { reference, power_w });
        Ok(())
    }

    pub(crate) fn add_fixed(&mut self, path: &Path, t: &Table) -> Result<(), LayoutError> {
        let known = ["name", "pad", "layer", "from", "to", "temperature_c"];
        only_keys(path, t, &known)?;
        let line = t.span.start.line;
        let name = req_str(path, t, "name", line)?;
        let what = |why: &str| invalid(path, line, &format!("fixed_temperature '{name}' {why}"));
        if self.fixed.iter().any(|f| f.name == name) {
            return Err(what("given twice"));
        }
        let place = match (t.get("pad"), t.get("layer")) {
            (Some(_), None) => DcPlace::Pad(req_str(path, t, "pad", line)?),
            (None, Some(_)) => DcPlace::Area {
                layer: req_str(path, t, "layer", line)?,
                from: point(path, t, "from", line)?,
                to: point(path, t, "to", line)?,
            },
            _ => return Err(what("needs 'pad' or 'layer' with 'from' and 'to'")),
        };
        self.fixed.push(FixedTemperature {
            temperature_c: temperature(path, t, "temperature_c")?,
            name,
            place,
        });
        Ok(())
    }

    /// Checks over all keys: the copper needs a resistance above 0 at every given temperature.
    pub(crate) fn check(&self, path: &Path) -> Result<(), LayoutError> {
        let given = self.fixed.iter().filter_map(|f| f.temperature_c);
        let given = given.chain(self.start_c).chain([self.ambient_c]);
        let coldest = given.fold(f64::INFINITY, f64::min);
        if 1.0 + self.tempco * (coldest - 20.0) > 0.0 {
            return Ok(());
        }
        let what = format!(
            "with tempco {} the copper has no resistance at {coldest} °C",
            self.tempco
        );
        Err(LayoutError::input(
            "E0705",
            format!("invalid config {}: {what}", path.display()),
        ))
    }

    pub(crate) fn check_names(&self, board: &Board) -> Result<(), LayoutError> {
        for s in &self.heat_sources {
            if board.footprint(&s.reference).is_none() {
                return Err(unknown("ref", &s.reference));
            }
        }
        for f in &self.fixed {
            match &f.place {
                DcPlace::Pad(p) if board.pad(p).is_none() => return Err(unknown("pad", p)),
                DcPlace::Area { layer, .. } if !board.copper_layers().any(|l| l.name == *layer) => {
                    return Err(unknown("layer", layer));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(tempco: f64, start: Option<f64>, ambient: f64) -> Result<(), LayoutError> {
        let cfg = ThermalConfig {
            tempco,
            start_c: start,
            ambient_c: ambient,
            ..ThermalConfig::default()
        };
        cfg.check(Path::new("c"))
    }

    #[test]
    fn the_coldest_temperature_must_leave_the_copper_a_resistance() {
        // 1 + 0.01 (T - 20) is 0 at T = -80.
        assert_eq!(check(0.01, None, -79.9), Ok(()));
        let want = "invalid config c: with tempco 0.01 the copper has no resistance at -80 °C";
        for e in [check(0.01, None, -80.0), check(0.01, Some(-80.0), 25.0)] {
            let e = e.expect_err("refused");
            assert_eq!((e.code, e.message.as_str()), ("E0705", want));
        }
    }

    #[test]
    fn a_temperature_lies_above_absolute_zero_and_at_most_1000() {
        assert!(is_temperature(1000.0) && is_temperature(-273.14));
        assert!(!is_temperature(1000.1) && !is_temperature(-273.15));
    }
}
