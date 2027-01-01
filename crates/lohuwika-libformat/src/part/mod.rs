// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Checks for one part file (SPEC sections 4-15) and for sets of parts
//! (cross-file references, duplicate ids). The order of the checks follows
//! SPEC.md.

mod behavior;
mod bench;
mod checker;
mod curves;
pub mod def;
mod drives;
mod features;
pub mod fuse;
mod inductor;
mod info;
mod limits;
mod model;
mod params;
mod partset;
mod pins;
mod power;
mod ratings;
mod reference_layout;
mod registers;
mod resolve;
pub(crate) mod spec;
mod state;

pub use checker::check_part_file;
pub use inductor::{
    modified_wheeler, CONSTRUCTIONS, GAP_POSITIONS, SPIRAL_SHAPES, STRAY_AXES, WINDING_RETURNS,
};
pub use info::{
    GivenKind, GivenValue, InductorInfo, NamedLoc, ParamInfo, PartInfo, PartRef, ReferenceLayout,
    ReferenceRole, SpiralGeometry,
};
pub use partset::check_part_set;
pub use power::PEAK_SHAPES;

#[cfg(test)]
mod testing;
