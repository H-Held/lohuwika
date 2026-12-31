// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Map a flattened SPICE netlist onto a [`Circuit`] and transient [`Settings`] (port of
//! `engine/src/io/spice_import.cpp`).
//!
//! Supported elements: R, C, L, V, I (DC, PULSE, SIN, PWL; interference functions `mains`,
//! `eft`, `surge`, `esd`, `rfam`, `wifi`, `telegraph`), D, Q (NPN/PNP), M (level-1
//! NMOS/PMOS), S (voltage-controlled switch), B (V= or I= expression), E and G (linear gain
//! or value expression), F (current-controlled current source) and K (two coupled inductors). Supported directives: `.tran`, `.op`, `.options` (reltol, abstol,
//! method), `.ic`, `.meas tran` and `.check` (see [`crate::measure`]). Everything else is rejected with an [`ImportError`] that names file, line and
//! element: unsupported input is never dropped silently. Nets without any DC path to ground
//! are reported by name before the run, instead of a singular matrix.
//!
//! ```
//! use lohuwika_spice::import::{build_simulation, ImportOptions};
//! use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
//!
//! let deck = read_spice_text(
//!     "rc\nV1 in 0 DC 1\nR1 in out 1k\nC1 out 0 1u\n.tran 1u 1m\n.end\n",
//!     ".",
//!     "rc.cir",
//!     &ReadOptions::default(),
//! );
//! let flat = flatten(&deck, &FlattenOptions::default());
//! let sim = build_simulation(&flat, &ImportOptions::default()).expect("valid netlist");
//! assert_eq!(sim.settings.stop, 1e-3);
//! assert!(sim.warnings.is_empty());
//! ```

mod ac;
pub(crate) mod behaviour;
mod coupled;
mod diagnostic;
mod directives;
mod elements;
mod harmonic;
mod interference;
mod laplace;
mod measure;
mod nets;
mod noise;
mod pole_zero;
mod reuse;
mod sources;
mod sweep;
mod temperature;
mod values;

use std::borrow::Cow;

use lohuwika_core::sim::circuit::{Circuit, Settings, SimResult};

use crate::netlist::{flatten_at, Deck, FlatNetlist, FlattenOptions};
use crate::parts::{self, BuildError, PartLibrary, PartView, Plan};

pub use ac::{AcSweep, LoopProbe, MAX_AC_POINTS};
pub(crate) use diagnostic::Result;
pub use diagnostic::{Diagnostic, ImportError};
pub(crate) use directives::step_control;
use directives::Tran;
pub(crate) use elements::THERMAL_VOLTAGE;
pub use harmonic::HarmonicBalance;
pub(crate) use interference::{MAINS_RMS, TELEGRAPH_HIGH, TELEGRAPH_LOW, WIFI_AMP};
pub(crate) use nets::{is_ground, NetGraph};
pub use noise::NoiseSweep;
pub use pole_zero::{PoleZero, MAX_PZ_NODES};
pub use reuse::{changed_values, Param};
pub use sweep::{DcAxis, DcSweep, DcTarget, MAX_DC_POINTS};
pub(crate) use temperature::{has_resistor_keys, Celsius, EG, PHI, RESISTOR_KEYS, XTI};
pub use temperature::{temperature_problem, ABSOLUTE_ZERO, NOMINAL_CELSIUS};

/// Options of [`build_simulation`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImportOptions {
    /// Adaptive time steps (default). `false`: fixed steps of the `.tran` maximum step.
    pub adaptive: bool,
    /// Fast level 1 to 3 (`lohuwika run --fast`, LoHuWiKa#164); wins over `.options fast`.
    pub fast: Option<u8>,
    /// Largest step in seconds (`--max-step`); wins over the `.tran` tmax.
    pub max_step: Option<f64>,
    /// Replaces the `.tran` tstop, in s: everything is built as if the netlist had it (defaults of
    /// sources, random sources, largest step, windows of `.meas` and `.fft`, [`Settings::stop`]).
    pub stop: Option<f64>,
    /// The run may go on after the `.tran` tstop (`lohuwika session`, LoHuWiKa#381): a pulse without a
    /// width or a period has no end, and a notice names every source whose values end at tstop.
    pub open_end: bool,
    /// Circuit temperature in degC (`--temp`, LoHuWiKa#218); wins over `.temp`. Flatten the
    /// netlist with [`ImportOptions::flatten`]: `temper` in its expressions needs it.
    pub temperature: Option<f64>,
}

impl ImportOptions {
    /// Flatten `deck` for a run with these options, see [`flatten_at`].
    ///
    /// ```
    /// use lohuwika_spice::import::{build_simulation, ImportOptions};
    /// use lohuwika_spice::netlist::{read_spice_text, ReadOptions};
    /// let text = "t\nV1 a 0 1\nR1 a 0 1k tc1=1m\n.op\n";
    /// let deck = read_spice_text(text, ".", "t.cir", &ReadOptions::default());
    /// let opt = ImportOptions { temperature: Some(85.0), ..ImportOptions::default() };
    /// let sim = build_simulation(&opt.flatten(&deck, false, &[]), &opt).expect("valid netlist");
    /// assert_eq!(sim.temperature, 85.0);
    /// ```
    #[must_use]
    pub fn flatten(&self, deck: &Deck, parts: bool, values: &[(String, f64)]) -> FlatNetlist {
        let opt = FlattenOptions::default();
        flatten_at(deck, &opt, parts, values, self.temperature)
    }
}

/// Notice of [`ImportOptions::open_end`] about a trace of random values.
fn random_ends(loc: &crate::netlist::SourceLoc, name: &str) -> Diagnostic {
    let text = format!("{name}: random values up to the .tran end time only; constant after it");
    Diagnostic::new(loc, text)
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            adaptive: true,
            fast: None,
            max_step: None,
            stop: None,
            open_end: false,
            temperature: None,
        }
    }
}

/// Circuit plus settings ready for [`Circuit::run`].
pub struct Simulation {
    /// The mapped circuit.
    pub circuit: Circuit,
    /// Transient settings from `.tran` and `.options`.
    pub settings: Settings,
    /// `.tran` tstart: earlier samples are not reported.
    pub start: f64,
    /// Non-fatal notes (e.g. an ignored AC specification).
    pub warnings: Vec<Diagnostic>,
    /// Informational notices (LoHuWiKa#104): e.g. a test level outside the standard's levels,
    /// or a maximum step the solver reduces near fast pulses.
    pub notices: Vec<Diagnostic>,
    /// Those of [`Simulation::notices`] about coils of a board (LoHuWiKa#178).
    pub board_notices: Vec<Diagnostic>,
    /// Checksum of the board and its config; `None` without `.board`.
    pub board_sum: Option<String>,
    /// `.meas tran` lines with their `.check` limits, in netlist order (LoHuWiKa#054); see
    /// [`crate::measure::evaluate`].
    pub measures: Vec<crate::measure::Measure>,
    /// `.fft` lines in netlist order (LoHuWiKa#060).
    pub ffts: Vec<crate::measure::Fft>,
    /// The netlist has `.op`: DC operating point wanted (LoHuWiKa#061).
    pub op: bool,
    /// The `.dc` line (LoHuWiKa#064): points for [`Circuit::sweep_point`] instead of a run.
    pub dc: Option<DcSweep>,
    /// The `.ac` line (LoHuWiKa#065): frequencies for [`Circuit::small_signal`] instead of a run.
    pub ac: Option<AcSweep>,
    /// The `.noise` line (LoHuWiKa#066): for [`Circuit::small_signal`] instead of a run.
    pub noise: Option<NoiseSweep>,
    /// The `.pz` line (LoHuWiKa#067): for [`Circuit::small_signal`] instead of a run.
    pub pz: Option<PoleZero>,
    /// The `.hb` line (LoHuWiKa#083): for [`Circuit::harmonic_balance`] instead of a run.
    pub hb: Option<HarmonicBalance>,
    /// The netlist has `.tran`. Without it (only with `.op`, `.dc`, `.ac`, `.noise`, `.pz` or `.hb`) `settings` holds the defaults
    /// plus `.options`, and only [`Circuit::operating_point`] applies.
    pub transient: bool,
    /// Result columns of a netlist with library parts (LoHuWiKa#010).
    pub parts: Option<PartView>,
    /// Library parts with a supply current per power state (LoHuWiKa#106).
    pub power: Vec<crate::parts::power::PowerPart>,
    /// Limits the library parts declare (LoHuWiKa#177), for [`crate::parts::LimitCheck`].
    pub limits: Vec<crate::parts::PartLimit>,
    /// Drives whose stimulus leaves their limits (LoHuWiKa#012).
    pub clamps: Vec<crate::parts::DriveClamp>,
    /// Fuses (LoHuWiKa#038), for [`crate::parts::FuseCheck`].
    pub fuses: Vec<crate::parts::FuseWatch>,
    /// Files the `.stim` lines read, in the order of the drives (LoHuWiKa#012).
    pub stimulus_files: Vec<crate::parts::StimulusFile>,
    /// `.save` signals as written (`v(out)`, `i(l1)`, lower case) with their line
    /// (LoHuWiKa#165); empty: all columns.
    pub save: Vec<(String, crate::netlist::SourceLoc)>,
    /// Nets and resistance of the resistors, for `i(<resistor>)`.
    pub(crate) resistors: measure::Resistors,
    /// Pins of all instances, for `i(<instance>.<pin>)` (LoHuWiKa#219).
    pub(crate) pins: crate::pins::Pins,
    /// Circuit temperature in degC, from [`ImportOptions::temperature`] or `.temp`
    /// (LoHuWiKa#218).
    pub temperature: f64,
    /// Notices about what does not follow a temperature other than 27 degC.
    pub temperature_notices: Vec<Diagnostic>,
    /// The R, C and L among the elements of the netlist (LoHuWiKa#198).
    pub(crate) valued: Vec<Option<Valued>>,
    /// Device index and unit of the V and I sources.
    pub(crate) sources: std::collections::HashMap<String, (usize, &'static str)>,
    /// First device of each element and part item with its name and model, ascending.
    pub(crate) owners: Vec<Owner>,
}

/// An R, C or L of the netlist.
pub(crate) struct Valued {
    pub device: usize,
    /// Name of an R.
    pub resistor: Option<String>,
    /// Value in the circuit divided by the value in the netlist: the temperature of an R.
    pub factor: f64,
}

/// First device, name and model of an element.
pub(crate) type Owner = (usize, String, String);

impl Simulation {
    /// Name and model of the element that made the device with this index, for messages
    /// (LoHuWiKa#065). Elements without a model name have the letter of their kind.
    ///
    /// ```
    /// use lohuwika_spice::import::{build_simulation, ImportOptions};
    /// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
    ///
    /// let text = "t\nV1 a 0 1\nR1 a b 1k\nD1 b 0 dx\n.model dx D(rs=1)\n.op\n";
    /// let deck = read_spice_text(text, ".", "m.cir", &ReadOptions::default());
    /// let flat = flatten(&deck, &FlattenOptions::default());
    /// let sim = build_simulation(&flat, &ImportOptions::default()).expect("valid netlist");
    /// assert_eq!(sim.element_of(1), Some(("r1", "r")));
    /// // The series resistance of the diode is a device of its own.
    /// assert_eq!(sim.element_of(3), Some(("d1", "dx")));
    /// ```
    #[must_use]
    pub fn element_of(&self, device: usize) -> Option<(&str, &str)> {
        let after = self.owners.partition_point(|o| o.0 <= device);
        let (_, name, model) = self.owners.get(after.checked_sub(1)?)?;
        Some((name, model))
    }

    /// Names of the result columns the user sees, and for each its column in a solver row
    /// (`0` is the time) (LoHuWiKa#195).
    #[must_use]
    pub fn shown_columns(&self) -> (SimResult, Vec<usize>) {
        let (nodes, currents) = (self.circuit.node_names(), self.circuit.current_names());
        if let Some(view) = &self.parts {
            return view.columns(nodes, &currents);
        }
        let from = (0..nodes.len() + currents.len()).collect();
        let names = SimResult {
            nodes: nodes.to_vec(),
            currents,
            ..SimResult::default()
        };
        (names, from)
    }

    /// The solver result with the columns the user sees; `r` itself without library parts.
    #[must_use]
    pub fn shown<'a>(&self, r: &'a SimResult) -> Cow<'a, SimResult> {
        match &self.parts {
            Some(view) => Cow::Owned(view.result(r)),
            None => Cow::Borrowed(r),
        }
    }
}

/// Map a flattened netlist onto a circuit.
///
/// # Errors
/// [`ImportError`] listing every `unsupported` report entry of the netlist, or the first
/// problem found while mapping elements and directives.
///
/// # Examples
///
/// ```
/// use lohuwika_spice::import::{build_simulation, ImportOptions};
/// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
///
/// // No .tran directive: rejected with the exact message of the C++ importer.
/// let deck = read_spice_text("t\nR1 a 0 1k\nV1 a 0 1\n.end\n", ".", "x.cir", &ReadOptions::default());
/// let flat = flatten(&deck, &FlattenOptions::default());
/// let err = build_simulation(&flat, &ImportOptions::default()).err().expect("error");
/// assert!(err.to_string().contains("no .tran directive"));
/// ```
pub fn build_simulation(netlist: &FlatNetlist, opt: &ImportOptions) -> Result<Simulation> {
    Ok(build(netlist, None, opt)?)
}

/// Build the simulation; the part cards of the netlist need a `library`.
pub(crate) fn build(
    netlist: &FlatNetlist,
    library: Option<&PartLibrary>,
    opt: &ImportOptions,
) -> std::result::Result<Simulation, BuildError> {
    Importer {
        net: netlist,
        opt: *opt,
        sim: Simulation {
            circuit: Circuit::new(),
            settings: Settings::default(),
            start: 0.0,
            warnings: Vec::new(),
            notices: Vec::new(),
            board_notices: Vec::new(),
            board_sum: None,
            measures: Vec::new(),
            ffts: Vec::new(),
            op: false,
            dc: None,
            ac: None,
            noise: None,
            pz: None,
            hb: None,
            transient: false,
            parts: None,
            power: Vec::new(),
            limits: Vec::new(),
            clamps: Vec::new(),
            fuses: Vec::new(),
            stimulus_files: Vec::new(),
            save: Vec::new(),
            resistors: measure::Resistors::new(),
            pins: netlist.pins.clone(),
            temperature: NOMINAL_CELSIUS,
            temperature_notices: Vec::new(),
            valued: Vec::new(),
            sources: std::collections::HashMap::new(),
            owners: Vec::new(),
        },
        tran: Tran::default(),
        given: directives::Given::default(),
        ic: Vec::new(),
        nets: NetGraph::default(),
        probes: Vec::new(),
        sources: std::collections::HashMap::new(),
        driven: Vec::new(),
        no_period: Vec::new(),
        factor: 1.0,
        temperature_at: None,
    }
    .run(library)
}

/// Parser and mapper state for one netlist.
pub(crate) struct Importer<'a> {
    pub(super) net: &'a FlatNetlist,
    pub(super) opt: ImportOptions,
    pub(super) sim: Simulation,
    pub(super) tran: Tran,
    /// `.options` values that win over a fast level (LoHuWiKa#164).
    pub(super) given: directives::Given,
    /// `.ic` entries: net, voltage and the location of the `.ic` line.
    pub(super) ic: Vec<directives::InitialCondition>,
    pub(super) nets: NetGraph,
    /// Signals of `.probe`.
    pub(super) probes: Vec<(String, crate::netlist::SourceLoc)>,
    /// Device index and unit of the V and I sources, for `.dc`.
    pub(super) sources: std::collections::HashMap<String, (usize, &'static str)>,
    /// `ac` value per source that has one, with a `.ac` line.
    pub(super) driven: Vec<(String, lohuwika_math::complex::Complex)>,
    /// Pulses whose period is the end time of the transient: location and name.
    pub(super) no_period: Vec<(crate::netlist::SourceLoc, String)>,
    /// [`Valued::factor`] of the element at hand.
    pub(super) factor: f64,
    /// The `.temp` line and its value.
    pub(super) temperature_at: Option<(crate::netlist::SourceLoc, f64)>,
}

impl Importer<'_> {
    fn run(mut self, library: Option<&PartLibrary>) -> std::result::Result<Simulation, BuildError> {
        self.check_report()?;
        self.directives()?;
        let net = self.net;
        let stimuli = parts::stimuli(net).map_err(BuildError::Parts)?;
        let plan = match library {
            Some(library) if !net.parts.is_empty() => Some(parts::plan(
                &net.parts,
                stimuli,
                library,
                Celsius(self.sim.temperature),
                &mut self.sim.pins,
            )?),
            _ if !stimuli.is_empty() => {
                let errors = stimuli.iter().map(parts::no_instance);
                return Err(BuildError::Parts(errors.collect()));
            }
            _ => None,
        };
        if let Some(plan) = &plan {
            self.sim.pins.join(&plan.shorts);
            parts::join(plan, &mut self.sim.circuit, &mut self.nets)
                .map_err(|e| BuildError::Parts(vec![e]))?;
        }
        let mut later = Vec::new();
        for (k, e) in net.elements.iter().enumerate() {
            if matches!(e.kind, 'k' | 'f') {
                // Mapped after the elements they name (LoHuWiKa#331); nets keep their order.
                for n in &e.nodes {
                    self.sim.circuit.node(n);
                }
                later.push(k);
                self.sim.valued.push(None);
                self.nets.connect(e);
                continue;
            }
            let model = if e.model.is_empty() {
                e.kind.to_string()
            } else {
                e.model.clone()
            };
            let first = self.sim.circuit.devices();
            self.sim.owners.push((first, e.name.clone(), model));
            self.factor = 1.0;
            self.element(e)?;
            let device = matches!(e.kind, 'r' | 'c' | 'l').then(|| Valued {
                device: self.sim.circuit.devices() - 1,
                resistor: (e.kind == 'r').then(|| e.name.clone()),
                factor: self.factor,
            });
            self.sim.valued.push(device);
            self.nets.connect(e);
        }
        self.named_elements(&later)?;
        if let Some(plan) = &plan {
            self.parts(plan)?;
        }
        self.harmonic_periods()?;
        self.temperature_notices(plan.as_ref());
        self.nets.check_floating()?;
        self.resolve_sweep()?;
        self.resolve_noise()?;
        self.resolve_pole_zero()?;
        self.pin_currents()?;
        self.resolve_measurements()?;
        self.apply_initial_conditions()?;
        self.keep_signals();
        self.sim.start = self.tran.start;
        self.sim.sources = self.sources;
        Ok(self.sim)
    }
    /// Add the expanded part instances.
    fn parts(&mut self, plan: &Plan) -> std::result::Result<(), BuildError> {
        for card in &self.net.parts {
            for n in &card.nodes {
                self.nets.touch(n, &card.loc);
            }
        }
        let mut builder = parts::Builder {
            circuit: &mut self.sim.circuit,
            nets: &mut self.nets,
            pins: &mut self.sim.pins,
            uic: self.tran.uic,
            stop: self.tran.stop,
            meters: std::collections::BTreeMap::new(),
            memory: std::collections::BTreeMap::new(),
            machines: Vec::new(),
            power: Vec::new(),
            limits: Vec::new(),
            clamps: Vec::new(),
            owners: &mut self.sim.owners,
        };
        builder.add(plan).map_err(BuildError::Parts)?;
        self.sim.power = builder.power;
        self.sim.limits = builder.limits;
        self.sim.clamps = builder.clamps;
        self.sim.fuses.clone_from(&plan.fuses);
        if self.opt.open_end {
            let loc = self.net.parts.first().map(|c| c.loc.clone());
            let names = plan.items.iter().filter_map(parts::random_source);
            let notices = names.filter_map(|n| Some(random_ends(loc.as_ref()?, &n)));
            self.sim.notices.extend(notices);
        }
        self.sim.stimulus_files = plan.items.iter().filter_map(parts::file_of).collect();
        self.sim.parts = Some(PartView::new(plan, &self.sim.circuit));
        let small_signal = self.sim.ac.is_some() || self.sim.noise.is_some();
        let unused = plan.unused_tables.iter().filter(|(needs, _)| match needs {
            parts::Needs::Transient => self.sim.transient,
            parts::Needs::SmallSignal => small_signal,
            parts::Needs::PoleZero => self.sim.pz.is_some(),
            parts::Needs::Harmonics => self.sim.hb.is_some(),
        });
        let warnings = plan.warnings.iter().chain(unused.map(|(_, w)| w));
        self.sim.warnings.extend(warnings.map(|w| Diagnostic {
            file: w.file.clone(),
            line: w.line,
            message: w.message.clone(),
        }));
        Ok(())
    }
}

/// Netlist text to simulation, for the unit tests of the import.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};

    /// Import of `body` below a title line, so its first line is line 2.
    pub(crate) fn import(body: &str) -> std::result::Result<Simulation, ImportError> {
        let text = format!("t\n{body}\n");
        let deck = read_spice_text(&text, ".", "t.cir", &ReadOptions::default());
        let net = flatten(&deck, &FlattenOptions::default());
        build_simulation(&net, &ImportOptions::default())
    }

    /// `(line, message)` of the only problem of `body`.
    pub(crate) fn problem(body: &str) -> (usize, String) {
        let Err(e) = import(body) else {
            panic!("'{body}' imported");
        };
        match e.diagnostics() {
            [d] => (d.line, d.message.clone()),
            other => panic!("'{body}': {other:?}"),
        }
    }
}
