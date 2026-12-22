// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! IPC-2221 current of a copper cross-section: `I = k * dT^0.44 * A^0.725`, `A` in mil^2.
//!
//! The only place of this formula (LoHuWiKa#068 R5): `lohuwika calc` (069) uses it, the layout
//! check `dc --ipc-check` (068) too, 035 will. Conservative, for one straight trace without planes.

use lohuwika_math::powf;

/// `k` of a trace on an outer layer.
pub const K_OUTER: f64 = 0.048;
/// `k` of a trace on an inner layer.
pub const K_INNER: f64 = 0.024;
/// Exponent of the temperature rise.
const B: f64 = 0.44;
/// Exponent of the area.
const C: f64 = 0.725;
/// One mil in mm.
const MIL_MM: f64 = 0.0254;

/// Current in A that heats a copper cross-section of `area_mm2` by `delta_t` K.
///
/// ```
/// use lohuwika_layout::ipc2221::{current_a, K_OUTER};
/// // 1 mm wide, 35 um thick, 10 K
/// assert!((current_a(K_OUTER, 10.0, 0.035) - 2.392).abs() < 0.001);
/// ```
pub fn current_a(k: f64, delta_t: f64, area_mm2: f64) -> f64 {
    k * powf(delta_t, B) * powf(area_mm2 / (MIL_MM * MIL_MM), C)
}

/// Copper cross-section in mm^2 that `current` A heats by `delta_t` K; inverse of
/// [`current_a`].
pub fn area_mm2(k: f64, delta_t: f64, current: f64) -> f64 {
    powf(current / (k * powf(delta_t, B)), 1.0 / C) * MIL_MM * MIL_MM
}
