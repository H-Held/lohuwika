// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Library parts in the engine (LoHuWiKa#010, library/SPEC.md section 16).
//!
//! Flow: [`PartLibrary::load`] reads and checks the libraries. The cards of
//! [`flatten_with_parts`](crate::netlist::flatten_with_parts) and the entries of
//! `[[tests]]` become calls of one expansion (`expand`), which gives a flat list of items;
//! `build` turns the items into devices of the circuit. `view` maps the solver result back
//! to the columns the user sees; [`bench`] runs reference tests.
//!
//! ```
//! use lohuwika_spice::import::ImportOptions;
//! use lohuwika_spice::netlist::{flatten_with_parts, read_spice_text, FlattenOptions, ReadOptions};
//! use lohuwika_spice::parts::{build_simulation_with_parts, PartLibrary};
//! let text = "divider\nV1 in 0 5\nX1 in out generic_resistor resistance=1k\nR2 out 0 1k\n.op\n";
//! let deck = read_spice_text(text, ".", "divider.cir", &ReadOptions::default());
//! let net = flatten_with_parts(&deck, &FlattenOptions::default());
//! let library = PartLibrary::load(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../../library")]).unwrap();
//! let sim = build_simulation_with_parts(&net, &library, &ImportOptions::default()).unwrap();
//! assert!(sim.op);
//! ```

pub mod bench;
mod build;
mod expand;
mod expr;
mod fuse;
mod instance;
mod library;
mod limits;
mod machine;
pub mod power;
mod stimulus;
mod view;

use std::fmt;

pub use fuse::{FuseCheck, FuseWatch};
pub use instance::PartParameter;
pub use library::{PartError, PartFile, PartLibrary};
pub use limits::{LimitCheck, LimitViolation, PartLimit};
pub use stimulus::{DriveClamp, StimulusFile};
pub use view::PartView;

pub(crate) use build::{join, Builder};
pub(crate) use expand::{file_of, random_source, Needs, Plan};
pub(crate) use instance::{find_param, is as means_param};
pub(crate) use stimulus::{no_instance, stimuli};

use crate::import::{Celsius, Diagnostic, ImportError, ImportOptions, Simulation};
use crate::netlist::{FlatNetlist, PartCard};
use crate::pins::Pins;
use expand::{Call, Expander};
use instance::Given;
use library::Place;

/// Netlist with library parts that cannot be simulated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// Problems of the netlist itself.
    Import(ImportError),
    /// Problems of part instances.
    Parts(Vec<PartError>),
}

impl From<ImportError> for BuildError {
    fn from(e: ImportError) -> Self {
        Self::Import(e)
    }
}

impl From<BuildError> for ImportError {
    /// Part errors as plain diagnostics (without their column).
    fn from(e: BuildError) -> Self {
        match e {
            BuildError::Import(e) => e,
            BuildError::Parts(p) => ImportError::new(
                p.into_iter()
                    .map(|e| Diagnostic {
                        file: e.file,
                        line: e.line,
                        message: format!("{}: {}", e.code, e.message),
                    })
                    .collect(),
            ),
        }
    }
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Import(e) => e.fmt(f),
            Self::Parts(p) => {
                let lines: Vec<String> = p.iter().map(PartError::to_string).collect();
                f.write_str(&lines.join("\n"))
            }
        }
    }
}

impl std::error::Error for BuildError {}

/// [`build_simulation`](crate::import::build_simulation) for a netlist with part cards.
///
/// # Errors
/// Problems of the netlist, or all problems of its part cards.
pub fn build_simulation_with_parts(
    netlist: &FlatNetlist,
    library: &PartLibrary,
    opt: &ImportOptions,
) -> Result<Simulation, BuildError> {
    crate::import::build(netlist, Some(library), opt)
}

/// Expand all cards of a netlist with the stimuli of its drives; their pins go to `pins`, which
/// has those of the netlist.
pub(crate) fn plan(
    cards: &[PartCard],
    stimuli: Vec<stimulus::Stimulus>,
    library: &PartLibrary,
    temperature: Celsius,
    pins: &mut Pins,
) -> Result<Plan, BuildError> {
    let mut x = Expander::new(library);
    x.pins = std::mem::take(pins);
    x.stimuli = stimuli;
    x.temperature = temperature;
    for card in cards {
        let place = Place {
            file: card.loc.file.clone(),
            line: card.loc.line,
            col: card.loc.col,
        };
        let Some(def) = x.part(&card.part, &place) else {
            continue;
        };
        let given = card.params.iter().map(|p| Given {
            name: p.name.clone(),
            text: p.text.clone(),
            value: p.value.clone(),
        });
        let call = Call {
            def,
            path: card.name.clone(),
            nets: card.nodes.clone(),
            pins: card.pins.clone(),
            given: given.collect(),
            switches: card.features.clone(),
            place,
        };
        let first = (x.plan.items.len(), x.plan.registers.len());
        x.reads_temperature = false;
        x.expand(&call, 0);
        x.temperature_of(&card.name, &card.part, first);
    }
    x.unused_stimuli();
    *pins = x.pins;
    if x.errors.is_empty() {
        Ok(x.plan)
    } else {
        Err(BuildError::Parts(x.errors))
    }
}
