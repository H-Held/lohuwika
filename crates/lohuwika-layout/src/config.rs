// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Config file `lohuwika-layout.toml` (R3) and name addressing (R4).

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use lohuwika_libformat::diag::{Diagnostics, Severity};
use lohuwika_libformat::part::{check_part_file, PartInfo};
use lohuwika_libformat::toml::{self, Data, Node, Table};

use crate::board::Board;
use crate::thermal::config as thermal;
use crate::{sha256, LayoutError};

/// Default file name, looked up next to the board.
pub const DEFAULT_NAME: &str = "lohuwika-layout.toml";
/// Name of the config file before the rename; used when `lohuwika-layout.toml` is missing.
pub const OLD_DEFAULT_NAME: &str = "mspice-layout.toml"; // alter-name-fallback
/// Track width for an inductance where there is no track, mm.
pub const DEFAULT_WIDTH_MM: f64 = 0.25;
/// Default of `compare.same_percent`.
pub const SAME_PERCENT: f64 = 1.0;

/// A named entry of a tool section: the board items it covers.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub tool: String,
    pub name: String,
    pub nets: Vec<String>,
    pub pads: Vec<String>,
    pub refs: Vec<String>,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub members: Vec<String>,
    pub line: usize,
}

/// `[parasitics] capacitance`: which capacitance of the traces a simulation gets (LoHuWiKa#361).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Capacitance {
    #[default]
    Off,
    /// To the nearest planes.
    Plane,
    /// Also between parallel traces.
    Full,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub path: PathBuf,
    pub sha256: String,
    pub same_percent: f64,
    pub entries: Vec<Entry>,
    pub groups: Vec<Group>,
    /// `[dc]`, `[[dc_source]]`, `[[dc_sink]]`, `[[dc_element]]` (LoHuWiKa#036).
    pub dc: DcConfig,
    /// `[hf]` (LoHuWiKa#049).
    pub hf: crate::peec::HfConfig,
    /// `[field]` (LoHuWiKa#046).
    pub field: FieldConfig,
    /// `[crossings]`, `[[crossings.class]]` (LoHuWiKa#035).
    pub crossings: CrossingsConfig,
    /// `[[kelvin]]` (LoHuWiKa#085).
    pub kelvin: Vec<KelvinShunt>,
    /// `[[sense]]` (LoHuWiKa#086).
    pub sense: Vec<SenseTap>,
    /// `[[loop]]` (LoHuWiKa#033).
    pub loops: Vec<CurrentLoop>,
    /// `[[ic]]` (LoHuWiKa#101).
    pub ics: Vec<IcPart>,
    /// `[[hot_loop]]` (LoHuWiKa#101).
    pub hot_loops: Vec<HotLoop>,
    /// `[hot_loop_rules]` (LoHuWiKa#101).
    pub hot_loop_rules: HotLoopRules,
    /// `[[decoupling]]` (LoHuWiKa#034).
    pub decoupling: Vec<Decoupling>,
    /// `[decoupling_rules]` (LoHuWiKa#034).
    pub decoupling_rules: DecouplingRules,
    /// `[[sensitive]] net` (LoHuWiKa#110).
    pub sensitive: Vec<String>,
    /// `[[inductor]]` (LoHuWiKa#110).
    pub inductors: Vec<StrayInductor>,
    /// `[stray]` (LoHuWiKa#110).
    pub stray: StrayRules,
    /// `[[live.param]]` (LoHuWiKa#113).
    pub live: Vec<LiveParam>,
    /// `[thermal]`, `[[heat_source]]`, `[[fixed_temperature]]` (LoHuWiKa#037).
    pub thermal: thermal::ThermalConfig,
    /// `[[coil]]` (LoHuWiKa#178).
    pub coils: Vec<Coil>,
    /// `[parasitics] nets` (LoHuWiKa#360): nets of `.board ... parasitics=selected`.
    pub parasitic_nets: Vec<String>,
    /// `[parasitics] capacitance` (LoHuWiKa#361).
    pub capacitance: Capacitance,
}

/// `[[live.param]]`: an element of a netlist whose value comes from the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveParam {
    /// Name of the R or L in the netlist.
    pub element: String,
    pub source: LiveSource,
    pub line: usize,
}

/// Where the value of a [`LiveParam`] comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum LiveSource {
    /// `dc:<REF.PAD>:<REF.PAD>`: resistance of the copper between two pads.
    Trace([String; 2]),
    /// `loop:<name>`: inductance of a `[[loop]]`.
    Loop(String),
}

impl std::fmt::Display for LiveSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Trace([a, b]) => write!(f, "dc:{a}:{b}"),
            Self::Loop(name) => write!(f, "loop:{name}"),
        }
    }
}

/// `[[coil]]`: a piece of copper between two ends as an inductor.
#[derive(Clone, Debug, PartialEq)]
pub struct Coil {
    /// Also a name in netlists.
    pub name: String,
    pub from: DcPlace,
    pub to: DcPlace,
    /// `use`: which copper counts besides pads and vias.
    pub tracks: bool,
    pub zones: bool,
    pub line: usize,
}

/// `[[inductor]]`: an inductor of the board with its library part and its current.
#[derive(Clone, Debug, PartialEq)]
pub struct StrayInductor {
    pub reference: String,
    /// Part file, relative to the config file.
    pub part: String,
    /// `ripple_a` (peak-to-peak) and `f_hz`.
    pub ripple: Option<(f64, f64)>,
    /// Name of its current in a simulation result (`--sim`).
    pub current_signal: Option<String>,
    /// Size of the body in the part frame; `None`: the box around the pads.
    pub body_mm: Option<(f64, f64)>,
    /// `None`: half of the smaller side of the body.
    pub height_mm: Option<f64>,
    /// Height of the air gap above the board for `gap_too_close`; default 0, the worst case.
    pub gap_height_mm: f64,
    pub line: usize,
}

/// `[stray]`: limits of the rules.
#[derive(Clone, Debug, PartialEq)]
pub struct StrayRules {
    /// Smallest distance of copper to an air gap, in gap widths.
    pub gap_factor: f64,
    /// Smallest distance of a victim to a gap in an outer leg (assumed value).
    pub outer_gap_mm: f64,
}

impl Default for StrayRules {
    fn default() -> Self {
        Self {
            gap_factor: 3.0,
            outer_gap_mm: 10.0,
        }
    }
}

/// `[[ic]]`: an IC of the board with its library part.
#[derive(Clone, Debug, PartialEq)]
pub struct IcPart {
    pub reference: String,
    /// Part file, relative to the config file.
    pub part: String,
    pub line: usize,
}

/// `[[hot_loop]]`: the pins and parts of a DC-DC converter (buck) with its switches in the IC.
#[derive(Clone, Debug, PartialEq)]
pub struct HotLoop {
    /// `hot:<input_cap>:<vin_pin>`, for groups and the compare.
    pub name: String,
    pub ic: String,
    pub input_cap: String,
    /// `REF.PAD` of the IC, as all pins.
    pub vin_pin: String,
    pub gnd_pin: String,
    /// With `inductor` and `output_cap`: the output loop too.
    pub switch_pin: Option<String>,
    pub inductor: Option<String>,
    pub output_cap: Option<String>,
    pub line: usize,
}

/// `[hot_loop_rules]`: largest loop area for `good` and `ok`. The defaults are assumed values.
#[derive(Clone, Debug, PartialEq)]
pub struct HotLoopRules {
    pub good_area_mm2: f64,
    pub ok_area_mm2: f64,
}

impl Default for HotLoopRules {
    fn default() -> Self {
        Self {
            good_area_mm2: 20.0,
            ok_area_mm2: 50.0,
        }
    }
}

/// `[[decoupling]]`: a capacitor and the IC that it serves. An entry with `power_pins` gives one of
/// these per pin (LoHuWiKa#101).
#[derive(Clone, Debug, PartialEq)]
pub struct Decoupling {
    /// `<cap>:<ic>`, for groups and the compare; `<cap>:<ic>.<pad>` for a pin of `power_pins`,
    /// with a shared list `<cap>+<cap>:<ic>.<pad>`.
    pub name: String,
    /// The first one of a shared list.
    pub cap: String,
    /// `shared = true`: all capacitors of the list, the nearest one to the pin counts. Else empty.
    pub shared: Vec<String>,
    /// Role in the reference layout of the IC.
    pub role: Option<String>,
    /// `power_pin` comes from `power_pins`.
    pub listed_pin: bool,
    pub ic: String,
    /// `REF.PAD` of the IC; `None`: the nearest on the net of the capacitor pad.
    pub power_pin: Option<String>,
    pub gnd_pin: Option<String>,
    pub line: usize,
}

impl Decoupling {
    pub fn new(cap: &str, ic: &str) -> Self {
        Self {
            name: format!("{cap}:{ic}"),
            cap: cap.to_owned(),
            shared: Vec::new(),
            role: None,
            listed_pin: false,
            ic: ic.to_owned(),
            power_pin: None,
            gnd_pin: None,
            line: 0,
        }
    }

    /// All capacitors of the entry.
    pub fn caps(&self) -> impl Iterator<Item = &String> {
        let one = self.shared.is_empty().then_some(&self.cap);
        self.shared.iter().chain(one)
    }
}

/// `[decoupling_rules]`: largest distance and loop area for `good` and `ok`. The defaults are
/// assumed values (LoHuWiKa#034 R4).
#[derive(Clone, Debug, PartialEq)]
pub struct DecouplingRules {
    pub good_distance_mm: f64,
    pub good_area_mm2: f64,
    pub ok_distance_mm: f64,
    pub ok_area_mm2: f64,
}

impl Default for DecouplingRules {
    fn default() -> Self {
        Self {
            good_distance_mm: 2.0,
            good_area_mm2: 10.0,
            ok_distance_mm: 5.0,
            ok_area_mm2: 30.0,
        }
    }
}

/// `[[sense]]`: a voltage tap, the pad where the voltage is meant, and the same for its ground.
#[derive(Clone, Debug, PartialEq)]
pub struct SenseTap {
    pub name: String,
    pub tap: String,
    pub reference: String,
    /// `gnd_tap` and `gnd_ref`.
    pub gnd: Option<[String; 2]>,
    pub max_error_mv: f64,
    pub line: usize,
}

/// `[[loop]]`: the pads of a current loop in order; it closes from the last to the first.
#[derive(Clone, Debug, PartialEq)]
pub struct CurrentLoop {
    pub name: String,
    /// `REF.PAD`, at least 3.
    pub pads: Vec<String>,
    pub max_area_mm2: Option<f64>,
    /// Name of its current in a simulation result (`--sim`).
    pub current_signal: Option<String>,
    /// Track width for the inductance where there is no track.
    pub default_width_mm: f64,
    pub line: usize,
}

/// `[[kelvin]]`: a current shunt, its sense connection and the limits.
#[derive(Clone, Debug, PartialEq)]
pub struct KelvinShunt {
    pub name: String,
    pub shunt: String,
    /// Pads where the sense signal starts, for example of the net ties.
    pub sense: Option<[String; 2]>,
    /// Pads of the measuring part.
    pub meas: Option<[String; 2]>,
    /// Largest distance of a tap from the edge middle, as a part of the edge length.
    pub center_tol: f64,
    pub max_gap_mm: f64,
    pub max_length_diff_mm: f64,
    pub max_pair_area_mm2: f64,
    /// Limit of the sense error of `--dc` (LoHuWiKa#086).
    pub max_error_pct: f64,
    pub line: usize,
}

/// `[[crossings.class]]`: nets that need wider sticks. Both widths given: the larger one.
#[derive(Clone, Debug, PartialEq)]
pub struct NetClass {
    pub name: String,
    pub nets: Vec<String>,
    pub width_mm: Option<f64>,
    /// Width from IPC-2221 for this current.
    pub current_a: Option<f64>,
    pub line: usize,
}

/// `[crossings]`: widths and clearance of the sticks.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossingsConfig {
    pub default_width_mm: f64,
    pub clearance_mm: f64,
    pub copper_um: f64,
    pub delta_t_k: f64,
    pub exclude_nets: Vec<String>,
    pub classes: Vec<NetClass>,
}

impl Default for CrossingsConfig {
    fn default() -> Self {
        CrossingsConfig {
            default_width_mm: 0.25,
            clearance_mm: 0.2,
            copper_um: 35.0,
            delta_t_k: 10.0,
            exclude_nets: Vec::new(),
            classes: Vec::new(),
        }
    }
}

/// Default via current limit in A for a 0.3 mm drill (LoHuWiKa#046 R5, assumed).
pub const FIELD_VIA_LIMIT_A: f64 = 1.0;
/// Default neck factor: |J| above this times the median of the net (R5, assumed).
pub const FIELD_NECK_FACTOR: f64 = 5.0;

/// `[field]`: hotspot limits and reference net of the field viewer.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldConfig {
    /// A for a 0.3 mm drill; scaled with the drill (barrel circumference).
    pub via_limit_a: f64,
    pub neck_factor: f64,
    /// Net whose lowest voltage is 0 mV in the view; `None`: the first sink.
    pub ref_net: Option<String>,
    /// Height of the near-field plane above the top copper, mm (LoHuWiKa#047 R3).
    pub nearfield_mm: f64,
}

impl Default for FieldConfig {
    fn default() -> Self {
        FieldConfig {
            via_limit_a: FIELD_VIA_LIMIT_A,
            neck_factor: FIELD_NECK_FACTOR,
            ref_net: None,
            nearfield_mm: crate::nearfield::HEIGHT_MM,
        }
    }
}

/// Default cell size of the copper grid (LoHuWiKa#036 R1).
pub const DC_GRID_MM: f64 = 0.25;
/// Default via plating thickness.
pub const DC_PLATING_UM: f64 = 25.0;
/// Default copper temperature.
pub const DC_TEMPERATURE_C: f64 = 20.0;
/// Default limit of solver steps.
pub const DC_MAX_ITERATIONS: usize = 100_000;

/// Where a source or sink touches the copper.
#[derive(Clone, Debug, PartialEq)]
pub enum DcPlace {
    /// `pad = "REF.PAD"`: the whole pad (all its copper layers).
    Pad(String),
    /// `layer`, `from = [x, y]`, `to = [x, y]`: every copper cell of that layer in the box.
    Area {
        layer: String,
        from: (f64, f64),
        to: (f64, f64),
    },
}

/// `[[dc_source]]` or `[[dc_sink]]`.
#[derive(Clone, Debug, PartialEq)]
pub struct DcPort {
    pub name: String,
    pub place: DcPlace,
    /// Source: injected current in A.
    pub current: Option<f64>,
    /// Source: fixed voltage. Sink: voltage of the node it goes to (default 0 V).
    pub voltage: Option<f64>,
    /// Sink: resistance to its node in ohm; `None`: the pad is held at `voltage`.
    pub resistance: Option<f64>,
    pub line: usize,
}

/// `[[dc_element]]`: a part between two pads.
#[derive(Clone, Debug, PartialEq)]
pub struct DcElement {
    pub name: String,
    pub pads: [String; 2],
    pub resistance: f64,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DcConfig {
    pub grid_mm: f64,
    pub plating_um: f64,
    pub temperature_c: f64,
    /// Most solver steps before E0902.
    pub max_iterations: usize,
    pub sources: Vec<DcPort>,
    pub sinks: Vec<DcPort>,
    pub elements: Vec<DcElement>,
}

impl Default for DcConfig {
    fn default() -> Self {
        DcConfig {
            grid_mm: DC_GRID_MM,
            plating_um: DC_PLATING_UM,
            temperature_c: DC_TEMPERATURE_C,
            max_iterations: DC_MAX_ITERATIONS,
            sources: Vec::new(),
            sinks: Vec::new(),
            elements: Vec::new(),
        }
    }
}

/// Tools with `[[<tool>.entry]]` lists and the keys of their entries (`[dc]` and `[field]`
/// have their own sections, parsed separately).
const ENTRY_TOOLS: [&str; 1] = ["info"];
const ENTRY_KEYS: [&str; 4] = ["name", "nets", "pads", "refs"];

impl Config {
    /// The part file `part` of `reference`, relative to the config file. A file with errors gives `code`.
    pub(crate) fn part_file(
        &self,
        part: &str,
        reference: &str,
        code: &'static str,
    ) -> Result<PartInfo, LayoutError> {
        let path = self.path.parent().unwrap_or(Path::new("")).join(part);
        let mut found = Diagnostics::new();
        let info = check_part_file(&path.to_string_lossy(), part, &mut found);
        let error = found.items().iter().find(|d| d.severity == Severity::Error);
        error.map_or(Ok(info), |d| {
            let what = format!(
                "cannot use part file '{part}' of {reference}: {}: {}",
                d.code, d.message
            );
            Err(LayoutError::input(code, what))
        })
    }

    /// Empty config (no file).
    pub fn none() -> Self {
        Config {
            path: PathBuf::new(),
            sha256: String::new(),
            same_percent: SAME_PERCENT,
            entries: Vec::new(),
            groups: Vec::new(),
            dc: DcConfig::default(),
            hf: crate::peec::HfConfig::default(),
            field: FieldConfig::default(),
            crossings: CrossingsConfig::default(),
            kelvin: Vec::new(),
            sense: Vec::new(),
            loops: Vec::new(),
            ics: Vec::new(),
            hot_loops: Vec::new(),
            hot_loop_rules: HotLoopRules::default(),
            decoupling: Vec::new(),
            decoupling_rules: DecouplingRules::default(),
            sensitive: Vec::new(),
            inductors: Vec::new(),
            stray: StrayRules::default(),
            live: Vec::new(),
            thermal: thermal::ThermalConfig::default(),
            coils: Vec::new(),
            parasitic_nets: Vec::new(),
            capacitance: Capacitance::Off,
        }
    }

    /// Entries of `tool`, limited to the members of `group` if given (E0703 for an unknown
    /// group).
    pub fn entries_for(&self, tool: &str, group: Option<&str>) -> Result<Vec<&Entry>, LayoutError> {
        let of_tool = self.entries.iter().filter(|e| e.tool == tool);
        self.in_group(of_tool, |e| &e.name, group)
    }

    /// `[[kelvin]]` entries, limited to the members of `group` like [`Config::entries_for`].
    pub fn kelvin_for(&self, group: Option<&str>) -> Result<Vec<&KelvinShunt>, LayoutError> {
        self.in_group(self.kelvin.iter(), |k| &k.name, group)
    }

    /// `[[sense]]` entries, limited to the members of `group` like [`Config::entries_for`].
    pub fn sense_for(&self, group: Option<&str>) -> Result<Vec<&SenseTap>, LayoutError> {
        self.in_group(self.sense.iter(), |s| &s.name, group)
    }

    /// `[[loop]]` entries, limited to the members of `group` like [`Config::entries_for`].
    pub fn loops_for(&self, group: Option<&str>) -> Result<Vec<&CurrentLoop>, LayoutError> {
        self.in_group(self.loops.iter(), |l| &l.name, group)
    }

    /// `[[hot_loop]]` entries, limited to the members of `group` like [`Config::entries_for`].
    pub fn hot_loops_for(&self, group: Option<&str>) -> Result<Vec<&HotLoop>, LayoutError> {
        self.in_group(self.hot_loops.iter(), |l| &l.name, group)
    }

    /// `[[decoupling]]` entries, limited to the members of `group` like [`Config::entries_for`].
    pub fn decoupling_for(&self, group: Option<&str>) -> Result<Vec<&Decoupling>, LayoutError> {
        self.in_group(self.decoupling.iter(), |d| &d.name, group)
    }

    /// `[[inductor]]` entries, limited to the members of `group` like [`Config::entries_for`].
    pub fn inductors_for(&self, group: Option<&str>) -> Result<Vec<&StrayInductor>, LayoutError> {
        self.in_group(self.inductors.iter(), |l| &l.reference, group)
    }

    /// `[[coil]]` entries, limited to the members of `group` like [`Config::entries_for`].
    pub fn coils_for(&self, group: Option<&str>) -> Result<Vec<&Coil>, LayoutError> {
        self.in_group(self.coils.iter(), |c| &c.name, group)
    }

    fn in_group<'a, T>(
        &self,
        items: impl Iterator<Item = &'a T>,
        name: impl Fn(&T) -> &String,
        group: Option<&str>,
    ) -> Result<Vec<&'a T>, LayoutError> {
        let Some(g) = group else {
            return Ok(items.collect());
        };
        let group = self.groups.iter().find(|x| x.name == g);
        let members = &group.ok_or_else(|| unknown("group", g))?.members;
        Ok(items.filter(|i| members.contains(name(i))).collect())
    }

    /// Check every name against the board (R4, E0703).
    pub fn check_names(&self, board: &Board) -> Result<(), LayoutError> {
        let nets = board.nets();
        for e in &self.entries {
            for n in &e.nets {
                if !nets.contains(n.as_str()) {
                    return Err(unknown("net", n));
                }
            }
            for p in &e.pads {
                if board.pad(p).is_none() {
                    return Err(unknown("pad", p));
                }
            }
            for r in &e.refs {
                if board.footprint(r).is_none() {
                    return Err(unknown("ref", r));
                }
            }
        }
        let classes = self.crossings.classes.iter().flat_map(|c| &c.nets);
        for n in self.crossings.exclude_nets.iter().chain(classes) {
            if !nets.contains(n.as_str()) {
                return Err(unknown("net", n));
            }
        }
        let dc_ports = self.dc.sources.iter().chain(&self.dc.sinks);
        let coil_ends = self.coils.iter().flat_map(|c| [&c.from, &c.to]);
        for place in dc_ports.map(|p| &p.place).chain(coil_ends) {
            match place {
                DcPlace::Pad(a) if board.pad(a).is_none() => return Err(unknown("pad", a)),
                DcPlace::Area { layer, .. } if !board.copper_layers().any(|l| &l.name == layer) => {
                    return Err(unknown("layer", layer))
                }
                _ => {}
            }
        }
        for e in &self.dc.elements {
            for a in &e.pads {
                if board.pad(a).is_none() {
                    return Err(unknown("pad", a));
                }
            }
        }
        for k in &self.kelvin {
            if board.footprint(&k.shunt).is_none() {
                return Err(unknown("ref", &k.shunt));
            }
            for p in k.sense.iter().chain(&k.meas).flatten() {
                if board.pad(p).is_none() {
                    return Err(unknown("pad", p));
                }
            }
        }
        for s in &self.sense {
            for p in [&s.tap, &s.reference]
                .into_iter()
                .chain(s.gnd.iter().flatten())
            {
                if board.pad(p).is_none() {
                    return Err(unknown("pad", p));
                }
            }
        }
        for p in self.loops.iter().flat_map(|l| &l.pads) {
            if board.pad(p).is_none() {
                return Err(unknown("pad", p));
            }
        }
        for l in &self.hot_loops {
            let parts = [&l.ic, &l.input_cap].into_iter();
            for r in parts.chain(&l.inductor).chain(&l.output_cap) {
                if board.footprint(r).is_none() {
                    return Err(unknown("ref", r));
                }
            }
            for p in [&l.vin_pin, &l.gnd_pin].into_iter().chain(&l.switch_pin) {
                if board.pad(p).is_none() {
                    return Err(unknown("pad", p));
                }
            }
        }
        for i in &self.ics {
            if board.footprint(&i.reference).is_none() {
                return Err(unknown("ref", &i.reference));
            }
        }
        for d in &self.decoupling {
            for r in d.caps().chain([&d.ic]) {
                if board.footprint(r).is_none() {
                    return Err(unknown("ref", r));
                }
            }
            if let Some(p) = d.power_pin.as_ref().filter(|_| d.listed_pin) {
                if board.pad(p).is_none() {
                    let what = format!("pad '{p}' not found on the board");
                    return Err(LayoutError::input("E1320", what));
                }
            }
            for p in d.power_pin.iter().chain(&d.gnd_pin) {
                if board.pad(p).is_none() {
                    return Err(unknown("pad", p));
                }
            }
        }
        for l in &self.inductors {
            if board.footprint(&l.reference).is_none() {
                return Err(unknown("ref", &l.reference));
            }
        }
        for l in &self.live {
            if let LiveSource::Trace(pads) = &l.source {
                if let Some(p) = pads.iter().find(|p| board.pad(p).is_none()) {
                    return Err(unknown("pad", p));
                }
            }
        }
        self.thermal.check_names(board)?;
        let names = self.entries.iter().map(|e| e.name.as_str());
        let names: BTreeSet<&str> = names
            .chain(self.kelvin.iter().map(|k| k.name.as_str()))
            .chain(self.sense.iter().map(|s| s.name.as_str()))
            .chain(self.hot_loops.iter().map(|l| l.name.as_str()))
            .chain(self.loops.iter().map(|l| l.name.as_str()))
            .chain(self.decoupling.iter().map(|d| d.name.as_str()))
            .chain(self.inductors.iter().map(|l| l.reference.as_str()))
            .chain(self.coils.iter().map(|c| c.name.as_str()))
            .collect();
        for g in &self.groups {
            for m in &g.members {
                if !names.contains(m.as_str()) {
                    return Err(unknown("entry", m));
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn unknown(kind: &str, name: &str) -> LayoutError {
    LayoutError::input("E0703", format!("unknown {kind} '{name}'"))
}

/// Load `explicit`, or `lohuwika-layout.toml` next to the board if it exists, or no config.
pub fn load(explicit: Option<&Path>, board: &Path) -> Result<Config, LayoutError> {
    let path = match explicit {
        Some(p) => p.to_owned(),
        None => {
            let mut p = board.with_file_name(DEFAULT_NAME);
            if !p.is_file() {
                p = board.with_file_name(OLD_DEFAULT_NAME);
            }
            if !p.is_file() {
                return Ok(Config::none());
            }
            p
        }
    };
    let bytes = std::fs::read(&path).map_err(|e| {
        LayoutError::input(
            "E0705",
            format!("cannot read config '{}': {e}", path.display()),
        )
    })?;
    parse(path, &bytes)
}

/// `s` as a TOML string.
pub(crate) fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `new` as `[[decoupling]]` entries for the end of the config file, or for a new one next to the
/// board (`--save-config`, LoHuWiKa#034). Nothing is written yet.
pub(crate) fn add_decoupling(
    cfg: &Config,
    new: &[Decoupling],
    board: &Path,
) -> Result<Added, LayoutError> {
    let fails = |path: &Path, what: &str, e: std::io::Error| {
        LayoutError::input(
            "E0705",
            format!("cannot {what} config '{}': {e}", path.display()),
        )
    };
    let exists = !cfg.path.as_os_str().is_empty();
    let (path, mut bytes) = if exists {
        let bytes = std::fs::read(&cfg.path).map_err(|e| fails(&cfg.path, "read", e))?;
        (cfg.path.clone(), bytes)
    } else {
        (board.with_file_name(DEFAULT_NAME), Vec::new())
    };
    let before = bytes.len();
    let end = if bytes.windows(2).any(|w| w == b"\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut text = String::new();
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        text += end;
    }
    for d in new {
        if before + text.len() > 0 {
            text += end;
        }
        let (cap, ic) = (quoted(&d.cap), quoted(&d.ic));
        text += &format!("[[decoupling]]{end}cap = {cap}{end}ic = {ic}{end}");
    }
    bytes.extend(text.as_bytes());
    Ok(Added {
        config: parse(path, &bytes)?,
        text,
        before: exists.then_some(before as u64),
    })
}

/// Text for the end of a config file.
pub(crate) struct Added {
    /// The config with the new text, as it would be read again.
    pub config: Config,
    text: String,
    /// Length of the file before; `None`: there is no file.
    before: Option<u64>,
}

impl Added {
    /// Only add to the file: a failure cannot lose what is in it.
    pub fn write(&self) -> Result<(), LayoutError> {
        let path = &self.config.path;
        let write = || -> std::io::Result<()> {
            let mut open = std::fs::OpenOptions::new();
            let mut file = open.append(true).create(true).open(path)?;
            file.write_all(self.text.as_bytes())
        };
        write().map_err(|e| {
            LayoutError::input(
                "E0705",
                format!("cannot write config '{}': {e}", path.display()),
            )
        })
    }

    /// Take the text away again, if the file is still as [`Added::write`] left it.
    pub fn undo(&self) {
        let path = &self.config.path;
        if !std::fs::read(path).is_ok_and(|b| sha256::hex(&b) == self.config.sha256) {
            return;
        }
        let _ = match self.before {
            Some(length) => {
                let file = std::fs::OpenOptions::new().write(true).open(path);
                file.and_then(|f| f.set_len(length))
            }
            None => std::fs::remove_file(path),
        };
    }
}

/// Add `[[decoupling]]` entries at the end of the config file, or of a new one next to the board
/// (`--save-config`, LoHuWiKa#034). Returns the config as it is read again. Nothing is written
/// when the result would not be a valid config.
pub fn append_decoupling(
    cfg: &Config,
    new: &[Decoupling],
    board: &Path,
) -> Result<Config, LayoutError> {
    let added = add_decoupling(cfg, new, board)?;
    added.write()?;
    Ok(added.config)
}

fn parse(path: PathBuf, bytes: &[u8]) -> Result<Config, LayoutError> {
    let text = String::from_utf8_lossy(bytes);
    let doc = toml::parse(&text).map_err(|e| invalid(&path, e.pos.line, &e.message))?;
    let mut cfg = Config::none();
    cfg.path = path.clone();
    cfg.sha256 = sha256::hex(bytes);
    for top in &doc.entries {
        match top.key.as_str() {
            "compare" => {
                let t = table(&path, &top.value, "compare")?;
                for e in &t.entries {
                    if e.key != "same_percent" {
                        return Err(unknown_key(&path, &e.key, e.key_span.start.line));
                    }
                    cfg.same_percent = e
                        .value
                        .as_f64()
                        .filter(|v| v.is_finite() && *v >= 0.0)
                        .ok_or_else(|| {
                            invalid(
                                &path,
                                e.key_span.start.line,
                                "same_percent must be a number >= 0",
                            )
                        })?;
                }
            }
            "group" => {
                for g in tables(&path, &top.value, "group")? {
                    for e in &g.entries {
                        if e.key != "name" && e.key != "members" {
                            return Err(unknown_key(&path, &e.key, e.key_span.start.line));
                        }
                    }
                    let line = g.span.start.line;
                    cfg.groups.push(Group {
                        name: group_name(&path, g, &cfg.groups)?,
                        members: str_list(&path, g, "members")?,
                        line,
                    });
                }
            }
            tool if ENTRY_TOOLS.contains(&tool) => {
                let t = table(&path, &top.value, tool)?;
                for e in &t.entries {
                    if e.key != "entry" {
                        return Err(unknown_key(&path, &e.key, e.key_span.start.line));
                    }
                    for en in tables(&path, &e.value, "entry")? {
                        for k in &en.entries {
                            if !ENTRY_KEYS.contains(&k.key.as_str()) {
                                return Err(unknown_key(&path, &k.key, k.key_span.start.line));
                            }
                        }
                        let line = en.span.start.line;
                        cfg.entries.push(Entry {
                            tool: tool.to_owned(),
                            name: req_str(&path, en, "name", line)?,
                            nets: str_list(&path, en, "nets")?,
                            pads: str_list(&path, en, "pads")?,
                            refs: str_list(&path, en, "refs")?,
                            line,
                        });
                    }
                }
            }
            "dc" => {
                let t = table(&path, &top.value, "dc")?;
                for e in &t.entries {
                    let line = e.key_span.start.line;
                    if e.key == "max_iterations" {
                        cfg.dc.max_iterations = e
                            .value
                            .as_i64()
                            .filter(|v| *v >= 1)
                            .map(|v| v as usize)
                            .ok_or_else(|| {
                                invalid(&path, line, "max_iterations must be an integer >= 1")
                            })?;
                        continue;
                    }
                    let (slot, min, what) = match e.key.as_str() {
                        "grid_mm" => (&mut cfg.dc.grid_mm, 0.0, "grid_mm must be a number > 0"),
                        "plating_um" => (
                            &mut cfg.dc.plating_um,
                            0.0,
                            "plating_um must be a number > 0",
                        ),
                        "temperature_c" => (
                            &mut cfg.dc.temperature_c,
                            -234.0,
                            "temperature_c must be a number > -234",
                        ),
                        other => return Err(unknown_key(&path, other, line)),
                    };
                    *slot = e
                        .value
                        .as_f64()
                        .filter(|v| v.is_finite() && *v > min)
                        .ok_or_else(|| invalid(&path, line, what))?;
                }
            }
            "hf" => {
                let t = table(&path, &top.value, "hf")?;
                for e in &t.entries {
                    let line = e.key_span.start.line;
                    if e.key != "peec_grid_mm" {
                        return Err(unknown_key(&path, &e.key, line));
                    }
                    cfg.hf.peec_grid_mm = e
                        .value
                        .as_f64()
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .ok_or_else(|| invalid(&path, line, "peec_grid_mm must be a number > 0"))?;
                }
            }
            "field" => {
                let t = table(&path, &top.value, "field")?;
                for e in &t.entries {
                    let line = e.key_span.start.line;
                    match e.key.as_str() {
                        "ref_net" => {
                            cfg.field.ref_net = Some(
                                e.value
                                    .as_str()
                                    .filter(|s| !s.is_empty())
                                    .ok_or_else(|| {
                                        invalid(&path, line, "ref_net must be a net name")
                                    })?
                                    .to_owned(),
                            );
                        }
                        "via_limit_a" => {
                            cfg.field.via_limit_a = e
                                .value
                                .as_f64()
                                .filter(|v| v.is_finite() && *v > 0.0)
                                .ok_or_else(|| {
                                    invalid(&path, line, "via_limit_a must be a number > 0")
                                })?;
                        }
                        "neck_factor" => {
                            cfg.field.neck_factor = e
                                .value
                                .as_f64()
                                .filter(|v| v.is_finite() && *v > 1.0)
                                .ok_or_else(|| {
                                    invalid(&path, line, "neck_factor must be a number > 1")
                                })?;
                        }
                        "nearfield_mm" => {
                            // A value 0 or below is E0943 of `field --freq` (LoHuWiKa#047).
                            cfg.field.nearfield_mm = e.value.as_f64().ok_or_else(|| {
                                invalid(&path, line, "nearfield_mm must be a number in mm")
                            })?;
                        }
                        other => return Err(unknown_key(&path, other, line)),
                    }
                }
            }
            "crossings" => {
                cfg.crossings = crossings(&path, table(&path, &top.value, "crossings")?)?
            }
            "kelvin" => {
                for t in tables(&path, &top.value, "kelvin")? {
                    cfg.kelvin.push(kelvin(&path, t)?);
                }
            }
            "sense" => {
                for t in tables(&path, &top.value, "sense")? {
                    cfg.sense.push(sense_tap(&path, t)?);
                }
            }
            "loop" => {
                for t in tables(&path, &top.value, "loop")? {
                    cfg.loops.push(current_loop(&path, t)?);
                }
            }
            "decoupling" => {
                for t in tables(&path, &top.value, "decoupling")? {
                    cfg.decoupling.extend(decoupling(&path, t)?);
                }
                same_role(&path, &cfg.decoupling)?;
            }
            "hot_loop" => {
                for t in tables(&path, &top.value, "hot_loop")? {
                    cfg.hot_loops.push(hot_loop(&path, t)?);
                }
            }
            "hot_loop_rules" => {
                let t = table(&path, &top.value, "hot_loop_rules")?;
                cfg.hot_loop_rules = hot_loop_rules(&path, t)?;
            }
            "ic" => {
                for t in tables(&path, &top.value, "ic")? {
                    let new = ic_part(&path, t)?;
                    if cfg.ics.iter().any(|i| i.reference == new.reference) {
                        let what = format!("ic '{}' used twice", new.reference);
                        return Err(invalid(&path, new.line, &what));
                    }
                    cfg.ics.push(new);
                }
            }
            "decoupling_rules" => {
                let t = table(&path, &top.value, "decoupling_rules")?;
                cfg.decoupling_rules = decoupling_rules(&path, t)?;
            }
            "sensitive" => {
                for t in tables(&path, &top.value, "sensitive")? {
                    only_keys(&path, t, &["net"])?;
                    let net = req_str(&path, t, "net", t.span.start.line)?;
                    cfg.sensitive.push(net);
                }
            }
            "inductor" => {
                for t in tables(&path, &top.value, "inductor")? {
                    cfg.inductors.push(inductor(&path, t)?);
                }
            }
            "coil" => {
                for t in tables(&path, &top.value, "coil")? {
                    let new = coil(&path, t)?;
                    let same = |c: &&Coil| c.name.eq_ignore_ascii_case(&new.name);
                    // The same name twice has its own message.
                    if let Some(c) = cfg.coils.iter().find(same).filter(|c| c.name != new.name) {
                        let what = format!(
                            "coil names '{}' and '{}' differ only in case; netlists take them as \
                             the same",
                            c.name, new.name
                        );
                        return Err(invalid(&path, new.line, &what));
                    }
                    cfg.coils.push(new);
                }
            }
            "parasitics" => {
                let t = table(&path, &top.value, "parasitics")?;
                only_keys(&path, t, &["nets", "capacitance"])?;
                cfg.parasitic_nets = str_list(&path, t, "nets")?;
                if let Some(n) = t.get("capacitance") {
                    cfg.capacitance = match n.as_str() {
                        Some("off") => Capacitance::Off,
                        Some("plane") => Capacitance::Plane,
                        Some("full") => Capacitance::Full,
                        _ => {
                            let what = "'capacitance' must be \"off\", \"plane\" or \"full\"";
                            return Err(invalid(&path, n.span.start.line, what));
                        }
                    };
                }
            }
            "stray" => cfg.stray = stray(&path, table(&path, &top.value, "stray")?)?,
            "live" => {
                let t = table(&path, &top.value, "live")?;
                only_keys(&path, t, &["param"])?;
                for e in &t.entries {
                    for t in tables(&path, &e.value, "live.param")? {
                        cfg.live.push(live_param(&path, t)?);
                    }
                }
            }
            "thermal" => cfg
                .thermal
                .settings(&path, table(&path, &top.value, "thermal")?)?,
            "heat_source" => {
                for t in tables(&path, &top.value, "heat_source")? {
                    cfg.thermal.add_heat_source(&path, t)?;
                }
            }
            "fixed_temperature" => {
                for t in tables(&path, &top.value, "fixed_temperature")? {
                    cfg.thermal.add_fixed(&path, t)?;
                }
            }
            "dc_source" | "dc_sink" => {
                let source = top.key == "dc_source";
                for t in tables(&path, &top.value, &top.key)? {
                    let port = dc_port(&path, t, source)?;
                    if source {
                        cfg.dc.sources.push(port);
                    } else {
                        cfg.dc.sinks.push(port);
                    }
                }
            }
            "dc_element" => {
                for t in tables(&path, &top.value, "dc_element")? {
                    cfg.dc.elements.push(dc_element(&path, t)?);
                }
            }
            // `[route]` belongs to `lohuwika route` (LoHuWiKa#107), which checks it.
            "route" => {}
            other => return Err(unknown_key(&path, other, top.key_span.start.line)),
        }
    }
    cfg.thermal.check(&path)?;
    let mut seen = BTreeSet::new();
    let dc_names = cfg
        .dc
        .sources
        .iter()
        .chain(&cfg.dc.sinks)
        .map(|p| (&p.name, p.line))
        .chain(cfg.dc.elements.iter().map(|e| (&e.name, e.line)));
    for (name, line) in cfg
        .entries
        .iter()
        .map(|e| (&e.name, e.line))
        .chain(cfg.groups.iter().map(|g| (&g.name, g.line)))
        .chain(cfg.crossings.classes.iter().map(|c| (&c.name, c.line)))
        .chain(cfg.kelvin.iter().map(|k| (&k.name, k.line)))
        .chain(cfg.sense.iter().map(|s| (&s.name, s.line)))
        .chain(cfg.hot_loops.iter().map(|l| (&l.name, l.line)))
        .chain(cfg.loops.iter().map(|l| (&l.name, l.line)))
        .chain(cfg.decoupling.iter().map(|d| (&d.name, d.line)))
        .chain(cfg.inductors.iter().map(|l| (&l.reference, l.line)))
        .chain(cfg.coils.iter().map(|c| (&c.name, c.line)))
        .chain(dc_names)
    {
        if !seen.insert(name.clone()) {
            return Err(invalid(&path, line, &format!("name '{name}' used twice")));
        }
    }
    for (k, l) in cfg.live.iter().enumerate() {
        let bad = |why: &str| {
            let what = format!("live.param '{}' {why}", l.element);
            Err(invalid(&path, l.line, &what))
        };
        // The names of a netlist do not depend on the case.
        let same = |o: &LiveParam| o.element.eq_ignore_ascii_case(&l.element);
        if cfg.live[..k].iter().any(same) {
            return bad("given twice");
        }
        if let LiveSource::Loop(name) = &l.source {
            if !cfg.loops.iter().any(|c| c.name == *name) {
                return bad(&format!("needs a [[loop]] with the name '{name}'"));
            }
        }
    }
    Ok(cfg)
}

pub(crate) fn unknown_key(path: &Path, key: &str, line: usize) -> LayoutError {
    LayoutError::input(
        "E0702",
        format!("unknown key '{key}' in {}:{line}", path.display()),
    )
}

/// E0702 for the first key of `t` that is not in `known`.
pub(crate) fn only_keys(path: &Path, t: &Table, known: &[&str]) -> Result<(), LayoutError> {
    let wrong = t.entries.iter().find(|k| !known.contains(&k.key.as_str()));
    wrong.map_or(Ok(()), |k| {
        Err(unknown_key(path, &k.key, k.key_span.start.line))
    })
}

pub(crate) fn invalid(path: &Path, line: usize, what: &str) -> LayoutError {
    LayoutError::input(
        "E0705",
        format!("invalid config {}:{line}: {what}", path.display()),
    )
}

fn table<'a>(path: &Path, n: &'a Node, key: &str) -> Result<&'a Table, LayoutError> {
    n.as_table()
        .ok_or_else(|| invalid(path, n.span.start.line, &format!("'{key}' must be a table")))
}

fn tables<'a>(path: &Path, n: &'a Node, key: &str) -> Result<Vec<&'a Table>, LayoutError> {
    let err = || {
        invalid(
            path,
            n.span.start.line,
            &format!("'{key}' must be an array of tables ([[{key}]])"),
        )
    };
    let items = n.as_array().ok_or_else(err)?;
    items.iter().map(|i| i.as_table().ok_or_else(err)).collect()
}

pub(crate) fn req_str(
    path: &Path,
    t: &Table,
    key: &str,
    line: usize,
) -> Result<String, LayoutError> {
    match t.get(key) {
        Some(n) => n
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| {
                invalid(
                    path,
                    n.span.start.line,
                    &format!("'{key}' must be a non-empty string"),
                )
            }),
        None => Err(invalid(path, line, &format!("'{key}' missing"))),
    }
}

/// Name of a `[[group]]`. It is part of the file name of a baseline (LoHuWiKa#306). The rules of all
/// systems count everywhere, so that a config works on each of them.
fn group_name(path: &Path, t: &Table, before: &[Group]) -> Result<String, LayoutError> {
    let line = t.span.start.line;
    let name = req_str(path, t, "name", line)?;
    let line = t.get("name").map_or(line, |n| n.span.start.line);
    let refused = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
    if name.contains("..") || name.contains(refused) {
        let what = format!(
            "group name {name:?} cannot be part of a file name (not allowed: .. / \\ : * ? \" < > | \
             and control characters)"
        );
        return Err(invalid(path, line, &what));
    }
    let lower = name.to_lowercase();
    // The same name twice has its own message.
    let mut others = before.iter().filter(|g| g.name != name);
    if let Some(g) = others.find(|g| g.name.to_lowercase() == lower) {
        let what = format!(
            "group names '{}' and '{name}' differ only in case; their baselines would share one file",
            g.name
        );
        return Err(invalid(path, line, &what));
    }
    Ok(name)
}

/// As [`req_str`], `None` without the key.
fn opt_str(path: &Path, t: &Table, key: &str, line: usize) -> Result<Option<String>, LayoutError> {
    let given = t.get(key).is_some();
    given.then(|| req_str(path, t, key, line)).transpose()
}

pub(crate) fn str_list(path: &Path, t: &Table, key: &str) -> Result<Vec<String>, LayoutError> {
    let Some(n) = t.get(key) else {
        return Ok(Vec::new());
    };
    let err = || {
        invalid(
            path,
            n.span.start.line,
            &format!("'{key}' must be an array of strings"),
        )
    };
    match &n.data {
        Data::Array(items) => items
            .iter()
            .map(|i| i.as_str().map(str::to_owned).ok_or_else(err))
            .collect(),
        _ => Err(err()),
    }
}

const PORT_KEYS: [&str; 8] = [
    "name",
    "pad",
    "layer",
    "from",
    "to",
    "current",
    "voltage",
    "resistance",
];

/// `[crossings]` with its `[[crossings.class]]` (E0730 for a current of 0 or below).
fn crossings(path: &Path, t: &Table) -> Result<CrossingsConfig, LayoutError> {
    let mut c = CrossingsConfig::default();
    for e in &t.entries {
        let line = e.key_span.start.line;
        let slot = match e.key.as_str() {
            "default_width_mm" => &mut c.default_width_mm,
            "clearance_mm" => &mut c.clearance_mm,
            "copper_um" => &mut c.copper_um,
            "delta_t_k" => &mut c.delta_t_k,
            "exclude_nets" => {
                c.exclude_nets = str_list(path, t, "exclude_nets")?;
                continue;
            }
            "class" => {
                for t in tables(path, &e.value, "crossings.class")? {
                    c.classes.push(net_class(path, t)?);
                }
                continue;
            }
            other => return Err(unknown_key(path, other, line)),
        };
        // Only the clearance may be 0.
        let zero = e.key == "clearance_mm";
        let ok = |v: &f64| v.is_finite() && (*v > 0.0 || zero && *v == 0.0);
        *slot = e.value.as_f64().filter(ok).ok_or_else(|| {
            let sign = if zero { ">=" } else { ">" };
            invalid(path, line, &format!("{} must be a number {sign} 0", e.key))
        })?;
    }
    Ok(c)
}

fn net_class(path: &Path, t: &Table) -> Result<NetClass, LayoutError> {
    only_keys(path, t, &["name", "nets", "width_mm", "current_a"])?;
    let line = t.span.start.line;
    let name = req_str(path, t, "name", line)?;
    let nets = str_list(path, t, "nets")?;
    let (width_mm, current_a) = (number(path, t, "width_mm")?, number(path, t, "current_a")?);
    let bad = |why: &str| invalid(path, line, &format!("crossings.class '{name}' needs {why}"));
    let Some(first) = nets.first() else {
        return Err(bad("'nets'"));
    };
    if current_a.is_some_and(|i| i <= 0.0) {
        return Err(LayoutError::input(
            "E0730",
            format!("current_a must be > 0 for net '{first}'"),
        ));
    }
    if width_mm.is_some_and(|w| w <= 0.0) || width_mm.or(current_a).is_none() {
        return Err(bad("'width_mm' > 0 or 'current_a' > 0"));
    }
    Ok(NetClass {
        name,
        nets,
        width_mm,
        current_a,
        line,
    })
}

/// One `[[kelvin]]` (E0741 for a wrong number of pads).
fn kelvin(path: &Path, t: &Table) -> Result<KelvinShunt, LayoutError> {
    let line = t.span.start.line;
    let name = req_str(path, t, "name", line)?;
    let pads = |key: &str| -> Result<Option<[String; 2]>, LayoutError> {
        if t.get(key).is_none() {
            return Ok(None);
        }
        let pads = <[String; 2]>::try_from(str_list(path, t, key)?);
        pads.map(Some).map_err(|_| {
            let what = format!("kelvin '{name}': {key} needs exactly 2 pads");
            LayoutError::input("E0741", what)
        })
    };
    let mut k = KelvinShunt {
        shunt: req_str(path, t, "shunt", line)?,
        sense: pads("sense")?,
        meas: pads("meas")?,
        center_tol: 0.15,
        max_gap_mm: 1.0,
        max_length_diff_mm: 2.0,
        max_pair_area_mm2: 10.0,
        max_error_pct: 1.0,
        line,
        name: name.clone(),
    };
    for e in &t.entries {
        let slot = match e.key.as_str() {
            "name" | "shunt" | "sense" | "meas" => continue,
            "center_tol" => &mut k.center_tol,
            "max_gap_mm" => &mut k.max_gap_mm,
            "max_length_diff_mm" => &mut k.max_length_diff_mm,
            "max_pair_area_mm2" => &mut k.max_pair_area_mm2,
            "max_error_pct" => &mut k.max_error_pct,
            other => return Err(unknown_key(path, other, e.key_span.start.line)),
        };
        *slot = above_zero(path, e)?;
    }
    Ok(k)
}

/// One `[[sense]]`.
fn sense_tap(path: &Path, t: &Table) -> Result<SenseTap, LayoutError> {
    let known = ["name", "tap", "ref", "gnd_tap", "gnd_ref", "max_error_mv"];
    only_keys(path, t, &known)?;
    let line = t.span.start.line;
    let name = req_str(path, t, "name", line)?;
    let gnd = match (t.get("gnd_tap"), t.get("gnd_ref")) {
        (None, None) => None,
        (Some(_), Some(_)) => Some([
            req_str(path, t, "gnd_tap", line)?,
            req_str(path, t, "gnd_ref", line)?,
        ]),
        _ => {
            let what = format!("sense '{name}' needs both 'gnd_tap' and 'gnd_ref' or none");
            return Err(invalid(path, line, &what));
        }
    };
    let max_error_mv = number(path, t, "max_error_mv")?.unwrap_or(5.0);
    if max_error_mv <= 0.0 {
        return Err(invalid(path, line, "max_error_mv must be a number > 0"));
    }
    Ok(SenseTap {
        tap: req_str(path, t, "tap", line)?,
        reference: req_str(path, t, "ref", line)?,
        gnd,
        max_error_mv,
        line,
        name,
    })
}

/// One `[[loop]]` (E0710 for fewer than 3 pads).
fn current_loop(path: &Path, t: &Table) -> Result<CurrentLoop, LayoutError> {
    let known = [
        "name",
        "pads",
        "max_area_mm2",
        "current_signal",
        "default_width_mm",
    ];
    only_keys(path, t, &known)?;
    let line = t.span.start.line;
    let positive = |key: &str| positive(path, t, key, line);
    let l = CurrentLoop {
        name: req_str(path, t, "name", line)?,
        pads: str_list(path, t, "pads")?,
        max_area_mm2: positive("max_area_mm2")?,
        current_signal: opt_str(path, t, "current_signal", line)?,
        default_width_mm: positive("default_width_mm")?.unwrap_or(DEFAULT_WIDTH_MM),
        line,
    };
    if l.pads.len() < 3 {
        let what = format!("loop '{}' needs at least 3 pads", l.name);
        return Err(LayoutError::input("E0710", what));
    }
    Ok(l)
}

/// `key` of `t`: a pad of the part `ic`, or none.
fn pin_of(path: &Path, t: &Table, key: &str, ic: &str) -> Result<Option<String>, LayoutError> {
    if t.get(key).is_none() {
        return Ok(None);
    }
    let pin = req_str(path, t, key, t.span.start.line)?;
    pad_of(path, t, key, ic, &pin)?;
    Ok(Some(pin))
}

/// `pin` must name a pad of the part `ic`.
fn pad_of(path: &Path, t: &Table, key: &str, ic: &str, pin: &str) -> Result<(), LayoutError> {
    if pin.split_once('.').map(|p| p.0) == Some(ic) {
        return Ok(());
    }
    let what = format!("'{key}' must be a pad of {ic}, got '{pin}'");
    Err(invalid(path, t.span.start.line, &what))
}

/// One `[[decoupling]]`: one entry, or one per pin of `power_pins`.
fn decoupling(path: &Path, t: &Table) -> Result<Vec<Decoupling>, LayoutError> {
    let known = [
        "cap",
        "ic",
        "power_pin",
        "gnd_pin",
        "power_pins",
        "caps",
        "shared",
        "role",
    ];
    only_keys(path, t, &known)?;
    let line = t.span.start.line;
    let bad = |what: &str| invalid(path, line, what);
    let caps = str_list(path, t, "caps")?;
    let listed = t.get("caps").is_some();
    let caps = match (listed, t.get("cap")) {
        (true, Some(_)) => return Err(bad("'cap' and 'caps' do not go together")),
        (true, None) if caps.is_empty() => return Err(bad("'caps' is empty")),
        (true, None) => caps,
        (false, _) => vec![req_str(path, t, "cap", line)?],
    };
    let ic = req_str(path, t, "ic", line)?;
    if caps.contains(&ic) {
        return Err(bad(if listed {
            "'caps' must not contain 'ic'"
        } else {
            "'cap' and 'ic' must be two parts"
        }));
    }
    let shared = match t.get("shared") {
        None => false,
        Some(n) => match n.data {
            Data::Bool(b) => b,
            _ => return Err(bad("'shared' must be true or false")),
        },
    };
    let several = t.get("power_pins").is_some();
    if !several && (listed || t.get("shared").is_some()) {
        return Err(bad("'caps' and 'shared' need 'power_pins'"));
    }
    let role = opt_str(path, t, "role", line)?;
    let power_pin = pin_of(path, t, "power_pin", &ic)?;
    let gnd_pin = pin_of(path, t, "gnd_pin", &ic)?;
    if !several {
        return Ok(vec![Decoupling {
            power_pin,
            gnd_pin,
            role,
            line,
            ..Decoupling::new(&caps[0], &ic)
        }]);
    }
    if power_pin.is_some() || role.is_some() {
        let key = if role.is_some() { "role" } else { "power_pin" };
        return Err(bad(&format!("'{key}' and 'power_pins' do not go together")));
    }
    let pins = str_list(path, t, "power_pins")?;
    if pins.is_empty() {
        return Err(bad("'power_pins' is empty"));
    }
    if listed && !shared && caps.len() != pins.len() {
        let what = format!(
            "{} 'caps' for {} 'power_pins'; give one per pin, or shared = true",
            caps.len(),
            pins.len()
        );
        return Err(bad(&what));
    }
    let mut out = Vec::new();
    for (k, pin) in pins.into_iter().enumerate() {
        pad_of(path, t, "power_pins", &ic, &pin)?;
        let own = if shared || !listed {
            &caps[0]
        } else {
            &caps[k]
        };
        let label = if shared { caps.join("+") } else { own.clone() };
        out.push(Decoupling {
            name: format!("{label}:{pin}"),
            shared: if shared { caps.clone() } else { Vec::new() },
            listed_pin: true,
            power_pin: Some(pin),
            gnd_pin: gnd_pin.clone(),
            line,
            ..Decoupling::new(own, &ic)
        });
    }
    Ok(out)
}

/// A role of an IC belongs to one entry.
fn same_role(path: &Path, list: &[Decoupling]) -> Result<(), LayoutError> {
    let mut seen = BTreeSet::new();
    for d in list {
        let Some(role) = &d.role else { continue };
        if !seen.insert((&d.ic, role)) {
            let what = format!("role '{role}' of {} used twice", d.ic);
            return Err(invalid(path, d.line, &what));
        }
    }
    Ok(())
}

/// One `[[hot_loop]]`.
fn hot_loop(path: &Path, t: &Table) -> Result<HotLoop, LayoutError> {
    let known = [
        "ic",
        "input_cap",
        "vin_pin",
        "gnd_pin",
        "switch_pin",
        "inductor",
        "output_cap",
    ];
    only_keys(path, t, &known)?;
    let line = t.span.start.line;
    let ic = req_str(path, t, "ic", line)?;
    let input_cap = req_str(path, t, "input_cap", line)?;
    let pin = |key: &str| {
        let pin = req_str(path, t, key, line)?;
        pad_of(path, t, key, &ic, &pin).map(|()| pin)
    };
    let (vin_pin, gnd_pin) = (pin("vin_pin")?, pin("gnd_pin")?);
    let part = |key: &str| opt_str(path, t, key, line);
    let l = HotLoop {
        name: format!("hot:{input_cap}:{vin_pin}"),
        switch_pin: pin_of(path, t, "switch_pin", &ic)?,
        inductor: part("inductor")?,
        output_cap: part("output_cap")?,
        ic,
        input_cap,
        vin_pin,
        gnd_pin,
        line,
    };
    let parts = [&l.ic, &l.input_cap].into_iter();
    let parts: Vec<&String> = parts.chain(&l.inductor).chain(&l.output_cap).collect();
    if (1..parts.len()).any(|k| parts[..k].contains(&parts[k])) {
        let what = "'ic', 'input_cap', 'inductor' and 'output_cap' must be different parts";
        return Err(invalid(path, line, what));
    }
    Ok(l)
}

/// `[hot_loop_rules]`.
fn hot_loop_rules(path: &Path, t: &Table) -> Result<HotLoopRules, LayoutError> {
    let mut r = HotLoopRules::default();
    for e in &t.entries {
        let line = e.key_span.start.line;
        let slot = match e.key.as_str() {
            "good_area_mm2" => &mut r.good_area_mm2,
            "ok_area_mm2" => &mut r.ok_area_mm2,
            other => return Err(unknown_key(path, other, line)),
        };
        *slot = above_zero(path, e)?;
    }
    if r.ok_area_mm2 < r.good_area_mm2 {
        let what = format!(
            "ok_area_mm2 ({}) must not be below good_area_mm2 ({})",
            r.ok_area_mm2, r.good_area_mm2
        );
        return Err(invalid(path, t.span.start.line, &what));
    }
    Ok(r)
}

/// One `[[ic]]`.
fn ic_part(path: &Path, t: &Table) -> Result<IcPart, LayoutError> {
    only_keys(path, t, &["ref", "part"])?;
    let line = t.span.start.line;
    Ok(IcPart {
        reference: req_str(path, t, "ref", line)?,
        part: req_str(path, t, "part", line)?,
        line,
    })
}

fn decoupling_rules(path: &Path, t: &Table) -> Result<DecouplingRules, LayoutError> {
    let mut r = DecouplingRules::default();
    for e in &t.entries {
        let line = e.key_span.start.line;
        let slot = match e.key.as_str() {
            "good_distance_mm" => &mut r.good_distance_mm,
            "good_area_mm2" => &mut r.good_area_mm2,
            "ok_distance_mm" => &mut r.ok_distance_mm,
            "ok_area_mm2" => &mut r.ok_area_mm2,
            other => return Err(unknown_key(path, other, line)),
        };
        *slot = above_zero(path, e)?;
    }
    for (key, good, ok) in [
        ("distance_mm", r.good_distance_mm, r.ok_distance_mm),
        ("area_mm2", r.good_area_mm2, r.ok_area_mm2),
    ] {
        if ok < good {
            let what = format!("ok_{key} ({ok}) must not be below good_{key} ({good})");
            return Err(invalid(path, t.span.start.line, &what));
        }
    }
    Ok(r)
}

/// One `[[inductor]]`.
fn inductor(path: &Path, t: &Table) -> Result<StrayInductor, LayoutError> {
    let known = [
        "ref",
        "part",
        "ripple_a",
        "f_hz",
        "current_signal",
        "body_mm",
        "height_mm",
        "gap_height_mm",
    ];
    only_keys(path, t, &known)?;
    let line = t.span.start.line;
    let positive = |key: &str| positive(path, t, key, line);
    let ripple = match (positive("ripple_a")?, positive("f_hz")?) {
        (Some(ripple), Some(f)) => Some((ripple, f)),
        (None, None) => None,
        _ => {
            let what = "inductor needs both 'ripple_a' and 'f_hz' or none";
            return Err(invalid(path, line, what));
        }
    };
    let size = t.get("body_mm").is_some();
    let body_mm = size.then(|| point(path, t, "body_mm", line)).transpose()?;
    if body_mm.is_some_and(|(x, y)| x <= 0.0 || y <= 0.0) {
        return Err(invalid(path, line, "body_mm must be two numbers > 0"));
    }
    let gap_height_mm = number(path, t, "gap_height_mm")?.unwrap_or(0.0);
    if gap_height_mm < 0.0 {
        return Err(invalid(path, line, "gap_height_mm must be a number >= 0"));
    }
    Ok(StrayInductor {
        reference: req_str(path, t, "ref", line)?,
        part: req_str(path, t, "part", line)?,
        ripple,
        current_signal: opt_str(path, t, "current_signal", line)?,
        body_mm,
        height_mm: positive("height_mm")?,
        gap_height_mm,
        line,
    })
}

/// `[stray]`.
fn stray(path: &Path, t: &Table) -> Result<StrayRules, LayoutError> {
    let mut r = StrayRules::default();
    for e in &t.entries {
        let line = e.key_span.start.line;
        let slot = match e.key.as_str() {
            "gap_factor" => &mut r.gap_factor,
            "outer_gap_mm" => &mut r.outer_gap_mm,
            other => return Err(unknown_key(path, other, line)),
        };
        *slot = above_zero(path, e)?;
    }
    Ok(r)
}

/// One `[[live.param]]`.
fn live_param(path: &Path, t: &Table) -> Result<LiveParam, LayoutError> {
    only_keys(path, t, &["element", "source"])?;
    let line = t.span.start.line;
    let element = req_str(path, t, "element", line)?;
    let text = req_str(path, t, "source", line)?;
    let source = match text.split_once(':') {
        Some(("loop", name)) if !name.is_empty() => Some(LiveSource::Loop(name.to_owned())),
        Some(("dc", pads)) => pads
            .split_once(':')
            .filter(|(a, b)| !a.is_empty() && !b.is_empty() && a != b)
            .map(|(a, b)| LiveSource::Trace([a.to_owned(), b.to_owned()])),
        _ => None,
    };
    let source = source.ok_or_else(|| {
        let what =
            format!("'source' must be \"dc:<REF.PAD>:<REF.PAD>\" or \"loop:<name>\", got '{text}'");
        invalid(path, line, &what)
    })?;
    Ok(LiveParam {
        element,
        source,
        line,
    })
}

/// One `[[coil]]`.
fn coil(path: &Path, t: &Table) -> Result<Coil, LayoutError> {
    only_keys(path, t, &["name", "from", "to", "use"])?;
    let line = t.span.start.line;
    let name = req_str(path, t, "name", line)?;
    let good = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if !name.chars().all(good) || !name.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        let what = format!(
            "coil name {name:?} cannot be a name in a netlist (allowed: letters, digits, _ and -, \
             first a letter or a digit)"
        );
        return Err(invalid(path, line, &what));
    }
    let end = |key: &str| -> Result<DcPlace, LayoutError> {
        let what = format!(
            "coil '{name}' needs '{key}': a pad \"REF.PAD\", or an area \
             {{ layer = \"F.Cu\", from = [x, y], to = [x, y] }}"
        );
        let n = t.get(key).ok_or_else(|| invalid(path, line, &what))?;
        if let Some(area) = n.as_table() {
            only_keys(path, area, &["layer", "from", "to"])?;
            let line = n.span.start.line;
            return Ok(DcPlace::Area {
                layer: req_str(path, area, "layer", line)?,
                from: point(path, area, "from", line)?,
                to: point(path, area, "to", line)?,
            });
        }
        let pad = n.as_str().filter(|s| !s.is_empty());
        pad.map(|p| DcPlace::Pad(p.to_owned()))
            .ok_or_else(|| invalid(path, n.span.start.line, &what))
    };
    let (from, to) = (end("from")?, end("to")?);
    let together = match (&from, &to) {
        (DcPlace::Pad(a), DcPlace::Pad(b)) => a == b,
        (
            DcPlace::Area { layer, from, to },
            DcPlace::Area {
                layer: other,
                from: a,
                to: b,
            },
        ) => {
            let apart = |p: f64, q: f64, r: f64, s: f64| p.max(q) < r.min(s) || r.max(s) < p.min(q);
            layer == other && !apart(from.0, to.0, a.0, b.0) && !apart(from.1, to.1, a.1, b.1)
        }
        _ => false,
    };
    if together {
        let what = format!("coil '{name}': 'from' and 'to' are the same copper");
        return Err(invalid(path, line, &what));
    }
    let (mut tracks, mut zones) = (true, true);
    if t.get("use").is_some() {
        let kinds = str_list(path, t, "use")?;
        if kinds.is_empty() || kinds.iter().any(|k| k != "tracks" && k != "zones") {
            let what = format!("coil '{name}': 'use' must list \"tracks\", \"zones\" or both");
            return Err(invalid(path, line, &what));
        }
        let given = |kind: &str| kinds.iter().any(|k| k == kind);
        (tracks, zones) = (given("tracks"), given("zones"));
    }
    Ok(Coil {
        name,
        from,
        to,
        tracks,
        zones,
        line,
    })
}

/// One `[[dc_source]]` (`source`) or `[[dc_sink]]`.
fn dc_port(path: &Path, t: &Table, source: bool) -> Result<DcPort, LayoutError> {
    only_keys(path, t, &PORT_KEYS)?;
    let line = t.span.start.line;
    let kind = if source { "dc_source" } else { "dc_sink" };
    let name = req_str(path, t, "name", line)?;
    let place = match (t.get("pad"), t.get("layer")) {
        (Some(_), None) => DcPlace::Pad(req_str(path, t, "pad", line)?),
        (None, Some(_)) => DcPlace::Area {
            layer: req_str(path, t, "layer", line)?,
            from: point(path, t, "from", line)?,
            to: point(path, t, "to", line)?,
        },
        _ => {
            return Err(invalid(
                path,
                line,
                &format!("{kind} '{name}' needs 'pad' or 'layer' with 'from' and 'to'"),
            ))
        }
    };
    let current = number(path, t, "current")?;
    let voltage = number(path, t, "voltage")?;
    let resistance = number(path, t, "resistance")?;
    if source {
        if current.is_some() == voltage.is_some() {
            return Err(invalid(
                path,
                line,
                &format!("dc_source '{name}' needs either 'current' or 'voltage'"),
            ));
        }
        if resistance.is_some() {
            return Err(invalid(
                path,
                line,
                &format!("dc_source '{name}' has no 'resistance'"),
            ));
        }
    } else if current.is_some() {
        return Err(invalid(
            path,
            line,
            &format!("dc_sink '{name}' has no 'current'"),
        ));
    }
    if resistance.is_some_and(|r| r <= 0.0) {
        return Err(invalid(path, line, "resistance must be > 0"));
    }
    Ok(DcPort {
        name,
        place,
        current,
        voltage: if source {
            voltage
        } else {
            voltage.or(Some(0.0))
        },
        resistance,
        line,
    })
}

fn dc_element(path: &Path, t: &Table) -> Result<DcElement, LayoutError> {
    only_keys(path, t, &["name", "pads", "resistance"])?;
    let line = t.span.start.line;
    let name = req_str(path, t, "name", line)?;
    let pads = str_list(path, t, "pads")?;
    let [a, b] = <[String; 2]>::try_from(pads).map_err(|_| {
        invalid(
            path,
            line,
            &format!("dc_element '{name}' needs 'pads' with two pads"),
        )
    })?;
    let resistance = number(path, t, "resistance")?
        .filter(|r| *r > 0.0)
        .ok_or_else(|| {
            invalid(
                path,
                line,
                &format!("dc_element '{name}' needs 'resistance' > 0"),
            )
        })?;
    Ok(DcElement {
        name,
        pads: [a, b],
        resistance,
        line,
    })
}

pub(crate) fn number(path: &Path, t: &Table, key: &str) -> Result<Option<f64>, LayoutError> {
    match t.get(key) {
        None => Ok(None),
        Some(n) => n
            .as_f64()
            .filter(|v| v.is_finite())
            .map(Some)
            .ok_or_else(|| {
                invalid(
                    path,
                    n.span.start.line,
                    &format!("'{key}' must be a number"),
                )
            }),
    }
}

/// As [`number`], but only above 0.
pub(crate) fn positive(
    path: &Path,
    t: &Table,
    key: &str,
    line: usize,
) -> Result<Option<f64>, LayoutError> {
    match number(path, t, key)? {
        Some(v) if v <= 0.0 => Err(invalid(path, line, &format!("{key} must be a number > 0"))),
        v => Ok(v),
    }
}

/// The value of the entry `e`, a number above 0.
fn above_zero(path: &Path, e: &toml::Entry) -> Result<f64, LayoutError> {
    let ok = |v: &f64| v.is_finite() && *v > 0.0;
    e.value.as_f64().filter(ok).ok_or_else(|| {
        let what = format!("{} must be a number > 0", e.key);
        invalid(path, e.key_span.start.line, &what)
    })
}

pub(crate) fn point(
    path: &Path,
    t: &Table,
    key: &str,
    line: usize,
) -> Result<(f64, f64), LayoutError> {
    let err = |l: usize| invalid(path, l, &format!("'{key}' must be [x, y] in mm"));
    let n = t.get(key).ok_or_else(|| err(line))?;
    match n.as_array() {
        Some([x, y]) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Ok((x, y)),
            _ => Err(err(n.span.start.line)),
        },
        _ => Err(err(n.span.start.line)),
    }
}

#[cfg(test)]
mod tests;
