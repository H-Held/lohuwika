// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! SPICE netlist reading and flattening with ngspice names (see the module documentation
//! of each file for the rules).
//!
//! Flow: [`read_spice_file`] / [`read_spice_text`] -> [`Deck`] -> [`flatten`] ->
//! [`FlatNetlist`].

mod definitions;
mod flatten;
mod model;
mod read;
mod step;
mod tolerance;

pub use definitions::{collect_definitions, Definitions, ModelDef, Scope, SubcktDef};
pub(crate) use flatten::connections;
pub use flatten::{flatten, flatten_at, flatten_stepped, flatten_with_parts, load_spice_file};
pub(crate) use model::split_ratings;
pub use model::{
    CardParam, Deck, Directive, FlatElement, FlatModel, FlatNetlist, FlattenOptions, PartCard,
    ReadOptions, ReportItem, ReportKind,
};
pub(crate) use read::is_project_file;
pub use read::{
    project_lines, read_spice_file, read_spice_text, take_file_read_time, with_project_lines,
    ProjectLines,
};
pub use step::{step_sweep, StepError, StepSweep, MAX_STEP_LINES, MAX_STEP_RUNS};
pub use tolerance::{
    tolerance_errors, tolerances, tolerances_with_parts, tolerates_part_parameters, PartTarget,
    Tolerance, Toleranced, MAX_CORNERS, MAX_MC_RUNS,
};

pub use crate::lexer::{split_assignments, tokenize_line, Line, SourceLoc};
