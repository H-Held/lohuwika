// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Data collected from one part file, used by the cross-file checks and by
//! the merge command.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::fuse::FuseDef;
use crate::diag::Loc;
use crate::toml::Table;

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
    /// Limits of a number, in `unit`, when both are right.
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// Value given to a parameter of a [`PartRef`]. Only the declaration of the parameter tells
/// whether it is right.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum GivenKind {
    /// Value with an error that is already reported.
    #[default]
    Other,
    Boolean(bool),
    Number(f64),
    /// String without braces: a quantity or a word.
    Text(String),
    /// Expression, without its braces.
    Expression(String),
}

/// Value of an instance parameter of a [`PartRef`], with its place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GivenValue {
    pub kind: GivenKind,
    pub loc: Loc,
    pub len: usize,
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
    /// Their values, in the same order.
    pub values: Vec<GivenValue>,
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
    /// `content` as the check parsed it, so that [`PartDef::from_info`](super::def::PartDef::from_info)
    /// does not parse it again. Set it to `None` with another `content`.
    pub parsed: Option<Arc<Table>>,
    /// `[inductor]` values (LoHuWiKa#109), when the table is present.
    pub inductor: Option<InductorInfo>,
    /// `[reference_layout]` (LoHuWiKa#101), when the table is present.
    pub reference_layout: Option<ReferenceLayout>,
    /// `[fuse]` (LoHuWiKa#038), when the table is present and without errors.
    pub fuse: Option<FuseDef>,
}

/// `[reference_layout]` (SPEC section 6.4): where the manufacturer places the capacitors of an IC.
/// Roles with errors are left out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReferenceLayout {
    /// Name of the document.
    pub title: String,
    pub revision: String,
    pub section: String,
    /// In file order, names unique.
    pub roles: Vec<ReferenceRole>,
}

/// `[[reference_layout.roles]]`: one capacitor of the reference layout.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReferenceRole {
    pub role: String,
    /// Number of the supply pad in the footprint of the IC.
    pub pin: String,
    /// Origin of the capacitor from the origin of the IC, both as in the footprint editor: IC not
    /// turned, on the front, y down.
    pub offset_mm: (f64, f64),
    /// Rotation of the capacitor when the IC is not turned.
    pub rotation_deg: Option<f64>,
    /// Largest distance from the reference position.
    pub max_distance_mm: f64,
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
    /// Radius of the return wire around the ring in m (LoHuWiKa#290).
    pub winding_return_radius: Option<f64>,
}
