// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Data collected from one part file, used by the cross-file checks and by
//! the merge command.

use std::collections::BTreeMap;

use crate::diag::Loc;

/// A name with its location, used for references in other files.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NamedLoc {
    pub name: String,
    pub loc: Loc,
    pub len: usize,
}

/// A declared parameter of a part.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParamInfo {
    pub name: String,
    pub ty: String,
    pub unit: String,
    pub adjustable: bool,
    pub choices: Vec<String>,
}

/// A use of another part inside a model (`[[model.elements]]` with `part`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartRef {
    /// Element name, for messages.
    pub element: String,
    /// Referenced part id.
    pub target: String,
    /// Location of the `part` value.
    pub loc: Loc,
    pub len: usize,
    /// Instance parameter names.
    pub params: Vec<NamedLoc>,
    /// Instance feature names.
    pub features: Vec<NamedLoc>,
    pub nodes_is_table: bool,
    /// Number of nodes in array form.
    pub node_count: usize,
    /// Pin names in table form.
    pub node_pins: Vec<NamedLoc>,
    pub nodes_loc: Loc,
}

/// Everything the cross-file checks need to know about a part file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartInfo {
    /// TOML parsed and `[part].id` read.
    pub loaded: bool,
    /// File system path.
    pub path: String,
    /// Path used in diagnostics.
    pub display: String,
    /// Library name ("" for loose files).
    pub library: String,
    pub id: String,
    pub version: String,
    pub id_loc: Loc,
    pub id_len: usize,
    pub pins: Vec<String>,
    pub params: BTreeMap<String, ParamInfo>,
    /// Unit per driving quantity (LoHuWiKa#012).
    pub drives: BTreeMap<String, String>,
    pub features: Vec<String>,
    pub refs: Vec<PartRef>,
    /// Data files relative to the part file directory.
    pub data_files: Vec<String>,
    /// File text with normalised line endings.
    pub content: String,
    /// `[inductor]` values (LoHuWiKa#109), when the table is present.
    pub inductor: Option<InductorInfo>,
}

/// Geometry of a PCB spiral (`construction = "pcb_spiral"`), lengths in metres.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpiralGeometry {
    /// `square`, `hexagonal` or `octagonal`.
    pub shape: String,
    pub turns: f64,
    pub inner_diameter: f64,
    pub outer_diameter: f64,
    pub trace_width: f64,
}

/// Values of `[inductor]` (SPEC section 13.4). Tables are `(x, y)` pairs in SI units;
/// entries with errors are left out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InductorInfo {
    pub construction: String,
    /// Rated current in A.
    pub rated_current: Option<f64>,
    /// Incremental inductance (H) over DC current (A), falling.
    pub l_vs_current: Vec<(f64, f64)>,
    /// Coupling factor of the two windings (`coupled`), sign by dot convention.
    pub coupling: Option<f64>,
    /// Bead impedance magnitude (Ohm) over frequency (Hz) at 0 A.
    pub z_vs_frequency: Vec<(f64, f64)>,
    /// Bead impedance (Ohm) over DC current (A) at `z_reference_frequency`.
    pub z_vs_current: Vec<(f64, f64)>,
    pub z_reference_frequency: Option<f64>,
    pub spiral: Option<SpiralGeometry>,
    /// Distance to a ground plane below the spiral in m (for LoHuWiKa#110).
    pub ground_plane_distance: Option<f64>,
    /// Stray-field dipole moment per ampere in A*m^2/A = m^2 (for LoHuWiKa#110).
    pub stray_dipole: Option<f64>,
    pub stray_axis: Option<String>,
    pub gap_position: Option<String>,
    pub gap_width_mm: Option<f64>,
    pub winding_return: Option<String>,
}
