// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Typed view of a part file for the simulation (LoHuWiKa#010): parameters, features, model
//! and reference tests as plain data.
//!
//! [`PartDef::from_info`] reads a part that [`check_part_file`](super::check_part_file)
//! accepted. It does not check again: a missing or odd value becomes a default here, so
//! callers must use it only for parts without errors.
//!
//! ```
//! use lohuwika_libformat::part::def::{ModelKind, PartDef, RawValue};
//! use lohuwika_libformat::part::PartInfo;
//! let info = PartInfo {
//!     loaded: true,
//!     id: "r".into(),
//!     content: r#"
//! [[pins]]
//! name = "p"
//! [[parameters]]
//! name = "r"
//! type = "real"
//! unit = "Ohm"
//! default = "4.7 kOhm"
//! [model]
//! kind = "primitive"
//! element = "R"
//! nodes = ["p", "0"]
//! params = { r = "{r}" }
//! "#.into(),
//!     ..PartInfo::default()
//! };
//! let def = PartDef::from_info(&info).unwrap();
//! assert_eq!(def.model.kind, ModelKind::Primitive);
//! assert_eq!(def.params[0].default, RawValue::Number(4700.0));
//! assert_eq!(def.model.elements[0].params[0].1, RawValue::Expr("r".into()));
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::fuse::FuseDef;
use super::info::{InductorInfo, PartInfo};
use crate::csv::load_csv;
use crate::diag::Diagnostics;
use crate::toml::{self, Data, Node, Pos, Table};
use crate::units::{parse_quantity, QuantityError};

/// A value as written: numbers and quantities are converted, `{...}` is an expression.
#[derive(Debug, Clone, PartialEq)]
pub enum RawValue {
    /// Number or quantity string in SI units.
    Number(f64),
    /// Boolean.
    Bool(bool),
    /// Text that is not a quantity (string and enum parameters).
    Text(String),
    /// Expression of SPEC section 15, without the braces.
    Expr(String),
}

impl RawValue {
    fn from_node(n: &Node) -> Self {
        match &n.data {
            Data::Bool(b) => Self::Bool(*b),
            Data::Str(s) => {
                let t = s.trim();
                if let Some(x) = t.strip_prefix('{').and_then(|x| x.strip_suffix('}')) {
                    return Self::Expr(x.to_owned());
                }
                let q = parse_quantity(s);
                if q.kind() == QuantityError::None {
                    Self::Number(q.q.value)
                } else {
                    Self::Text(s.clone())
                }
            }
            _ => Self::Number(n.as_f64().unwrap_or(0.0)),
        }
    }
}

/// `[[parameters]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamDef {
    /// Name.
    pub name: String,
    /// `real`, `integer`, `boolean`, `string` or `enum`.
    pub ty: String,
    /// Unit of the value (SPEC section 5.3); `1` when the file gives none.
    pub unit: String,
    /// Default value; strings and enums are always [`RawValue::Text`].
    pub default: RawValue,
    /// Smallest allowed value.
    pub min: Option<f64>,
    /// Largest allowed value.
    pub max: Option<f64>,
    /// May be set per instance.
    pub adjustable: bool,
    /// Allowed words of an `enum`.
    pub choices: Vec<String>,
    /// Feature the parameter belongs to.
    pub feature: Option<String>,
}

/// `[[features]]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureDef {
    /// Name.
    pub name: String,
    /// On without a switch on the instance.
    pub default: bool,
    /// Features switched on together with this one.
    pub requires: Vec<String>,
}

/// `[model] kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelKind {
    /// One built-in element.
    Primitive,
    /// Network of elements and parts.
    Subcircuit,
    /// Outputs given by expressions.
    Behavioral,
    /// Consumer (SPEC section 10).
    Load,
    /// Interference generator (SPEC section 12).
    NoiseSource,
}

impl ModelKind {
    /// The word used in part files.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Primitive => "primitive",
            Self::Subcircuit => "subcircuit",
            Self::Behavioral => "behavioral",
            Self::Load => "load",
            Self::NoiseSource => "noise_source",
        }
    }
}

/// Nodes of an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeList {
    /// In element or pin order.
    Ordered(Vec<String>),
    /// Pin name to node (part instances only).
    ByPin(Vec<(String, String)>),
}

/// What an element is.
#[derive(Debug, Clone, PartialEq)]
pub enum ElementKind {
    /// Built-in element `letter` with its polarity (`""` without).
    Primitive {
        /// `R`, `C`, `SW`, ...
        letter: String,
        /// `npn`, `pnp`, `nmos`, `pmos` or empty.
        polarity: String,
    },
    /// `B` source: voltage or current given by an expression.
    Source {
        /// Voltage source, else current source.
        voltage: bool,
        /// Expression.
        expr: String,
    },
    /// Charge element (LoHuWiKa#216): the charge `q` in C between its two nodes, an
    /// expression of `V()` and parameters; its current is `dq/dt`.
    Charge {
        /// Expression of the charge.
        q: String,
    },
    /// Instance of another part.
    Part {
        /// Part id.
        id: String,
        /// Feature switches.
        features: Vec<(String, bool)>,
    },
}

/// `[[model.elements]]`, `[[tests.elements]]` or the element of a `primitive` part.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementDef {
    /// Name; empty for the element of a `primitive` part.
    pub name: String,
    /// Kind with its own keys.
    pub kind: ElementKind,
    /// Nodes.
    pub nodes: NodeList,
    /// Element or instance parameters, in file order.
    pub params: Vec<(String, RawValue)>,
    /// The strings in `params` as written: a word such as `10k` is a quantity too.
    pub texts: Vec<(String, String)>,
    /// Feature the element belongs to.
    pub feature: Option<String>,
    /// `when_disabled = "short"`.
    pub short: bool,
    /// Position in the part file.
    pub pos: Pos,
}

/// `[[model.signals]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct SignalDef {
    /// Name.
    pub name: String,
    /// Expression.
    pub expr: String,
    /// Low-pass time constant in s.
    pub tau: Option<RawValue>,
    /// Lowest and highest value of the low-pass state (LoHuWiKa#150).
    pub min: Option<RawValue>,
    /// See [`min`](Self::min).
    pub max: Option<RawValue>,
    /// Unit, `1` when not given.
    pub unit: String,
    /// Position in the part file.
    pub pos: Pos,
}

/// Kind of a `[[model.outputs]]` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputSource {
    /// Voltage source.
    Voltage,
    /// Current source.
    Current,
    /// Switch.
    Switch,
}

/// `[[model.outputs]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputDef {
    /// Name.
    pub name: String,
    /// Kind.
    pub source: OutputSource,
    /// The two nodes.
    pub nodes: Vec<String>,
    /// Expression.
    pub expr: String,
    /// Series resistance (voltage only).
    pub r_out: Option<RawValue>,
    /// Closed resistance (switch only).
    pub ron: Option<RawValue>,
    /// Open resistance (switch only).
    pub roff: Option<RawValue>,
    /// Feature the output belongs to.
    pub feature: Option<String>,
    /// Position in the part file.
    pub pos: Pos,
}

/// Value of a curve between two points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpolation {
    /// Straight line.
    Linear,
    /// Value of the left point.
    Step,
    /// Monotone cubic (Fritsch-Carlson).
    Cubic,
}

/// Value of a curve outside of its points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extrapolation {
    /// Value of the nearest end point.
    Clamp,
    /// Continues the first or last segment.
    Linear,
    /// 0.
    Zero,
    /// Not allowed.
    Error,
}

/// `[[curves]]` with the two columns of its data file.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveDef {
    /// Name.
    pub name: String,
    /// Strictly increasing, at least two.
    pub x: Vec<f64>,
    /// As many as `x`.
    pub y: Vec<f64>,
    /// Unit of `x`.
    pub x_unit: String,
    /// Between the points.
    pub interpolation: Interpolation,
    /// Outside of the points.
    pub extrapolation: Extrapolation,
}

/// Quantity a load branch sets.
#[derive(Debug, Clone, PartialEq)]
pub enum BranchQuantity {
    /// Current in A.
    Current,
    /// Resistance in Ohm.
    Resistance,
    /// Power in W; a resistor below `v_min`, 0.5 V when not given.
    Power {
        /// Lowest voltage with the full power.
        v_min: Option<RawValue>,
    },
}

/// Where the value of a load branch comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum BranchMode {
    /// Constant of the run.
    Fixed(RawValue),
    /// Curve `curve` at `input`.
    Curve {
        /// Name of the curve.
        curve: String,
        /// Expression.
        input: String,
    },
    /// Expression.
    Formula(String),
    /// Set by the states of the state machine; this value where a state sets none.
    StateMachine(Option<RawValue>),
}

/// `[[model.branches]]` of a load. The current flows from the first node into the load.
#[derive(Debug, Clone, PartialEq)]
pub struct BranchDef {
    /// Name.
    pub name: String,
    /// The two nodes.
    pub nodes: Vec<String>,
    /// Quantity.
    pub quantity: BranchQuantity,
    /// Source of the value.
    pub mode: BranchMode,
    /// Feature the branch belongs to.
    pub feature: Option<String>,
    /// Position in the part file.
    pub pos: Pos,
}

/// `[model]`. A `primitive` model is one entry in `elements`.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelDef {
    /// Kind.
    pub kind: ModelKind,
    /// Extra nodes.
    pub internal_nodes: Vec<String>,
    /// Elements.
    pub elements: Vec<ElementDef>,
    /// Signals.
    pub signals: Vec<SignalDef>,
    /// Outputs.
    pub outputs: Vec<OutputDef>,
    /// Branches of a load.
    pub branches: Vec<BranchDef>,
    /// `[model.state_machine]` of a load.
    pub state_machine: Option<StateMachineDef>,
    /// `[model.noise]` of a noise source.
    pub noise: Option<NoiseDef>,
}

/// `variable = expression` of a state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionDef {
    /// Name of the variable.
    pub variable: String,
    /// Expression.
    pub expr: String,
}

/// `[[model.state_machine.inputs]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct StateInputDef {
    /// Name.
    pub name: String,
    /// Compared expression.
    pub expr: String,
    /// Rising threshold.
    pub high: RawValue,
    /// Falling threshold.
    pub low: RawValue,
}

/// `[[model.state_machine.states]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct StateDef {
    /// Name.
    pub name: String,
    /// Values by branch.
    pub values: Vec<(String, RawValue)>,
    /// Actions on entry.
    pub on_enter: Vec<ActionDef>,
    /// Actions on exit.
    pub on_exit: Vec<ActionDef>,
}

/// `[[model.state_machine.transitions]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionDef {
    /// Number of the state in [`StateMachineDef::states`]; `None`: every state.
    pub from: Option<usize>,
    /// Number of the next state.
    pub to: usize,
    /// Name of an input and whether its rising edge counts, else the falling one.
    pub on: Option<(String, bool)>,
    /// Shortest time in the state in s.
    pub after: Option<RawValue>,
    /// `when` and `guard`: all must hold.
    pub when: Vec<String>,
    /// Actions.
    pub actions: Vec<ActionDef>,
    /// The highest wins.
    pub priority: i64,
}

/// `[model.state_machine]` (LoHuWiKa#229). Everything in file order.
#[derive(Debug, Clone, PartialEq)]
pub struct StateMachineDef {
    /// Number of the first state.
    pub initial: usize,
    /// Variables with their start values.
    pub variables: Vec<(String, f64)>,
    /// Inputs.
    pub inputs: Vec<StateInputDef>,
    /// States.
    pub states: Vec<StateDef>,
    /// Transitions.
    pub transitions: Vec<TransitionDef>,
    /// Position in the part file.
    pub pos: Pos,
}

/// Type of a noise source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseType {
    /// White noise.
    White,
    /// 1/f noise.
    Pink,
    /// Random telegraph noise.
    Burst,
    /// Periodic ripple.
    Ripple,
    /// Double exponential pulses.
    Esd,
}

/// `[model.noise]`.
#[derive(Debug, Clone, PartialEq)]
pub struct NoiseDef {
    /// Type.
    pub ty: NoiseType,
    /// Voltage source, else a current source.
    pub voltage: bool,
    /// The two nodes.
    pub nodes: Vec<String>,
    /// Values with a unit and `count`, by key.
    pub values: BTreeMap<String, RawValue>,
    /// Start of the random series.
    pub seed: Option<i64>,
    /// Shape of a ripple, as written.
    pub shape: Option<String>,
    /// Position in the part file.
    pub pos: Pos,
}

/// Waveform of a stimulus, values in SI units.
#[derive(Debug, Clone, PartialEq)]
pub enum StimulusWave {
    /// Constant.
    Dc(f64),
    /// Trapezoid pulse.
    Pulse {
        /// First level.
        v1: f64,
        /// Second level.
        v2: f64,
        /// Start of the first rise.
        delay: f64,
        /// Rise time.
        rise: f64,
        /// Fall time.
        fall: f64,
        /// Time at `v2`.
        width: f64,
        /// Period.
        period: f64,
    },
    /// Sine.
    Sin {
        /// Mean value.
        offset: f64,
        /// Amplitude.
        amplitude: f64,
        /// Frequency.
        frequency: f64,
        /// Start of the sine; `offset` before.
        delay: f64,
    },
    /// Piecewise linear `(time, value)`.
    Pwl(Vec<(f64, f64)>),
}

/// `[[tests.stimulus]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct StimulusDef {
    /// Name.
    pub name: String,
    /// Voltage source, else current source.
    pub voltage: bool,
    /// The two nodes.
    pub nodes: Vec<String>,
    /// Waveform.
    pub wave: StimulusWave,
    /// Position in the part file.
    pub pos: Pos,
}

/// Analysis of a test.
#[derive(Debug, Clone, PartialEq)]
pub enum AnalysisDef {
    /// Operating point.
    Op,
    /// Sweep of a DC stimulus.
    Dc {
        /// Name of the stimulus.
        stimulus: String,
        /// First value.
        from: f64,
        /// Last value.
        to: f64,
        /// Step.
        step: f64,
    },
    /// Transient.
    Tran {
        /// End time.
        stop: f64,
        /// Largest step.
        step: Option<f64>,
    },
}

/// What an expectation compares.
#[derive(Debug, Clone, PartialEq)]
pub enum ExpectedDef {
    /// One value, at a time or sweep value.
    Value {
        /// Expected value.
        value: f64,
        /// Time or sweep value; the end of the analysis when missing.
        at: Option<f64>,
    },
    /// Limits over the whole analysis.
    Range {
        /// Lower limit.
        min: Option<f64>,
        /// Upper limit.
        max: Option<f64>,
    },
    /// Column of a reference file.
    File {
        /// Full path.
        path: PathBuf,
        /// Column name.
        column: String,
        /// Unit of the probe, if known (LoHuWiKa#012).
        unit: Option<String>,
    },
}

/// `[[tests.expect]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct ExpectDef {
    /// Probe expression.
    pub probe: String,
    /// Expected value, range or waveform.
    pub expected: ExpectedDef,
    /// Absolute tolerance.
    pub abs_tol: Option<f64>,
    /// Relative tolerance.
    pub rel_tol: Option<f64>,
    /// Position in the part file.
    pub pos: Pos,
}

/// Stimulus of one drive in a test (`stim`).
#[derive(Debug, Clone, PartialEq)]
pub struct TestDriveDef {
    /// Name of the drive.
    pub drive: String,
    /// Mode and arguments as in a netlist.
    pub text: String,
    /// Folder of the part file, for relative paths.
    pub dir: PathBuf,
    /// Position in the part file.
    pub pos: Pos,
}

/// `[[drives]]`: a driving quantity (LoHuWiKa#012).
#[derive(Debug, Clone, PartialEq)]
pub struct DriveDef {
    /// Name.
    pub name: String,
    /// Unit of all its values.
    pub unit: String,
    /// Value without a stimulus.
    pub default: f64,
    /// Lowest value.
    pub min: Option<f64>,
    /// Highest value.
    pub max: Option<f64>,
    /// Position in the part file.
    pub pos: Pos,
}

/// `[[tests]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct TestDef {
    /// Name.
    pub name: String,
    /// Analysis.
    pub analysis: AnalysisDef,
    /// Instance parameters.
    pub params: Vec<(String, RawValue)>,
    /// Feature switches.
    pub features: Vec<(String, bool)>,
    /// Stimuli of the drives (LoHuWiKa#012).
    pub drives: Vec<TestDriveDef>,
    /// Sources.
    pub stimuli: Vec<StimulusDef>,
    /// Extra elements.
    pub elements: Vec<ElementDef>,
    /// Expectations.
    pub expects: Vec<ExpectDef>,
    /// Position in the part file.
    pub pos: Pos,
}

/// A part, ready to be instantiated.
#[derive(Debug, Clone, PartialEq)]
pub struct PartDef {
    /// Part id.
    pub id: String,
    /// Path shown in messages.
    pub display: String,
    /// Position of `[part].id`.
    pub pos: Pos,
    /// Pin names in file order.
    pub pins: Vec<String>,
    /// Parameters in file order.
    pub params: Vec<ParamDef>,
    /// Features in file order.
    pub features: Vec<FeatureDef>,
    /// Curves in file order.
    pub curves: Vec<CurveDef>,
    /// Model.
    pub model: ModelDef,
    /// Reference tests in file order.
    pub tests: Vec<TestDef>,
    /// Supply current per power state (LoHuWiKa#106), with `[power]`.
    pub power: Option<PowerDef>,
    /// Highest allowed voltage, current and power (LoHuWiKa#070), with `[ratings]`.
    pub ratings: Option<RatingsDef>,
    /// Range in which the part works (LoHuWiKa#177): `[[limits]]`, then the limits of the
    /// pins, both in file order.
    pub limits: Vec<LimitDef>,
    /// Built-in model with registers (LoHuWiKa#098), with `[registers]`.
    pub registers: Option<RegistersDef>,
    /// Driving quantities (LoHuWiKa#012).
    pub drives: Vec<DriveDef>,
    /// Coupling factor of the two `L` elements of the model (LoHuWiKa#287), with
    /// `construction = "coupled"` in `[inductor]`. The first node of each is the dotted end.
    pub coupling: Option<f64>,
    /// `[inductor]` with its tables (LoHuWiKa#316).
    pub inductor: Option<InductorInfo>,
    /// `[fuse]` (LoHuWiKa#038).
    pub fuse: Option<FuseDef>,
}

/// Quantity of a [`LimitDef`].
#[derive(Debug, Clone, PartialEq)]
pub enum LimitValue {
    /// Expression over pins, parameters and signals.
    Expr(String),
    /// Voltage of a pin against another one; `None`: against the ground of the simulation.
    Voltage(String, Option<String>),
    /// Magnitude of the current into a pin.
    Current(String),
}

/// One entry of `[[limits]]`, or `abs_max_voltage`, `abs_min_voltage` or `abs_max_current`
/// of a pin.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitDef {
    /// Name; `<pin>.abs_max_voltage` and so on for a pin.
    pub name: String,
    /// `damage` or `malfunction`.
    pub effect: String,
    /// What is limited.
    pub value: LimitValue,
    /// Unit of `value`, `min` and `max`.
    pub unit: String,
    /// Lowest allowed value.
    pub min: Option<RawValue>,
    /// Highest allowed value.
    pub max: Option<RawValue>,
    /// The limit counts only while this expression is not 0.
    pub when: Option<String>,
    /// Shorter violations do not count, in s.
    pub min_time: Option<RawValue>,
    /// Text for the user.
    pub message: Option<String>,
    /// Position in the part file.
    pub pos: Pos,
}

/// `[registers]` with `model = "power_monitor_20bit"`.
#[derive(Debug, Clone, PartialEq)]
pub struct RegistersDef {
    /// Nodes of IN+ and IN-.
    pub shunt: [String; 2],
    /// Nodes of VBUS and GND.
    pub bus: [String; 2],
    /// Content of MANUFACTURER_ID and DEVICE_ID.
    pub ids: [u16; 2],
    /// `[registers.spi]` (LoHuWiKa#099).
    pub spi: Option<SpiDef>,
    /// `[registers.i2c]` (LoHuWiKa#238).
    pub i2c: Option<I2cDef>,
    /// `[registers.alert]` (LoHuWiKa#099): node of the pin and its resistance to GND in Ohm.
    pub alert: Option<(String, RawValue)>,
}

/// `[registers.spi]`: SPI slave of a part.
#[derive(Debug, Clone, PartialEq)]
pub struct SpiDef {
    /// Nodes of CS, SCLK, SDI and SDO.
    pub nodes: [String; 4],
    /// Node of the supply: voltage of SDO for a 1.
    pub supply: String,
    /// Highest input voltage of a 0 in V.
    pub v_low: RawValue,
    /// Lowest input voltage of a 1 in V.
    pub v_high: RawValue,
    /// Highest clock frequency in Hz.
    pub f_max: RawValue,
    /// Output resistance of SDO in Ohm.
    pub r_out: RawValue,
}

/// Times in `[registers.i2c]` (LoHuWiKa#238), in the order of [`I2cDef::times`].
pub const I2C_TIMES: [&str; 9] = [
    "t_low", "t_high", "t_hd_sta", "t_su_sta", "t_su_sto", "t_buf", "t_hd_dat", "t_su_dat", "t_out",
];

/// `[registers.i2c]`: I²C slave of a part.
#[derive(Debug, Clone, PartialEq)]
pub struct I2cDef {
    /// Nodes of SCL, SDA, A0 and A1.
    pub nodes: [String; 4],
    /// Highest input voltage of a 0 in V.
    pub v_low: RawValue,
    /// Lowest input voltage of a 1 in V.
    pub v_high: RawValue,
    /// Highest clock frequency in Hz.
    pub f_max: RawValue,
    /// Times in s, in the order of [`I2C_TIMES`].
    pub times: [RawValue; 9],
    /// Resistance from SDA to GND in Ohm while the part pulls it low.
    pub r_on: RawValue,
}

/// `[ratings]`; `None`: no limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RatingsDef {
    /// Highest voltage between two pins in V.
    pub vmax: Option<f64>,
    /// Highest current into a pin in A.
    pub imax: Option<f64>,
    /// Highest power at any time in W.
    pub pmax: Option<f64>,
    /// Highest average power in W.
    pub pavg: Option<f64>,
}

/// `[power]`, `[[power_states]]` and `[[peaks]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerDef {
    /// Pins: the current flows from the first into the part and out of the second.
    pub nodes: [String; 2],
    /// States in file order.
    pub states: Vec<PowerStateDef>,
    /// Peaks in file order.
    pub peaks: Vec<PeakDef>,
}

/// `[[power_states]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerStateDef {
    /// Part of the chip with its own state, for example `cpu`.
    pub domain: String,
    /// State name.
    pub state: String,
    /// Current in A without the clock share.
    pub amps: f64,
    /// Current per clock in A/MHz.
    pub amps_per_mhz: f64,
    /// Clock in Hz while no message gives one.
    pub clock_hz: Option<f64>,
    /// State at the start of a run.
    pub default: bool,
}

/// `[[peaks]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct PeakDef {
    /// Domain and state with the peaks; `None`: always there.
    pub state: Option<(String, String)>,
    /// `triangle`, `pulse` or `burst`.
    pub shape: String,
    /// Extra current in A.
    pub amps: f64,
    /// Length of one peak in s.
    pub width: f64,
    /// Peaks per second; `None`: one at the start of the state.
    pub rate: Option<f64>,
    /// Triangles in one `burst`.
    pub count: u32,
}

impl PartDef {
    /// Typed view of a checked part; `None` when the file did not parse or has no model.
    #[must_use]
    pub fn from_info(info: &PartInfo) -> Option<Self> {
        if !info.loaded {
            return None;
        }
        let root = match &info.parsed {
            Some(root) => Arc::clone(root),
            None => Arc::new(toml::parse(&info.content).ok()?),
        };
        let model = model(root.get("model")?.as_table()?)?;
        let dir = Path::new(&info.path).parent().unwrap_or(Path::new(""));
        Some(Self {
            id: info.id.clone(),
            display: info.display.clone(),
            pos: Pos {
                line: info.id_loc.line,
                col: info.id_loc.col,
            },
            pins: tables(&root, "pins").map(|t| text(t, "name")).collect(),
            params: tables(&root, "parameters").map(param).collect(),
            features: tables(&root, "features").map(feature).collect(),
            curves: tables(&root, "curves").map(|t| curve(t, dir)).collect(),
            model,
            tests: tables(&root, "tests").map(|t| test(t, dir)).collect(),
            power: power(&root),
            ratings: ratings(&root),
            limits: limits(&root),
            drives: tables(&root, "drives")
                .map(|t| DriveDef {
                    name: text(t, "name"),
                    unit: text(t, "unit"),
                    default: num(t, "default").unwrap_or(0.0),
                    min: num(t, "min"),
                    max: num(t, "max"),
                    pos: t.span.start,
                })
                .collect(),
            registers: registers(&root),
            coupling: root
                .get("inductor")
                .and_then(Node::as_table)
                .and_then(|t| num(t, "coupling")),
            inductor: info.inductor.clone(),
            fuse: info.fuse.clone(),
        })
    }

    /// Parameter by name.
    #[must_use]
    pub fn param(&self, name: &str) -> Option<&ParamDef> {
        self.params.iter().find(|p| p.name == name)
    }
}

fn registers(root: &Table) -> Option<RegistersDef> {
    let t = root.get("registers")?.as_table()?;
    let id = |key: &str| u16::try_from(t.get(key)?.as_i64()?).ok();
    Some(RegistersDef {
        shunt: node_names(t, "shunt")?,
        bus: node_names(t, "bus")?,
        ids: [id("manufacturer_id")?, id("device_id")?],
        spi: t.get("spi").and_then(Node::as_table).and_then(spi),
        i2c: t.get("i2c").and_then(Node::as_table).and_then(i2c),
        alert: t
            .get("alert")
            .and_then(Node::as_table)
            .and_then(|a| Some((word(a, "node")?, raw(a, "r_on")?))),
    })
}

fn spi(t: &Table) -> Option<SpiDef> {
    Some(SpiDef {
        nodes: node_names(t, "nodes")?,
        supply: word(t, "supply")?,
        v_low: raw(t, "v_low")?,
        v_high: raw(t, "v_high")?,
        f_max: raw(t, "f_max")?,
        r_out: raw(t, "r_out")?,
    })
}

fn i2c(t: &Table) -> Option<I2cDef> {
    let times = I2C_TIMES.iter().map(|key| raw(t, key));
    Some(I2cDef {
        nodes: node_names(t, "nodes")?,
        v_low: raw(t, "v_low")?,
        v_high: raw(t, "v_high")?,
        f_max: raw(t, "f_max")?,
        times: times.collect::<Option<Vec<_>>>()?.try_into().ok()?,
        r_on: raw(t, "r_on")?,
    })
}

/// Exactly `N` node names.
fn node_names<const N: usize>(t: &Table, key: &str) -> Option<[String; N]> {
    let nodes = t.get(key)?.as_array()?.iter();
    let nodes = nodes.map(|n| n.as_str().map(str::to_owned));
    nodes.collect::<Option<Vec<_>>>()?.try_into().ok()
}

fn ratings(root: &Table) -> Option<RatingsDef> {
    let t = root.get("ratings")?.as_table()?;
    Some(RatingsDef {
        vmax: num(t, "vmax"),
        imax: num(t, "imax"),
        pmax: num(t, "pmax"),
        pavg: num(t, "pavg"),
    })
}

/// Expression without its optional braces.
fn bare(t: &Table, key: &str) -> Option<String> {
    let text = word(t, key)?;
    let s = text.trim();
    let inner = s.strip_prefix('{').and_then(|s| s.strip_suffix('}'));
    Some(inner.unwrap_or(s).to_owned())
}

fn limits(root: &Table) -> Vec<LimitDef> {
    let mut out: Vec<LimitDef> = tables(root, "limits")
        .map(|t| LimitDef {
            name: text(t, "name"),
            effect: text(t, "effect"),
            value: LimitValue::Expr(bare(t, "value").unwrap_or_default()),
            unit: text(t, "unit"),
            min: raw(t, "min"),
            max: raw(t, "max"),
            when: bare(t, "when"),
            min_time: raw(t, "min_time"),
            message: word(t, "message"),
            pos: t.span.start,
        })
        .collect();
    let ground = tables(root, "pins")
        .find(|t| text(t, "role") == "ground")
        .map(|t| text(t, "name"));
    for t in tables(root, "pins") {
        let pin = text(t, "name");
        for (key, unit) in [
            ("abs_max_voltage", "V"),
            ("abs_min_voltage", "V"),
            ("abs_max_current", "A"),
        ] {
            let Some(limit) = raw(t, key) else { continue };
            let (min, max) = if key == "abs_min_voltage" {
                (Some(limit), None)
            } else {
                (None, Some(limit))
            };
            let value = if unit == "A" {
                LimitValue::Current(pin.clone())
            } else {
                let reference = word(t, "reference").or_else(|| ground.clone());
                LimitValue::Voltage(pin.clone(), reference)
            };
            out.push(LimitDef {
                name: format!("{pin}.{key}"),
                effect: "damage".to_owned(),
                value,
                unit: unit.to_owned(),
                min,
                max,
                when: None,
                min_time: None,
                message: None,
                pos: t.span.start,
            });
        }
    }
    out
}

fn power(root: &Table) -> Option<PowerDef> {
    let nodes = words(root.get("power")?.as_table()?.get("nodes"));
    let states = tables(root, "power_states").map(|t| PowerStateDef {
        domain: text(t, "domain"),
        state: text(t, "state"),
        amps: num(t, "current_a").unwrap_or(0.0),
        amps_per_mhz: num(t, "clock_scaling_a_per_mhz").unwrap_or(0.0),
        clock_hz: num(t, "clock_hz"),
        default: t.get("default").and_then(Node::as_bool) == Some(true),
    });
    let peaks = tables(root, "peaks").map(|t| PeakDef {
        state: word(t, "domain").zip(word(t, "state")),
        shape: text(t, "shape"),
        amps: num(t, "peak_a").unwrap_or(0.0),
        width: num(t, "width_s").unwrap_or(0.0),
        rate: num(t, "repetition_hz"),
        count: num(t, "count").unwrap_or(1.0) as u32,
    });
    Some(PowerDef {
        nodes: nodes.try_into().ok()?,
        states: states.collect(),
        peaks: peaks.collect(),
    })
}

fn tables<'a>(t: &'a Table, key: &str) -> impl Iterator<Item = &'a Table> {
    t.get(key)
        .and_then(Node::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Node::as_table)
}

fn text(t: &Table, key: &str) -> String {
    word(t, key).unwrap_or_default()
}

fn word(t: &Table, key: &str) -> Option<String> {
    t.get(key).and_then(Node::as_str).map(str::to_owned)
}

fn words(n: Option<&Node>) -> Vec<String> {
    n.and_then(Node::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Node::as_str)
        .map(str::to_owned)
        .collect()
}

fn raw(t: &Table, key: &str) -> Option<RawValue> {
    t.get(key).map(RawValue::from_node)
}

fn num(t: &Table, key: &str) -> Option<f64> {
    match raw(t, key)? {
        RawValue::Number(v) => Some(v),
        _ => None,
    }
}

fn switches(t: &Table) -> Vec<(String, bool)> {
    entries(t, "features")
        .map(|(k, n)| (k.to_owned(), n.as_bool().unwrap_or(false)))
        .collect()
}

fn entries<'a>(t: &'a Table, key: &str) -> impl Iterator<Item = (&'a str, &'a Node)> {
    t.get(key)
        .and_then(Node::as_table)
        .into_iter()
        .flat_map(|t| t.entries.iter().map(|e| (e.key.as_str(), &e.value)))
}

fn raw_params(t: &Table) -> Vec<(String, RawValue)> {
    entries(t, "params")
        .map(|(k, n)| (k.to_owned(), RawValue::from_node(n)))
        .collect()
}

fn param(t: &Table) -> ParamDef {
    let ty = text(t, "type");
    let default = if ty == "string" || ty == "enum" {
        RawValue::Text(text(t, "default"))
    } else {
        raw(t, "default").unwrap_or(RawValue::Number(0.0))
    };
    ParamDef {
        name: text(t, "name"),
        ty,
        unit: word(t, "unit").unwrap_or_else(|| "1".to_owned()),
        default,
        min: num(t, "min"),
        max: num(t, "max"),
        adjustable: t.get("adjustable").and_then(Node::as_bool).unwrap_or(true),
        choices: words(t.get("choices")),
        feature: word(t, "feature"),
    }
}

fn feature(t: &Table) -> FeatureDef {
    FeatureDef {
        name: text(t, "name"),
        default: t.get("default").and_then(Node::as_bool).unwrap_or(false),
        requires: words(t.get("requires")),
    }
}

fn model(t: &Table) -> Option<ModelDef> {
    let kind = match text(t, "kind").as_str() {
        "primitive" => ModelKind::Primitive,
        "subcircuit" => ModelKind::Subcircuit,
        "behavioral" => ModelKind::Behavioral,
        "load" => ModelKind::Load,
        "noise_source" => ModelKind::NoiseSource,
        _ => return None,
    };
    let elements = if kind == ModelKind::Primitive {
        vec![ElementDef {
            name: String::new(),
            kind: ElementKind::Primitive {
                letter: text(t, "element"),
                polarity: text(t, "polarity"),
            },
            nodes: NodeList::Ordered(words(t.get("nodes"))),
            params: raw_params(t),
            texts: Vec::new(),
            feature: None,
            short: false,
            pos: t.span.start,
        }]
    } else {
        tables(t, "elements").map(element).collect()
    };
    Some(ModelDef {
        kind,
        internal_nodes: words(t.get("internal_nodes")),
        elements,
        signals: tables(t, "signals").map(signal).collect(),
        outputs: tables(t, "outputs").map(output).collect(),
        branches: tables(t, "branches").map(branch).collect(),
        state_machine: t
            .get("state_machine")
            .and_then(Node::as_table)
            .and_then(state_machine),
        noise: t.get("noise").and_then(Node::as_table).and_then(noise),
    })
}

fn state_machine(t: &Table) -> Option<StateMachineDef> {
    let actions = |t: &Table, key: &str| {
        let list = words(t.get(key));
        let action = |a: &String| {
            let (name, expr) = a.split_once('=')?;
            Some(ActionDef {
                variable: name.trim().to_owned(),
                expr: expr.trim().to_owned(),
            })
        };
        list.iter().filter_map(action).collect()
    };
    let states: Vec<StateDef> = tables(t, "states")
        .map(|s| StateDef {
            name: text(s, "name"),
            values: entries(s, "values")
                .map(|(k, n)| (k.to_owned(), RawValue::from_node(n)))
                .collect(),
            on_enter: actions(s, "on_enter"),
            on_exit: actions(s, "on_exit"),
        })
        .collect();
    let number = |name: &str| states.iter().position(|s| s.name == name);
    // `rising(<input>)` or `falling(<input>)`.
    let edge = |on: String| {
        let (edge, rest) = on.split_once('(')?;
        let name = rest.trim().trim_end_matches(')').trim().to_owned();
        Some((name, edge.trim() == "rising"))
    };
    let transitions = tables(t, "transitions").filter_map(|n| {
        let from = text(n, "from");
        Some(TransitionDef {
            from: match from.as_str() {
                "*" => None,
                _ => Some(number(&from)?),
            },
            to: number(&text(n, "to"))?,
            on: word(n, "on").and_then(edge),
            after: raw(n, "after"),
            when: ["when", "guard"]
                .iter()
                .filter_map(|k| word(n, k))
                .collect(),
            actions: actions(n, "actions"),
            priority: n.get("priority").and_then(Node::as_i64).unwrap_or(0),
        })
    });
    let zero = RawValue::Number(0.0);
    Some(StateMachineDef {
        initial: number(&text(t, "initial"))?,
        variables: tables(t, "variables")
            .map(|v| (text(v, "name"), num(v, "init").unwrap_or(0.0)))
            .collect(),
        inputs: tables(t, "inputs")
            .map(|i| StateInputDef {
                name: text(i, "name"),
                expr: text(i, "expr"),
                high: raw(i, "high").unwrap_or_else(|| zero.clone()),
                low: raw(i, "low").unwrap_or_else(|| zero.clone()),
            })
            .collect(),
        transitions: transitions.collect(),
        states,
        pos: t.span.start,
    })
}

fn noise(t: &Table) -> Option<NoiseDef> {
    let number = |e: &crate::toml::Entry| {
        let value = RawValue::from_node(&e.value);
        let text = ["type", "output", "nodes", "seed", "shape"].contains(&e.key.as_str());
        (!text).then(|| (e.key.clone(), value))
    };
    Some(NoiseDef {
        ty: match text(t, "type").as_str() {
            "white" => NoiseType::White,
            "pink" => NoiseType::Pink,
            "burst" => NoiseType::Burst,
            "ripple" => NoiseType::Ripple,
            "esd" => NoiseType::Esd,
            _ => return None,
        },
        voltage: text(t, "output") == "voltage",
        nodes: words(t.get("nodes")),
        values: t.entries.iter().filter_map(number).collect(),
        seed: t.get("seed").and_then(Node::as_i64),
        shape: word(t, "shape"),
        pos: t.span.start,
    })
}

fn element(t: &Table) -> ElementDef {
    let kind = if let Some(id) = word(t, "part") {
        ElementKind::Part {
            id,
            features: switches(t),
        }
    } else if text(t, "type") == "charge" {
        ElementKind::Charge { q: text(t, "q") }
    } else if text(t, "type") == "B" {
        ElementKind::Source {
            voltage: text(t, "source") == "voltage",
            expr: text(t, "expr"),
        }
    } else {
        ElementKind::Primitive {
            letter: text(t, "type"),
            polarity: text(t, "polarity"),
        }
    };
    let nodes = match t.get("nodes").map(|n| &n.data) {
        Some(Data::Table(m)) => NodeList::ByPin(
            m.entries
                .iter()
                .filter_map(|e| Some((e.key.clone(), e.value.as_str()?.to_owned())))
                .collect(),
        ),
        _ => NodeList::Ordered(words(t.get("nodes"))),
    };
    ElementDef {
        name: text(t, "name"),
        kind,
        nodes,
        params: raw_params(t),
        texts: entries(t, "params")
            .filter_map(|(k, n)| Some((k.to_owned(), n.as_str()?.to_owned())))
            .collect(),
        feature: word(t, "feature"),
        short: text(t, "when_disabled") == "short",
        pos: t.span.start,
    }
}

fn signal(t: &Table) -> SignalDef {
    SignalDef {
        name: text(t, "name"),
        expr: text(t, "expr"),
        tau: raw(t, "tau"),
        min: raw(t, "min"),
        max: raw(t, "max"),
        unit: word(t, "unit").unwrap_or_else(|| "1".to_owned()),
        pos: t.span.start,
    }
}

fn output(t: &Table) -> OutputDef {
    OutputDef {
        name: text(t, "name"),
        source: match text(t, "source").as_str() {
            "voltage" => OutputSource::Voltage,
            "switch" => OutputSource::Switch,
            _ => OutputSource::Current,
        },
        nodes: words(t.get("nodes")),
        expr: text(t, "expr"),
        r_out: raw(t, "r_out"),
        ron: raw(t, "ron"),
        roff: raw(t, "roff"),
        feature: word(t, "feature"),
        pos: t.span.start,
    }
}

fn curve(t: &Table, dir: &Path) -> CurveDef {
    let file = dir.join(text(t, "file")).to_string_lossy().into_owned();
    let data = load_csv(&file, &file, &mut Diagnostics::new());
    let column = |key: &str| {
        let k = data.column_index(&text(t, key));
        k.and_then(|k| data.columns.get(k).cloned())
            .unwrap_or_default()
    };
    CurveDef {
        name: text(t, "name"),
        x: column("x"),
        y: column("y"),
        x_unit: text(t, "x_unit"),
        interpolation: match text(t, "interpolation").as_str() {
            "step" => Interpolation::Step,
            "cubic" => Interpolation::Cubic,
            _ => Interpolation::Linear,
        },
        extrapolation: match text(t, "extrapolation").as_str() {
            "linear" => Extrapolation::Linear,
            "zero" => Extrapolation::Zero,
            "error" => Extrapolation::Error,
            _ => Extrapolation::Clamp,
        },
    }
}

fn branch(t: &Table) -> BranchDef {
    BranchDef {
        name: text(t, "name"),
        nodes: words(t.get("nodes")),
        quantity: match text(t, "quantity").as_str() {
            "resistance" => BranchQuantity::Resistance,
            "power" => BranchQuantity::Power {
                v_min: raw(t, "v_min"),
            },
            _ => BranchQuantity::Current,
        },
        mode: match text(t, "mode").as_str() {
            "curve" => BranchMode::Curve {
                curve: text(t, "curve"),
                input: text(t, "input"),
            },
            "formula" => BranchMode::Formula(text(t, "expr")),
            "state_machine" => BranchMode::StateMachine(raw(t, "value")),
            _ => BranchMode::Fixed(raw(t, "value").unwrap_or(RawValue::Number(0.0))),
        },
        feature: word(t, "feature"),
        pos: t.span.start,
    }
}

fn stimulus(t: &Table) -> StimulusDef {
    let v = |key: &str| num(t, key).unwrap_or(0.0);
    let wave = match text(t, "waveform").as_str() {
        "pulse" => StimulusWave::Pulse {
            v1: v("v1"),
            v2: v("v2"),
            delay: v("delay"),
            rise: v("rise"),
            fall: v("fall"),
            width: v("width"),
            period: v("period"),
        },
        "sin" => StimulusWave::Sin {
            offset: v("offset"),
            amplitude: v("amplitude"),
            frequency: v("frequency"),
            delay: v("delay"),
        },
        "pwl" => StimulusWave::Pwl(
            t.get("points")
                .and_then(Node::as_array)
                .unwrap_or_default()
                .iter()
                .filter_map(|p| match p.as_array()? {
                    [x, y] => Some((x.as_f64()?, y.as_f64()?)),
                    _ => None,
                })
                .collect(),
        ),
        _ => StimulusWave::Dc(v("value")),
    };
    StimulusDef {
        name: text(t, "name"),
        voltage: text(t, "source") == "voltage",
        nodes: words(t.get("nodes")),
        wave,
        pos: t.span.start,
    }
}

fn test(t: &Table, dir: &Path) -> TestDef {
    let analysis = match text(t, "analysis").as_str() {
        "tran" => AnalysisDef::Tran {
            stop: num(t, "stop").unwrap_or(0.0),
            step: num(t, "step"),
        },
        "dc" => {
            let sweep = t.get("sweep").and_then(Node::as_table);
            let v = |key: &str| sweep.and_then(|s| num(s, key)).unwrap_or(0.0);
            AnalysisDef::Dc {
                stimulus: sweep.map(|s| text(s, "stimulus")).unwrap_or_default(),
                from: v("from"),
                to: v("to"),
                step: v("step"),
            }
        }
        _ => AnalysisDef::Op,
    };
    TestDef {
        name: text(t, "name"),
        analysis,
        params: raw_params(t),
        features: switches(t),
        drives: entries(t, "stim")
            .map(|(drive, n)| TestDriveDef {
                drive: drive.to_owned(),
                text: n.as_str().unwrap_or_default().to_owned(),
                dir: dir.to_owned(),
                pos: n.span.start,
            })
            .collect(),
        stimuli: tables(t, "stimulus").map(stimulus).collect(),
        elements: tables(t, "elements").map(element).collect(),
        expects: tables(t, "expect").map(|x| expect(x, dir)).collect(),
        pos: t.span.start,
    }
}

fn expect(t: &Table, dir: &Path) -> ExpectDef {
    let expected = if let Some(value) = num(t, "value") {
        ExpectedDef::Value {
            value,
            at: num(t, "at"),
        }
    } else if let Some(file) = word(t, "file") {
        ExpectedDef::File {
            path: dir.join(file),
            column: text(t, "column"),
            unit: word(t, "unit")
                .or_else(|| super::bench::probe_unit(&text(t, "probe")).map(str::to_owned)),
        }
    } else {
        ExpectedDef::Range {
            min: num(t, "min"),
            max: num(t, "max"),
        }
    };
    ExpectDef {
        probe: text(t, "probe"),
        expected,
        abs_tol: num(t, "abs_tol"),
        rel_tol: num(t, "rel_tol"),
        pos: t.span.start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::check_part_file;

    #[test]
    fn state_machine_in_file_order() {
        let text = r#"
[model]
kind = "load"
[[model.branches]]
name = "supply"
nodes = ["p", "0"]
quantity = "current"
mode = "state_machine"
value = "1 mA"
[model.state_machine]
initial = "b"
[[model.state_machine.variables]]
name = "n"
init = 3
[[model.state_machine.inputs]]
name = "din"
expr = "V(p)"
high = "2 V"
low = "{1 + 0}"
[[model.state_machine.states]]
name = "a"
values = { supply = "{n * 1m}" }
on_exit = ["n = n == 1"]
[[model.state_machine.states]]
name = "b"
[[model.state_machine.transitions]]
from = "*"
to = "a"
on = " falling ( din ) "
guard = "n > 0"
when = "n < 9"
priority = 2
[[model.state_machine.transitions]]
from = "a"
to = "b"
after = "1 ms"
"#;
        let info = PartInfo {
            loaded: true,
            id: "m".into(),
            content: text.into(),
            ..PartInfo::default()
        };
        let model = PartDef::from_info(&info).expect("part").model;
        let ma = RawValue::Number(1e-3);
        assert_eq!(model.branches[0].mode, BranchMode::StateMachine(Some(ma)));
        let m = model.state_machine.expect("machine");
        assert_eq!((m.initial, &m.variables[..]), (1, &[("n".into(), 3.0)][..]));
        assert_eq!(m.inputs[0].high, RawValue::Number(2.0));
        assert_eq!(m.inputs[0].low, RawValue::Expr("1 + 0".into()));
        let supply = ("supply".into(), RawValue::Expr("n * 1m".into()));
        assert_eq!(m.states[0].values, [supply]);
        let action = ActionDef {
            variable: "n".into(),
            expr: "n == 1".into(),
        };
        assert_eq!(m.states[0].on_exit, [action]);
        let [any, late] = &m.transitions[..] else {
            panic!("two transitions, not {:?}", m.transitions)
        };
        assert_eq!((any.from, any.to, any.priority), (None, 0, 2));
        assert_eq!(any.on, Some(("din".into(), false)));
        assert_eq!(any.when, ["n < 9", "n > 0"]);
        assert_eq!((late.from, late.to), (Some(0), 1));
        assert_eq!(late.after, Some(RawValue::Number(1e-3)));
        // An unknown initial state gives no machine; the format check refuses the part.
        let wrong = PartInfo {
            content: text.replace("initial = \"b\"", "initial = \"c\""),
            ..info
        };
        let model = PartDef::from_info(&wrong).expect("part").model;
        assert_eq!(model.state_machine, None);
    }

    /// The parsed text of the check gives the same part as `content`, for every shipped part.
    #[test]
    fn the_parsed_text_of_the_check_gives_the_same_part() {
        let library = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
        let files = crate::library::glob_files(library, "parts/**/*.toml");
        assert!(files.len() > 70, "{}", files.len());
        for file in files {
            let path = format!("{library}/{file}");
            let info = check_part_file(&path, &file, &mut Diagnostics::new());
            let again = PartInfo {
                parsed: None,
                ..info.clone()
            };
            assert!(info.parsed.is_some(), "{file}");
            let def = PartDef::from_info(&info);
            assert!(def.is_some(), "{file}");
            assert!(def == PartDef::from_info(&again), "{file}");
        }
    }

    /// Other line ends or an error in the text: `content` is parsed, as before.
    #[test]
    fn a_text_that_is_not_the_content_is_not_kept() {
        let dir = std::env::temp_dir().join(format!("lohuwika-def-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let part = "[part]\nid = \"generic_r\"\n[model]\nkind = \"primitive\"\nelement = \"R\"\n";
        let read = |text: &str| {
            let path = dir.join("part.toml");
            std::fs::write(&path, text).expect("part");
            check_part_file(
                &path.to_string_lossy(),
                "part.toml",
                &mut Diagnostics::new(),
            )
        };
        let (unix, windows) = (read(part), read(&part.replace('\n', "\r\n")));
        let broken = read("[part\n");
        std::fs::remove_dir_all(&dir).expect("removed");
        assert!(unix.parsed.is_some() && windows.parsed.is_none());
        assert_eq!(unix.content, windows.content);
        assert_eq!(PartDef::from_info(&unix), PartDef::from_info(&windows));
        assert!(broken.parsed.is_none() && PartDef::from_info(&broken).is_none());
    }
}
