// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The fuses of a scenario (LoHuWiKa#039): the element of a fuse part (LoHuWiKa#038) between two pads
//! of the board. Same equations as the netlist model of the part: `R(T) = r_cold (1 + tempco (T − 25 °C))`,
//! `c_th dT/dt = I² R(T) − (T − T_ambient) / r_th`, open for ever at `t_melt`.

use lohuwika_libformat::part::fuse::FuseElement;
use lohuwika_math::{exp, ln};

use crate::config::DcConfig;
use crate::dc::Solution;
use crate::thermal::Devices;

/// Temperature of `r_cold`, °C.
const COLD_C: f64 = 25.0;
/// Resistance of a blown fuse as in the part, ohm.
pub const OPEN_OHM: f64 = 1e9;
/// The part limits its temperature rise to so many melting temperatures.
const RISE_LIMIT: f64 = 3.0;

/// Resistance of the element at `t` °C, ohm.
pub fn resistance(e: &FuseElement, t: f64) -> f64 {
    e.r_cold * (1.0 + e.tempco * (t - COLD_C))
}

/// Temperature of the element after `dt` seconds with the current `amps`, from `start` °C with
/// `ambient` °C around it. Exact for a constant current.
///
/// ```
/// use lohuwika_layout::scenario::fuse::advance;
/// use lohuwika_libformat::part::fuse::FuseElement;
/// let e = FuseElement {
///     rating_a: 1.0, r_cold: 0.1, c_th: 0.01, r_th: 100.0, t_melt: 400.0, tempco: 0.0,
/// };
/// // 1 A: 0.1 W on 100 K/W are 10 K in the end.
/// assert!((advance(&e, 1.0, 25.0, 25.0, 100.0) - 35.0).abs() < 1e-9);
/// ```
pub fn advance(e: &FuseElement, amps: f64, ambient: f64, start: f64, dt: f64) -> f64 {
    let cold = amps * amps * e.r_cold;
    // Slope of the temperature at the start (K/s), and how fast it changes (1/s).
    let power = amps * amps * resistance(e, start);
    let slope = (power - (start - ambient) / e.r_th) / e.c_th;
    let rate = (cold * e.tempco - 1.0 / e.r_th) / e.c_th;
    let x = rate * dt;
    let rise = if x.abs() < 1e-9 {
        slope * dt
    } else if x > 50.0 {
        slope.signum() * f64::INFINITY
    } else {
        slope * (exp(x) - 1.0) / rate
    };
    (start + rise).min(ambient + RISE_LIMIT * e.t_melt)
}

/// One fuse on the board.
#[derive(Clone, Debug)]
pub struct Fuse {
    pub name: String,
    /// Copper cells of both pads.
    pub cells: Vec<usize>,
    /// Temperature of the element at the start and at the end of the step, °C.
    pub before: f64,
    pub after: f64,
    pub blown: bool,
}

/// All fuses, as parts of the current calculation.
pub struct Fuses {
    /// One `[[dc_element]]` per fuse, in the same order.
    pub dc: DcConfig,
    pub element: FuseElement,
    pub list: Vec<Fuse>,
    /// Ambient temperature when it does not come from the board.
    pub ambient: Option<f64>,
    /// Length of the step, s.
    pub dt: f64,
}

/// Mean of `t` over `cells`.
pub fn mean(t: &[f64], cells: &[usize]) -> f64 {
    cells.iter().map(|c| t[*c]).sum::<f64>() / cells.len() as f64
}

impl Fuses {
    /// Temperature around fuse `k` on a board with the temperatures `t`.
    pub fn around(&self, k: usize, t: &[f64]) -> f64 {
        self.ambient.unwrap_or_else(|| mean(t, &self.list[k].cells))
    }

    /// The step is accepted: its end is the start of the next one.
    pub fn accept(&mut self) {
        for f in &mut self.list {
            f.before = f.after;
        }
        self.reset();
    }

    /// Resistances for the temperatures at the start of a step.
    pub fn reset(&mut self) {
        for (f, e) in self.list.iter().zip(&mut self.dc.elements) {
            e.resistance = if f.blown {
                OPEN_OHM
            } else {
                resistance(&self.element, f.before)
            };
        }
    }
}

impl Devices for Fuses {
    fn dc(&self) -> &DcConfig {
        &self.dc
    }

    fn update(&mut self, s: &Solution, t: &[f64]) -> f64 {
        let mut moved: f64 = 0.0;
        for k in 0..self.list.len() {
            if self.list[k].blown {
                continue;
            }
            let (amps, ambient) = (s.elements[k].current_a, self.around(k, t));
            let end = |amps: f64| {
                let f = &self.list[k];
                let t = advance(&self.element, amps, ambient, f.before, self.dt);
                (t, resistance(&self.element, t))
            };
            let (after, wanted) = end(amps);
            // More resistance means less current: a step without this slope would go back and forth.
            let slope = (ln(end(amps * 1.001).1 / wanted) / ln(1.001)).max(0.0);
            let now = &mut self.dc.elements[k].resistance;
            moved = moved.max((wanted / *now - 1.0).abs());
            *now *= exp(ln(wanted / *now) / (1.0 + slope));
            self.list[k].after = after;
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_temperature_rise_ends_at_three_melting_temperatures() {
        // 1 A, R_th = C_th = 1, no tempco: after 100 time constants the rise is R in kelvin.
        // The limit is 3 x 100 K above the 25 degC around the element.
        for (r_cold, want) in [(299.0, 324.0), (301.0, 325.0)] {
            let e = FuseElement {
                rating_a: 1.0,
                r_cold,
                c_th: 1.0,
                r_th: 1.0,
                t_melt: 100.0,
                tempco: 0.0,
            };
            // exp(-100) is below the spacing of f64 here: only rounding is left.
            let t = advance(&e, 1.0, 25.0, 25.0, 100.0);
            assert!((t - want).abs() < 1e-9, "{r_cold}: {t}");
        }
    }
}
