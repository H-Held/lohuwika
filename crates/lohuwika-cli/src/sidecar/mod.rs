// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Project sidecar file `<project>.lohuwika.toml`, format 1.0 (LoHuWiKa#335, INT-09): devices on
//! connector pins, their stimuli, sweep and tolerance setup. Read and checked here; turned into
//! netlist lines (`X` cards, `.stim`, `.param`, `.step`, `.tol`) that `lohuwika run` and
//! `lohuwika test` add to the end of the netlist. Docs: `docs/api/project.md`.

pub(crate) mod check;
mod kicad;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lohuwika_libformat::part::def::{ParamDef, PartDef};
use lohuwika_libformat::toml::{self, Data, Entry, Node, Table};
use lohuwika_libformat::units::{parse_quantity, unit_suggestion, QuantityError};
use lohuwika_libformat::util::fmt_g;
use lohuwika_spice::lexer::{Line, SourceLoc};
use lohuwika_spice::netlist::{flatten_with_parts, FlattenOptions, ProjectLines};
use lohuwika_spice::parts::{PartError, PartLibrary};

use kicad::KicadNetlist;

use crate::boards;

/// Version `MAJOR.MINOR` of the project file format this program reads.
pub(crate) const PROJECT_FORMAT: &str = "1.0";

/// Keys of the top level of a project file.
const TOP_KEYS: [&str; 11] = [
    "format_version",
    // `[kicad.parts]`: models of `lohuwika import kicad` (LoHuWiKa#242).
    "kicad",
    "netlist",
    "kicad_netlist",
    "report",
    "simulation",
    "tests",
    "comm_tolerance",
    "devices",
    "sweep",
    "tolerance",
];

/// Most `[[sweep]]` entries, as `.step` lines.
const MAX_SWEEPS: usize = 3;
/// Most Monte Carlo runs, as `--mc`.
const MAX_RUNS: i64 = 100_000;

/// One problem of a project file, with its place and key path (`devices[0].nodes.p`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Problem {
    pub code: String,
    pub message: String,
    pub file: String,
    pub line: usize,
    pub col: usize,
    /// Key path, 0-based list indices; empty when the problem has none.
    pub key: String,
}

impl Problem {
    /// `<file>:<line>: error <code>: <key>: <message>` (without `<key>: ` when there is none).
    pub(crate) fn text(&self) -> String {
        let at = match (self.file.is_empty(), self.line) {
            (true, _) => String::new(),
            (false, 0) => format!("{}: ", self.file),
            _ => format!("{}:{}: ", self.file, self.line),
        };
        let key = if self.key.is_empty() {
            String::new()
        } else {
            format!("{}: ", self.key)
        };
        format!("{at}error {}: {key}{}", self.code, self.message)
    }

    /// From an error of the library or of the build of the netlist.
    pub(crate) fn of_part(e: &PartError, key: &str) -> Self {
        Self {
            code: e.code.clone(),
            message: e.message.clone(),
            file: e.file.clone(),
            line: e.line,
            col: e.col,
            key: key.to_owned(),
        }
    }
}

/// A netlist line made from the project file, with the place of its key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Generated {
    pub text: String,
    pub line: usize,
    pub col: usize,
    pub key: String,
}

/// A stimulus of `[[tests]] stimulus`, as `lohuwika test` read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TestStimulus {
    pub test: String,
    /// `<device>.<drive>` as written.
    pub target: String,
    pub text: String,
    pub line: usize,
    pub col: usize,
    pub key: String,
}

/// A device of `[[devices]]` and its netlist lines.
#[derive(Debug, Clone)]
pub(crate) struct Device {
    /// As written; the instance is `X<name>`.
    pub name: String,
    pub part: String,
    /// Card without parameters: `X<name> <nodes> <part>`.
    head: Generated,
    /// Parameters as `<name>=<value>`, in file order.
    params: Vec<(String, String)>,
    /// Swept parameters: name in the part, global parameter of the step.
    swept: Vec<(String, String)>,
    /// `+f` and `-f`.
    features: Vec<String>,
    /// Drive (lower case) and its `.stim` line.
    stimuli: Vec<(String, Generated)>,
    /// Drives of the part.
    drives: Vec<String>,
}

impl Device {
    /// The `X` card; with `swept` the swept parameters are `{<global>}`.
    fn card(&self, swept: bool) -> Generated {
        let mut text = self.head.text.clone();
        for (name, value) in &self.params {
            if swept && self.swept.iter().any(|(p, _)| p == name) {
                continue;
            }
            text.push_str(&format!(" {name}={value}"));
        }
        if swept {
            for (name, global) in &self.swept {
                text.push_str(&format!(" {name}={{{global}}}"));
            }
        }
        for f in &self.features {
            text.push(' ');
            text.push_str(f);
        }
        Generated {
            text,
            ..self.head.clone()
        }
    }
}

/// Run setup of `[tolerance]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    MonteCarlo { n: usize, seed: Option<u64> },
    WorstCase,
}

/// A checked project file.
#[derive(Debug, Clone, Default)]
pub(crate) struct Sidecar {
    /// Path as shown in messages and in the netlist lines.
    pub file: String,
    pub devices: Vec<Device>,
    /// `.param` and `.step` lines of `[[sweep]]`; line of the first entry.
    sweep: Vec<Generated>,
    pub sweep_line: Option<usize>,
    /// `.tol` lines of `[tolerance]` and its line.
    tolerance: Vec<Generated>,
    pub tolerance_line: Option<usize>,
    pub method: Option<Method>,
    /// Checked `[[tests]] stimulus` entries.
    overrides: Vec<TestStimulus>,
    /// Place of a netlist line -> key path.
    keys: BTreeMap<(usize, usize), String>,
}

impl Sidecar {
    /// True when the file has devices, sweep or tolerance: something for the netlist.
    pub(crate) fn adds_lines(&self) -> bool {
        !self.devices.is_empty() || self.sweep_line.is_some() || self.tolerance_line.is_some()
    }

    /// Key path of a netlist line made from this file, by its place.
    pub(crate) fn key_at(&self, file: &str, line: usize, col: usize) -> String {
        if file != self.file {
            return String::new();
        }
        self.keys.get(&(line, col)).cloned().unwrap_or_default()
    }

    /// The lines for the netlist `netlist`. `test`: with the stimuli of that test, without sweep
    /// and tolerance (the nominal run). `None`: devices, sweep and tolerance (`lohuwika run`).
    pub(crate) fn lines(&self, netlist: &str, test: Option<&str>) -> ProjectLines {
        let many = test.is_none();
        let mut out: Vec<Generated> = Vec::new();
        if many {
            out.extend(
                self.sweep
                    .iter()
                    .filter(|g| g.text.starts_with(".param"))
                    .cloned(),
            );
        }
        for d in &self.devices {
            out.push(d.card(many));
        }
        let overrides: Vec<&TestStimulus> = self
            .overrides
            .iter()
            .filter(|o| Some(o.test.as_str()) == test)
            .collect();
        let target = |d: &Device, drive: &str| {
            overrides.iter().find(|o| {
                o.target
                    .split_once('.')
                    .is_some_and(|(n, r)| n.eq_ignore_ascii_case(&d.name) && r == drive)
            })
        };
        for d in &self.devices {
            for (drive, g) in &d.stimuli {
                match target(d, drive) {
                    Some(o) => out.push(override_line(d, drive, o)),
                    None => out.push(g.clone()),
                }
            }
            for o in &overrides {
                let Some((n, drive)) = o.target.split_once('.') else {
                    continue;
                };
                if n.eq_ignore_ascii_case(&d.name) && !d.stimuli.iter().any(|(s, _)| s == drive) {
                    out.push(override_line(d, drive, o));
                }
            }
        }
        if many {
            out.extend(
                self.sweep
                    .iter()
                    .filter(|g| g.text.starts_with(".step"))
                    .cloned(),
            );
            out.extend(self.tolerance.iter().cloned());
        }
        ProjectLines {
            netlist: netlist.to_owned(),
            file: self.file.clone(),
            lines: out.iter().map(|g| line(&self.file, g)).collect(),
        }
    }
}

fn override_line(d: &Device, drive: &str, o: &TestStimulus) -> Generated {
    Generated {
        text: format!(".stim X{} {drive} {}", d.name, o.text),
        line: o.line,
        col: o.col,
        key: o.key.clone(),
    }
}

fn line(file: &str, g: &Generated) -> Line {
    Line {
        loc: SourceLoc {
            file: file.to_owned(),
            line: g.line,
            col: g.col,
        },
        text: g.text.to_ascii_lowercase(),
        orig: g.text.clone(),
    }
}

/// Names of the netlist: elements and part instances (top level, lower case), nodes, global
/// parameters.
#[derive(Debug, Default)]
struct NetlistNames {
    elements: BTreeSet<String>,
    nodes: BTreeSet<String>,
    params: BTreeSet<String>,
    /// Instance and drive of every `.stim` line.
    stimuli: BTreeSet<(String, String)>,
}

impl NetlistNames {
    fn read(netlist: &Path) -> Self {
        let deck = boards::read(&netlist.display().to_string());
        let flat = flatten_with_parts(&deck, &FlattenOptions::default());
        let mut n = Self::default();
        for e in &flat.elements {
            if e.path.is_empty() {
                n.elements.insert(e.name.clone());
            }
            n.nodes.extend(e.nodes.iter().cloned());
        }
        for p in &flat.parts {
            n.elements.insert(p.name.clone());
            n.nodes.extend(p.nodes.iter().cloned());
        }
        n.params.extend(flat.global_params.keys().cloned());
        for d in flat.directives.iter().filter(|d| d.name == ".stim") {
            let mut words = d.text.split_whitespace().skip(1);
            if let (Some(i), Some(drive)) = (words.next(), words.next()) {
                n.stimuli.insert((i.to_owned(), drive.to_owned()));
            }
        }
        n
    }

    fn is_node(&self, name: &str) -> bool {
        name == "0" || name == "gnd" || self.nodes.contains(name)
    }
}

/// Reader state.
struct Reader<'a> {
    file: String,
    dir: PathBuf,
    problems: Vec<Problem>,
    library: Option<&'a PartLibrary>,
    names: &'a NetlistNames,
    kicad: Option<Result<KicadNetlist, ()>>,
    kicad_path: Option<(String, usize, usize)>,
    keys: BTreeMap<(usize, usize), String>,
}

/// Place of an entry: line and column of its key.
fn at(e: &Entry) -> (usize, usize) {
    (e.key_span.start.line, e.key_span.start.col)
}

fn at_node(n: &Node) -> (usize, usize) {
    (n.span.start.line, n.span.start.col)
}

/// A name of letters, digits and `_`, starting with a letter or `_`.
fn is_name(s: &str) -> bool {
    let mut c = s.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
}

/// Text that fits into one netlist line as one word.
fn is_word(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| !c.is_whitespace() && !c.is_control() && !"{}=;'\"".contains(c))
}

/// SPICE number for a TOML number: the shortest text with the same bits.
fn number_text(n: &Node) -> Option<(String, f64)> {
    match n.data {
        Data::Int(i) => Some((i.to_string(), i as f64)),
        Data::Float(f) if f.is_finite() => Some((format!("{f:?}"), f)),
        _ => None,
    }
}

/// SPICE number for a quantity string: number, then the prefix as SPICE suffix (`10 uF` is
/// `10u`, `2 MOhm` is `2meg`, `5 m` is `5`): the same text a hand-written card has.
fn spice_text(text: &str, has_prefix: bool) -> String {
    let t = text.trim();
    let end = t
        .char_indices()
        .find(|&(k, c)| {
            !(c.is_ascii_digit()
                || c == '.'
                || ((c == '+' || c == '-') && (k == 0 || t[..k].ends_with(['e', 'E'])))
                || ((c == 'e' || c == 'E')
                    && t[k + 1..]
                        .starts_with(|n: char| n.is_ascii_digit() || n == '+' || n == '-')))
        })
        .map_or(t.len(), |(k, _)| k);
    let (number, rest) = (&t[..end], t[end..].trim_start());
    if !has_prefix {
        return number.to_owned();
    }
    let suffix = match rest.chars().next() {
        Some('M') => "meg",
        Some('µ' | 'μ' | 'u') => "u",
        Some('f') => "f",
        Some('p') => "p",
        Some('n') => "n",
        Some('m') => "m",
        Some('k') => "k",
        Some('G') => "g",
        Some('T') => "t",
        _ => "",
    };
    format!("{number}{suffix}")
}

/// A value of `unit` (SPEC section 5.1): TOML number, quantity string or `{expression}`.
/// `Ok`: the SPICE text and the number (`None` for an expression).
fn value_in(
    n: &Node,
    unit: &str,
    what: &str,
) -> Result<(String, Option<f64>), (&'static str, String)> {
    if let Some((text, v)) = number_text(n) {
        return Ok((text, Some(v)));
    }
    if matches!(n.data, Data::Float(_)) {
        return Err(("E0033", format!("{what} must be a finite number")));
    }
    let Some(text) = n.as_str() else {
        return Err((
            "E0006",
            format!(
                "{what} must be a number or quantity, found {}",
                n.type_name()
            ),
        ));
    };
    let t = text.trim();
    if let Some(inner) = t.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        if inner.trim().is_empty() || inner.contains(['{', '}']) || inner.contains(char::is_control)
        {
            return Err(("E0032", format!("`{text}` is not a valid expression")));
        }
        return Ok((format!("{{{inner}}}"), None));
    }
    let q = parse_quantity(text);
    match q.kind() {
        QuantityError::Malformed => Err(("E0032", format!("`{text}` is not a valid quantity"))),
        QuantityError::UnknownUnit => {
            let sug = unit_suggestion(&q.bad_unit);
            let hint = if sug.is_empty() {
                String::new()
            } else {
                format!("; did you mean `{sug}`?")
            };
            Err((
                "E0030",
                format!("unknown unit `{}` in `{text}`{hint}", q.bad_unit),
            ))
        }
        QuantityError::None if !q.q.unit.is_empty() && q.q.unit != unit && !unit.is_empty() => {
            Err((
                "E0031",
                format!("`{text}` is in `{}`, but {what} expects `{unit}`", q.q.unit),
            ))
        }
        QuantityError::None if !q.q.value.is_finite() => {
            Err(("E0033", format!("{what} must be a finite number")))
        }
        QuantityError::None => Ok((spice_text(text, q.q.has_prefix), Some(q.q.value))),
    }
}

impl Reader<'_> {
    fn bad(
        &mut self,
        code: &str,
        (line, col): (usize, usize),
        key: &str,
        message: impl Into<String>,
    ) {
        self.problems.push(Problem {
            code: code.to_owned(),
            message: message.into(),
            file: self.file.clone(),
            line,
            col,
            key: key.to_owned(),
        });
    }

    fn table<'n>(&mut self, n: &'n Node, key: &str, what: &str) -> Option<&'n Table> {
        let t = n.as_table();
        if t.is_none() {
            self.bad("E1501", at_node(n), key, format!("{what} must be a table"));
        }
        t
    }

    fn string<'n>(&mut self, e: &'n Entry, key: &str) -> Option<&'n str> {
        let s = e.value.as_str();
        if s.is_none() {
            let text = format!("{} must be a string, found {}", e.key, e.value.type_name());
            self.bad("E1501", at(e), key, text);
        }
        s
    }

    /// Entries of `t` outside of `allowed` are E1500.
    fn known(&mut self, t: &Table, allowed: &[&str], key: &str, place: &str) {
        for e in &t.entries {
            if !allowed.contains(&e.key.as_str()) {
                let text = format!("unknown key '{}' in {place}", e.key);
                self.bad("E1500", at(e), &format!("{key}.{}", e.key), text);
            }
        }
    }

    /// The net of `value` for a pin; `None` after a problem.
    fn node(&mut self, e: &Entry, key: &str) -> Option<String> {
        let value = self.string(e, key)?;
        if let Some(net) = value.strip_prefix("net:") {
            let node = net.to_ascii_lowercase();
            if !is_word(net) {
                let text = format!("node '{value}' must be <ref>.<pin> or net:<name>");
                self.bad("E1507", at(e), key, text);
                return None;
            }
            if !self.names.is_node(&node) {
                let text = format!("net '{net}' is not a node of the netlist");
                self.bad("E1508", at(e), key, text);
                return None;
            }
            return Some(node);
        }
        let Some((r, pin)) = value
            .split_once('.')
            .filter(|(r, p)| is_word(r) && is_word(p) && !p.contains('.'))
        else {
            let text = format!("node '{value}' must be <ref>.<pin> or net:<name>");
            self.bad("E1507", at(e), key, text);
            return None;
        };
        let Some((path, line, col)) = self.kicad_path.clone() else {
            let text = format!("connector pin '{value}' needs the key kicad_netlist");
            self.bad("E1509", at(e), key, text);
            return None;
        };
        if self.kicad.is_none() {
            let full = self.dir.join(&path);
            let read = std::fs::read(&full)
                .map_err(|err| {
                    let why = match err.kind() {
                        std::io::ErrorKind::NotFound => "not found".to_owned(),
                        _ => err.to_string(),
                    };
                    format!("cannot read kicad_netlist '{path}': {why}")
                })
                .and_then(|b| {
                    KicadNetlist::parse(&String::from_utf8_lossy(&b)).map_err(|(l, m)| {
                        format!("invalid KiCad netlist {}:{l}: {m}", full.display())
                    })
                });
            self.kicad = Some(match read {
                Ok(n) => Ok(n),
                Err(text) => {
                    self.bad("E1510", (line, col), "kicad_netlist", text);
                    Err(())
                }
            });
        }
        let Some(Ok(kicad)) = &self.kicad else {
            return None;
        };
        let Some(pins) = kicad.parts.get(r) else {
            let text = format!("connector '{r}' is not in the KiCad netlist {path}");
            self.bad("E1511", at(e), key, text);
            return None;
        };
        let Some(net) = pins.get(pin) else {
            let list: Vec<&str> = pins.keys().map(String::as_str).collect();
            let text = format!(
                "connector '{r}' has no pin '{pin}' (pins: {})",
                list.join(", ")
            );
            self.bad("E1512", at(e), key, text);
            return None;
        };
        let node = kicad::node_of(net);
        if !self.names.is_node(&node) {
            let text = format!(
                "pin {r}.{pin} is on the KiCad net '{net}'; '{node}' is not a node of the netlist"
            );
            self.bad("E1513", at(e), key, text);
            return None;
        }
        Some(node)
    }
}

/// A parameter of a part by its name in the part file.
fn param<'d>(def: &'d PartDef, name: &str) -> Option<&'d ParamDef> {
    def.params.iter().find(|p| p.name == name)
}

/// Read `[[devices]]`; `swept`: `(device, parameter)` -> global parameter of the step.
fn devices(r: &mut Reader<'_>, node: &Node, swept: &Swept) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    let Some(items) = node
        .as_array()
        .filter(|_| matches!(node.data, Data::Array(_)))
    else {
        r.bad(
            "E1501",
            at_node(node),
            "devices",
            "devices must be [[devices]] tables",
        );
        return out;
    };
    if !items.is_empty() && r.library.is_none() && !r.problems.iter().any(|p| p.code == "E1516") {
        let text = "devices need a part library: give --library <dir>";
        r.bad("E1516", at_node(&items[0]), "devices", text);
    }
    let mut names: Vec<(String, usize)> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let key = format!("devices[{i}]");
        let Some(t) = r.table(item, &key, "a device") else {
            continue;
        };
        let head = at_node(item);
        let allowed = ["name", "part", "nodes", "params", "features", "stimulus"];
        r.known(t, &allowed, &key, "a device");
        let missing = |r: &mut Reader<'_>, what: &str| {
            r.bad("E1503", head, &key, format!("device needs {what}"));
        };
        // Name.
        let name = match t.entry("name") {
            None => {
                missing(r, "name");
                None
            }
            Some(e) => {
                let k = format!("{key}.name");
                r.string(e, &k).map(str::to_owned).filter(|n| {
                    let lower = n.to_ascii_lowercase();
                    if !is_name(n) {
                        let text = format!(
                            "device name '{n}' must be letters, digits and _, starting with a letter"
                        );
                        r.bad("E1504", at(e), &k, text);
                        return false;
                    }
                    if let Some((_, line)) = names.iter().find(|(m, _)| m.eq_ignore_ascii_case(n)) {
                        let text = format!("device name '{n}' given twice, first in line {line}");
                        r.bad("E1505", at(e), &k, text);
                        return false;
                    }
                    names.push((n.clone(), at(e).0));
                    let card = format!("x{lower}");
                    if r.names.elements.contains(&lower) || r.names.elements.contains(&card) {
                        let text = format!(
                            "device name '{n}' clashes with an element of the netlist (X{n} or {n})"
                        );
                        r.bad("E1506", at(e), &k, text);
                        return false;
                    }
                    true
                })
            }
        };
        // Part.
        let mut def: Option<&PartDef> = None;
        let part = match t.entry("part") {
            None => {
                missing(r, "part");
                None
            }
            Some(e) => {
                let k = format!("{key}.part");
                let id = r.string(e, &k).map(str::to_owned);
                if let (Some(id), Some(library)) = (&id, r.library) {
                    match library.find(id) {
                        None => r.bad("E0200", at(e), &k, format!("unknown part '{id}'")),
                        Some(f) => match &f.def {
                            Some(d) => def = Some(d),
                            None => r.bad(
                                "E0207",
                                at(e),
                                &k,
                                format!("part '{id}' fails validation, see {}", f.display),
                            ),
                        },
                    }
                }
                id
            }
        };
        // Nodes in the order of the pins of the part.
        let mut nodes = Vec::new();
        match t.entry("nodes") {
            None => missing(r, "nodes"),
            Some(e) => {
                let k = format!("{key}.nodes");
                if let Some(nt) = r.table(&e.value, &k, "nodes") {
                    if let Some(d) = def {
                        for pe in &nt.entries {
                            if !d.pins.contains(&pe.key) {
                                let text = format!(
                                    "part '{}' has no pin '{}' (pins: {})",
                                    d.id,
                                    pe.key,
                                    d.pins.join(", ")
                                );
                                r.bad("E1515", at(pe), &format!("{k}.{}", pe.key), text);
                            }
                        }
                        for pin in &d.pins {
                            match nt.entry(pin) {
                                None => {
                                    let text = format!(
                                        "pin '{pin}' of part '{}' is not connected; nodes needs every pin ({})",
                                        d.id,
                                        d.pins.join(", ")
                                    );
                                    r.bad("E1514", at(e), &k, text);
                                }
                                Some(pe) => {
                                    if let Some(n) = r.node(pe, &format!("{k}.{pin}")) {
                                        nodes.push(n);
                                    }
                                }
                            }
                        }
                    } else {
                        for pe in &nt.entries {
                            let _ = r.node(pe, &format!("{k}.{}", pe.key));
                        }
                    }
                }
            }
        }
        // Parameters.
        let mut params = Vec::new();
        if let Some(e) = t.entry("params") {
            let k = format!("{key}.params");
            if let Some(pt) = r.table(&e.value, &k, "params") {
                for pe in &pt.entries {
                    let pk = format!("{k}.{}", pe.key);
                    let Some(d) = def else {
                        continue;
                    };
                    if let Some(v) = param_value(r, d, pe, &pk) {
                        params.push((pe.key.clone(), v));
                    }
                }
            }
        }
        // Features.
        let mut features = Vec::new();
        if let Some(e) = t.entry("features") {
            let k = format!("{key}.features");
            if let Some(ft) = r.table(&e.value, &k, "features") {
                for fe in &ft.entries {
                    let fk = format!("{k}.{}", fe.key);
                    let Some(on) = fe.value.as_bool() else {
                        let text = format!("feature '{}' must be true or false", fe.key);
                        r.bad("E1501", at(fe), &fk, text);
                        continue;
                    };
                    if let Some(d) = def {
                        if !d.features.iter().any(|f| f.name == fe.key) {
                            let text = format!("unknown feature '{}' for part '{}'", fe.key, d.id);
                            r.bad("E0203", at(fe), &fk, text);
                            continue;
                        }
                    }
                    features.push(format!("{}{}", if on { '+' } else { '-' }, fe.key));
                }
            }
        }
        // Stimuli of the drives.
        let mut stimuli = Vec::new();
        if let Some(e) = t.entry("stimulus") {
            let k = format!("{key}.stimulus");
            if let Some(st) = r.table(&e.value, &k, "stimulus") {
                for se in &st.entries {
                    let sk = format!("{k}.{}", se.key);
                    let Some(text) = stimulus_text(r, &se.value, at(se), &sk) else {
                        continue;
                    };
                    if let (Some(d), Some(n)) = (def, &name) {
                        if !d.drives.iter().any(|x| x.name == se.key) {
                            let text = format!("unknown drive '{}' for part '{}'", se.key, d.id);
                            r.bad("E0267", at(se), &sk, text);
                            continue;
                        }
                        let lower = n.to_ascii_lowercase();
                        if r.names
                            .stimuli
                            .contains(&(format!("x{lower}"), se.key.clone()))
                        {
                            let text = format!(
                                "drive '{}' of 'X{n}' has a .stim line in the netlist too",
                                se.key
                            );
                            r.bad("E0272", at(se), &sk, text);
                            continue;
                        }
                        let (line, col) = at(se);
                        stimuli.push((
                            se.key.clone(),
                            Generated {
                                text: format!(".stim X{n} {} {text}", se.key),
                                line,
                                col,
                                key: sk,
                            },
                        ));
                    }
                }
            }
        }
        let (Some(name), Some(part), Some(d)) = (name, part, def) else {
            continue;
        };
        if nodes.len() != d.pins.len() {
            continue;
        }
        let my_swept: Vec<(String, String)> = swept
            .iter()
            .filter(|((dev, _), _)| dev.eq_ignore_ascii_case(&name))
            .map(|((_, p), g)| (p.clone(), g.clone()))
            .collect();
        let (line, col) = head;
        out.push(Device {
            head: Generated {
                text: format!("X{name} {} {part}", nodes.join(" ")),
                line,
                col,
                key: key.clone(),
            },
            name,
            part,
            params,
            swept: my_swept,
            features,
            stimuli,
            drives: d.drives.iter().map(|x| x.name.clone()).collect(),
        });
    }
    out
}

/// The `.stim` text of a stimulus value: one line, `<mode> <arguments>`, its mode checked.
fn stimulus_text(r: &mut Reader<'_>, n: &Node, place: (usize, usize), key: &str) -> Option<String> {
    let Some(text) = n.as_str() else {
        let text = format!(
            "stimulus must be a string with a .stim mode, like \"steps 0:1 1m:3\", found {}",
            n.type_name()
        );
        r.bad("E1501", place, key, text);
        return None;
    };
    if text.contains(char::is_control) {
        r.bad(
            "E1517",
            place,
            key,
            "stimulus must be one line without control characters",
        );
        return None;
    }
    if let Err(e) = lohuwika_libformat::stimulus::parse(text) {
        r.bad(e.code, place, key, e.message);
        return None;
    }
    Some(text.trim().to_owned())
}

/// The card text of a parameter value; `None` after a problem.
fn param_value(r: &mut Reader<'_>, d: &PartDef, e: &Entry, key: &str) -> Option<String> {
    let Some(p) = param(d, &e.key) else {
        let text = format!("unknown parameter '{}' for part '{}'", e.key, d.id);
        r.bad("E0201", at(e), key, text);
        return None;
    };
    if !p.adjustable {
        let text = format!("parameter '{}' of part '{}' is not adjustable", e.key, d.id);
        r.bad("E0050", at(e), key, text);
        return None;
    }
    let invalid = |r: &mut Reader<'_>, shown: &str, why: &str| {
        let text = format!(
            "parameter '{}' of part '{}': invalid value '{shown}': {why}",
            e.key, d.id
        );
        r.bad("E0210", at(e), key, text);
    };
    match p.ty.as_str() {
        "boolean" => {
            return match e.value.as_bool() {
                Some(b) => Some(b.to_string()),
                None => {
                    invalid(r, &shown(&e.value), "expected true or false");
                    None
                }
            };
        }
        "enum" | "string" => {
            let Some(s) = e.value.as_str() else {
                invalid(r, &shown(&e.value), "expected a word");
                return None;
            };
            if !is_word(s) {
                r.bad(
                    "E1517",
                    at(e),
                    key,
                    format!("value '{s}' cannot be one word of a netlist card"),
                );
                return None;
            }
            if p.ty == "enum" && !p.choices.iter().any(|c| c.eq_ignore_ascii_case(s)) {
                invalid(r, s, &format!("expected one of {}", p.choices.join(", ")));
                return None;
            }
            return Some(s.to_owned());
        }
        _ => {}
    }
    let what = format!("parameter '{}'", e.key);
    let (text, v) = match value_in(&e.value, &p.unit, &what) {
        Ok(x) => x,
        Err((code, text)) => {
            r.bad(code, at(e), key, text);
            return None;
        }
    };
    if let Some(v) = v {
        if p.ty == "integer" && v.fract() != 0.0 {
            invalid(r, &shown(&e.value), "expected a whole number");
            return None;
        }
        if p.min.is_some_and(|m| v < m) || p.max.is_some_and(|m| v > m) {
            let limit = |x: Option<f64>, none: &str| x.map_or_else(|| none.to_owned(), fmt_g);
            let text = format!(
                "parameter '{}' = {} outside [{}, {}]",
                e.key,
                fmt_g(v),
                limit(p.min, "-inf"),
                limit(p.max, "inf")
            );
            r.bad("E0202", at(e), key, text);
            return None;
        }
    }
    Some(text)
}

fn shown(n: &Node) -> String {
    match &n.data {
        Data::Str(s) => s.clone(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => fmt_g(*f),
        Data::Bool(b) => b.to_string(),
        _ => n.type_name().to_owned(),
    }
}

/// What a sweep or tolerance entry names: a device parameter or a global parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Device {
        device: String,
        param: String,
        unit: String,
    },
    Global(String),
}

/// Read `param` of a sweep (`sweep`) or tolerance entry. A tolerance entry leaves the type of a
/// device parameter to the `.tol` line (LoHuWiKa#336).
fn target(
    r: &mut Reader<'_>,
    e: &Entry,
    key: &str,
    devices: &BTreeMap<String, (String, Option<&PartDef>)>,
    sweep: bool,
) -> Option<Target> {
    let text = r.string(e, key)?;
    if let Some((dev, p)) = text.split_once('.') {
        let Some((name, def)) = devices.get(&dev.to_ascii_lowercase()) else {
            r.bad(
                "E1532",
                at(e),
                key,
                format!("'{text}': no device '{dev}' in [[devices]]"),
            );
            return None;
        };
        let def = (*def)?;
        let Some(pd) = param(def, p) else {
            let text = format!("unknown parameter '{p}' for part '{}'", def.id);
            r.bad("E0201", at(e), key, text);
            return None;
        };
        if sweep && !matches!(pd.ty.as_str(), "real" | "integer" | "") {
            let text = format!(
                "parameter '{p}' of part '{}' is no number; it cannot be swept",
                def.id
            );
            r.bad("E1501", at(e), key, text);
            return None;
        }
        return Some(Target::Device {
            device: name.clone(),
            param: p.to_owned(),
            unit: pd.unit.clone(),
        });
    }
    if !is_name(text) {
        let text =
            format!("param '{text}' must be <device>.<parameter> or a .param of the netlist");
        r.bad("E1501", at(e), key, text);
        return None;
    }
    Some(Target::Global(text.to_ascii_lowercase()))
}

/// Swept device parameters: (device, parameter) -> global parameter of the step.
type Swept = BTreeMap<(String, String), String>;

/// Read `[[sweep]]`: the `.param` and `.step` lines, and the swept device parameters.
fn sweep(
    r: &mut Reader<'_>,
    node: &Node,
    devices: &BTreeMap<String, (String, Option<&PartDef>)>,
) -> (Vec<Generated>, Swept, Vec<Target>) {
    let mut lines = Vec::new();
    let mut swept = BTreeMap::new();
    let mut targets: Vec<Target> = Vec::new();
    let Some(items) = node
        .as_array()
        .filter(|_| matches!(node.data, Data::Array(_)))
    else {
        r.bad(
            "E1501",
            at_node(node),
            "sweep",
            "sweep must be [[sweep]] tables",
        );
        return (lines, swept, targets);
    };
    for (i, item) in items.iter().enumerate() {
        let key = format!("sweep[{i}]");
        let Some(t) = r.table(item, &key, "a sweep entry") else {
            continue;
        };
        let head = at_node(item);
        if i == MAX_SWEEPS {
            let text = format!(
                "[[sweep]] has {} entries; at most {MAX_SWEEPS}",
                items.len()
            );
            r.bad("E1530", head, &key, text);
        }
        let allowed = [
            "param",
            "values",
            "start",
            "stop",
            "step",
            "per_decade",
            "per_octave",
        ];
        r.known(t, &allowed, &key, "a sweep entry");
        let Some(pe) = t.entry("param") else {
            r.bad("E1503", head, &key, "sweep entry needs param");
            continue;
        };
        let Some(tg) = target(r, pe, &format!("{key}.param"), devices, true) else {
            continue;
        };
        let what = match &tg {
            Target::Device { param, .. } => format!("parameter '{param}'"),
            Target::Global(g) => format!("parameter '{g}'"),
        };
        if targets.contains(&tg) {
            let text = format!("parameter '{}' swept twice", shown(&pe.value));
            r.bad("E1536", at(pe), &format!("{key}.param"), text);
            continue;
        }
        let (global, unit) = match &tg {
            Target::Device {
                device,
                param,
                unit,
            } => {
                let g = format!("{}_{param}", device.to_ascii_lowercase());
                if r.names.params.contains(&g) {
                    let text = format!(
                        "the sweep of {device}.{param} needs the .param '{g}', which the netlist has already"
                    );
                    r.bad("E1537", at(pe), &format!("{key}.param"), text);
                    continue;
                }
                (g, unit.clone())
            }
            Target::Global(g) => {
                if !r.names.params.contains(g) {
                    let text = format!(".step: unknown parameter '{g}'");
                    r.bad("E1051", at(pe), &format!("{key}.param"), text);
                    continue;
                }
                (g.clone(), String::new())
            }
        };
        targets.push(tg.clone());
        let forms: Vec<&str> = ["values", "step", "per_decade", "per_octave"]
            .into_iter()
            .filter(|k| t.contains(k))
            .collect();
        if forms.len() != 1 {
            let text = if forms.is_empty() {
                "sweep entry needs one of values, step, per_decade, per_octave".to_owned()
            } else {
                format!("sweep entry has {}; give one", forms.join(" and "))
            };
            r.bad("E1531", head, &key, text);
            continue;
        }
        let num = |r: &mut Reader<'_>, k: &str| -> Option<(String, f64)> {
            let Some(e) = t.entry(k) else {
                r.bad(
                    "E1531",
                    head,
                    &key,
                    format!("sweep entry with {} needs {k}", forms[0]),
                );
                return None;
            };
            let ek = format!("{key}.{k}");
            match value_in(&e.value, &unit, &what) {
                Ok((text, Some(v))) => Some((text, v)),
                Ok((_, None)) => {
                    r.bad(
                        "E1501",
                        at(e),
                        &ek,
                        format!("{k} must be a number, not an expression"),
                    );
                    None
                }
                Err((code, text)) => {
                    r.bad(code, at(e), &ek, text);
                    None
                }
            }
        };
        let (step, first) = if forms[0] == "values" {
            let Some(ve) = t.entry("values") else {
                continue;
            };
            let vk = format!("{key}.values");
            let Some(list) = ve.value.as_array().filter(|l| !l.is_empty()) else {
                r.bad(
                    "E1501",
                    at(ve),
                    &vk,
                    "values must be a list with at least one value",
                );
                continue;
            };
            let mut texts = Vec::new();
            for (j, v) in list.iter().enumerate() {
                match value_in(v, &unit, &what) {
                    Ok((text, Some(_))) => texts.push(text),
                    Ok((_, None)) => r.bad(
                        "E1501",
                        at_node(v),
                        &format!("{vk}[{j}]"),
                        "values must be numbers, not expressions",
                    ),
                    Err((code, text)) => r.bad(code, at_node(v), &format!("{vk}[{j}]"), text),
                }
            }
            if texts.len() != list.len() {
                continue;
            }
            let first = texts[0].clone();
            (
                format!(".step param {global} list {}", texts.join(" ")),
                first,
            )
        } else {
            let (Some((a, av)), Some((b, bv))) = (num(r, "start"), num(r, "stop")) else {
                continue;
            };
            let kind = forms[0];
            let fe = t.entry(kind).expect("form key");
            let fk = format!("{key}.{kind}");
            if kind == "step" {
                let Some((d, dv)) = num(r, "step") else {
                    continue;
                };
                if dv == 0.0 || (bv - av) * dv < 0.0 {
                    let text = "step does not lead from start to stop".to_owned();
                    r.bad("E1534", at(fe), &fk, text);
                    continue;
                }
                (format!(".step param {global} {a} {b} {d}"), a)
            } else {
                let Some(points) = fe.value.as_i64().filter(|n| (1..=1_000_000).contains(n)) else {
                    let text = format!("{kind} must be a whole number from 1 to 1000000");
                    r.bad("E1501", at(fe), &fk, text);
                    continue;
                };
                if av <= 0.0 || bv < av {
                    let text = format!("{kind} needs 0 < start <= stop");
                    r.bad("E1533", at(fe), &fk, text);
                    continue;
                }
                let word = if kind == "per_decade" { "dec" } else { "oct" };
                (format!(".step {word} param {global} {a} {b} {points}"), a)
            }
        };
        let (line, col) = head;
        if let Target::Device { device, param, .. } = &tg {
            lines.push(Generated {
                text: format!(".param {global}={first}"),
                line,
                col,
                key: key.clone(),
            });
            swept.insert((device.clone(), param.clone()), global.clone());
        }
        lines.push(Generated {
            text: step,
            line,
            col,
            key: key.clone(),
        });
    }
    (lines, swept, targets)
}

/// Read `[tolerance]`: the `.tol` lines and the run setup.
fn tolerance(
    r: &mut Reader<'_>,
    node: &Node,
    devices: &BTreeMap<String, (String, Option<&PartDef>)>,
    swept: &[Target],
) -> (Vec<Generated>, Option<Method>) {
    let mut lines = Vec::new();
    let key = "tolerance";
    let Some(t) = r.table(node, key, "tolerance") else {
        return (lines, None);
    };
    let head = at_node(node);
    r.known(t, &["n", "seed", "wc", "items"], key, "[tolerance]");
    let mut n = None;
    if let Some(e) = t.entry("n") {
        match e.value.as_i64().filter(|v| (1..=MAX_RUNS).contains(v)) {
            Some(v) => n = usize::try_from(v).ok(),
            None => r.bad(
                "E1542",
                at(e),
                "tolerance.n",
                "n must be a whole number from 1 to 100000",
            ),
        }
    }
    let mut seed = None;
    if let Some(e) = t.entry("seed") {
        match e.value.as_i64().filter(|v| *v >= 0) {
            Some(v) => seed = u64::try_from(v).ok(),
            None => r.bad(
                "E1501",
                at(e),
                "tolerance.seed",
                "seed must be a whole number from 0 to 2^63 - 1",
            ),
        }
    }
    let mut wc = false;
    if let Some(e) = t.entry("wc") {
        match e.value.as_bool() {
            Some(b) => wc = b,
            None => r.bad("E1501", at(e), "tolerance.wc", "wc must be true or false"),
        }
    }
    let method = if wc {
        if t.contains("n") || t.contains("seed") {
            let e = t.entry("wc").expect("wc");
            r.bad(
                "E1543",
                at(e),
                "tolerance.wc",
                "wc = true cannot be used with n or seed",
            );
        }
        Some(Method::WorstCase)
    } else if t.contains("seed") && !t.contains("n") {
        let e = t.entry("seed").expect("seed");
        r.bad("E1543", at(e), "tolerance.seed", "seed needs n");
        None
    } else if let Some(n) = n {
        Some(Method::MonteCarlo { n, seed })
    } else {
        if !t.contains("n") {
            r.bad(
                "E1544",
                head,
                key,
                "[tolerance] needs n (Monte Carlo runs) or wc = true",
            );
        }
        None
    };
    if let Some(e) = t.entry("items") {
        let Some(items) = e.value.as_array() else {
            r.bad(
                "E1501",
                at(e),
                "tolerance.items",
                "items must be a list of tables",
            );
            return (lines, method);
        };
        for (i, item) in items.iter().enumerate() {
            let ik = format!("tolerance.items[{i}]");
            let Some(it) = r.table(item, &ik, "a tolerance item") else {
                continue;
            };
            let place = at_node(item);
            r.known(
                it,
                &["element", "type", "param", "percent", "dist"],
                &ik,
                "a tolerance item",
            );
            let given: Vec<&Entry> = ["element", "type", "param"]
                .iter()
                .filter_map(|k| it.entry(k))
                .collect();
            if given.len() != 1 {
                let text = "tolerance item needs exactly one of element, type, param";
                r.bad("E1546", place, &ik, text);
                continue;
            }
            let te = given[0];
            let tk = format!("{ik}.{}", te.key);
            let percent = match it.entry("percent") {
                None => {
                    r.bad("E1503", place, &ik, "tolerance item needs percent");
                    None
                }
                Some(pe) => {
                    let pk = format!("{ik}.percent");
                    match value_in(&pe.value, "%", "percent") {
                        Ok((text, Some(v))) if (0.0..100.0).contains(&v) => Some(text),
                        Ok((_, Some(v))) => {
                            let text =
                                format!("percent {} must be 0 or more and below 100", fmt_g(v));
                            r.bad("E1540", at(pe), &pk, text);
                            None
                        }
                        Ok((_, None)) => {
                            r.bad("E1501", at(pe), &pk, "percent must be a number");
                            None
                        }
                        Err((code, text)) => {
                            r.bad(code, at(pe), &pk, text);
                            None
                        }
                    }
                }
            };
            let mut dist = String::new();
            if let Some(de) = it.entry("dist") {
                let dk = format!("{ik}.dist");
                match r.string(de, &dk) {
                    Some(d @ ("uniform" | "gauss")) => dist = format!(" dist={d}"),
                    Some(d) => {
                        let text = format!("dist '{d}' is unknown; uniform or gauss");
                        r.bad("E1541", at(de), &dk, text);
                    }
                    None => {}
                }
            }
            let name = match te.key.as_str() {
                "param" => match target(r, te, &tk, devices, false) {
                    Some(tg) if swept.contains(&tg) => {
                        let text = format!(
                            "parameter '{}' is in [[sweep]] and [tolerance]",
                            shown(&te.value)
                        );
                        r.bad("E1535", at(te), &tk, text);
                        None
                    }
                    // LoHuWiKa#336: the `.tol` line checks type, value and range of the parameter.
                    Some(Target::Device { device, param, .. }) => Some(format!(
                        "x{}.{}",
                        device.to_ascii_lowercase(),
                        param.to_ascii_lowercase()
                    )),
                    Some(Target::Global(_)) => {
                        let text = format!(
                            "tolerance of parameter '{}' is not supported: --mc and --wc vary the R, C and L of the netlist and the parameters of devices",
                            shown(&te.value)
                        );
                        r.bad("E1545", at(te), &tk, text);
                        None
                    }
                    None => None,
                },
                "type" => match r.string(te, &tk) {
                    Some(ty) if ["r", "c", "l"].contains(&ty.to_ascii_lowercase().as_str()) => {
                        Some(ty.to_ascii_lowercase())
                    }
                    Some(ty) => {
                        r.bad(
                            "E1548",
                            at(te),
                            &tk,
                            format!("type '{ty}' must be r, c or l"),
                        );
                        None
                    }
                    None => None,
                },
                _ => match r.string(te, &tk) {
                    Some(el) if is_word(el) => Some(el.to_ascii_lowercase()),
                    Some(el) => {
                        let text = format!("element '{el}' cannot be one word of a .tol line");
                        r.bad("E1517", at(te), &tk, text);
                        None
                    }
                    None => None,
                },
            };
            let (Some(name), Some(percent)) = (name, percent) else {
                continue;
            };
            let (line, col) = at(te);
            lines.push(Generated {
                text: format!(".tol {name} {percent}{dist}"),
                line,
                col,
                key: tk,
            });
        }
    }
    (lines, method)
}

/// `format_version`: absent, or `"1.0"`.
fn format_version(r: &mut Reader<'_>, e: &Entry) {
    let Some(v) = r.string(e, "format_version") else {
        return;
    };
    let parsed = v
        .split_once('.')
        .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)));
    match parsed {
        None => r.bad(
            "E1502",
            at(e),
            "format_version",
            format!("format_version '{v}' must be \"<MAJOR>.<MINOR>\", like \"{PROJECT_FORMAT}\""),
        ),
        Some((1, 0)) => {}
        Some(_) => r.bad(
            "E1502",
            at(e),
            "format_version",
            format!("format_version '{v}' is not supported; this LoHuWiKa reads {PROJECT_FORMAT}"),
        ),
    }
}

/// Library of `dirs`; problems of the library go to `problems`.
pub(crate) fn library(dirs: &[String], problems: &mut Vec<Problem>) -> Option<PartLibrary> {
    if dirs.is_empty() {
        return None;
    }
    match PartLibrary::load(dirs) {
        Err(errors) => {
            problems.extend(errors.iter().map(|e| Problem::of_part(e, "")));
            None
        }
        Ok(l) => {
            let errors: Vec<Problem> = l.errors().map(|e| Problem::of_part(e, "")).collect();
            if errors.is_empty() {
                Some(l)
            } else {
                problems.extend(errors);
                None
            }
        }
    }
}

/// Read and check the project file `file` (already a valid TOML file with `doc`) against the
/// netlist `netlist` and `library`. `tests`: the `stimulus` of the `[[tests]]`. All problems
/// are returned, not only the first.
pub(crate) fn read(
    file: &Path,
    doc: &Table,
    netlist: Option<&Path>,
    library: Option<&PartLibrary>,
    libraries_given: bool,
    tests: &[TestStimulus],
) -> Result<Sidecar, Vec<Problem>> {
    let names = netlist.map(NetlistNames::read).unwrap_or_default();
    let shown = file.display().to_string();
    let mut r = Reader {
        file: shown.clone(),
        dir: match file.parent() {
            Some(d) if !d.as_os_str().is_empty() => d.to_owned(),
            _ => PathBuf::from("."),
        },
        problems: Vec::new(),
        library,
        names: &names,
        kicad: None,
        kicad_path: None,
        keys: BTreeMap::new(),
    };
    for e in &doc.entries {
        if e.key == "instances" {
            let text =
                "unknown key 'instances'; devices are [[devices]] tables (docs/api/project.md)";
            r.bad("E1500", at(e), "instances", text);
        } else if !TOP_KEYS.contains(&e.key.as_str()) {
            r.bad("E1500", at(e), &e.key, format!("unknown key '{}'", e.key));
        }
    }
    if let Some(e) = doc.entry("format_version") {
        format_version(&mut r, e);
    }
    if let Some(e) = doc.entry("kicad_netlist") {
        if let Some(p) = r.string(e, "kicad_netlist") {
            let (line, col) = at(e);
            r.kicad_path = Some((p.to_owned(), line, col));
        }
    }
    // Devices by name, for sweep and tolerance.
    let mut by_name: BTreeMap<String, (String, Option<&PartDef>)> = BTreeMap::new();
    if let Some(Data::Array(items)) = doc.get("devices").map(|n| &n.data) {
        for item in items {
            let Some(t) = item.as_table() else { continue };
            let Some(n) = t.get("name").and_then(Node::as_str) else {
                continue;
            };
            let def = t
                .get("part")
                .and_then(Node::as_str)
                .and_then(|p| library.and_then(|l| l.find(p)))
                .and_then(|f| f.def.as_ref());
            by_name
                .entry(n.to_ascii_lowercase())
                .or_insert((n.to_owned(), def));
        }
    }
    let (sweep_lines, swept, targets) = match doc.get("sweep") {
        Some(n) => sweep(&mut r, n, &by_name),
        None => Default::default(),
    };
    let (tol_lines, method) = match doc.get("tolerance") {
        Some(n) => tolerance(&mut r, n, &by_name, &targets),
        None => (Vec::new(), None),
    };
    let devices = match doc.get("devices") {
        // A library with errors: its problems are those of the caller.
        Some(n) if !libraries_given || library.is_some() => devices(&mut r, n, &swept),
        _ => Vec::new(),
    };
    let mut overrides = Vec::new();
    for s in tests {
        let Some((dev, drive)) = s
            .target
            .split_once('.')
            .filter(|(d, x)| is_name(d) && is_name(x))
        else {
            let text = format!("stimulus '{}' must be <device>.<drive>", s.target);
            r.bad("E1520", (s.line, s.col), &s.key, text);
            continue;
        };
        let Some(d) = devices.iter().find(|d| d.name.eq_ignore_ascii_case(dev)) else {
            if !by_name.contains_key(&dev.to_ascii_lowercase()) {
                let text = format!(
                    "stimulus '{}' of test '{}': no device '{dev}' in [[devices]]",
                    s.target, s.test
                );
                r.bad("E1521", (s.line, s.col), &s.key, text);
            }
            continue;
        };
        if !d.drives.iter().any(|x| x == drive) {
            let text = format!("unknown drive '{drive}' for part '{}'", d.part);
            r.bad("E0267", (s.line, s.col), &s.key, text);
            continue;
        }
        if s.text.contains(char::is_control) {
            r.bad(
                "E1517",
                (s.line, s.col),
                &s.key,
                "stimulus must be one line without control characters",
            );
            continue;
        }
        if let Err(e) = lohuwika_libformat::stimulus::parse(&s.text) {
            r.bad(e.code, (s.line, s.col), &s.key, e.message);
            continue;
        }
        overrides.push(s.clone());
    }
    if !r.problems.is_empty() {
        return Err(r.problems);
    }
    let mut keys = std::mem::take(&mut r.keys);
    let mut note = |g: &Generated| {
        keys.insert((g.line, g.col), g.key.clone());
    };
    for d in &devices {
        note(&d.head);
        for (_, g) in &d.stimuli {
            note(g);
        }
    }
    for g in sweep_lines.iter().chain(&tol_lines) {
        note(g);
    }
    for o in &overrides {
        keys.insert((o.line, o.col), o.key.clone());
    }
    Ok(Sidecar {
        file: shown,
        devices,
        sweep_line: doc.entry("sweep").map(|e| at(e).0),
        sweep: sweep_lines,
        tolerance_line: doc.entry("tolerance").map(|e| at(e).0),
        tolerance: tol_lines,
        method,
        overrides,
        keys,
    })
}

/// Parse the project file: its text as TOML. `Err`: E1303 or E1304 as [`Problem`].
pub(crate) fn parse(file: &Path) -> Result<Table, Problem> {
    let shown = file.display().to_string();
    let bytes = std::fs::read(file).map_err(|e| Problem {
        code: "E1303".to_owned(),
        message: format!("cannot read project '{shown}': {e}"),
        file: String::new(),
        line: 0,
        col: 0,
        key: String::new(),
    })?;
    toml::parse(&String::from_utf8_lossy(&bytes)).map_err(|e| Problem {
        code: "E1304".to_owned(),
        message: format!("invalid project file {shown}:{}: {}", e.pos.line, e.message),
        file: String::new(),
        line: 0,
        col: 0,
        key: String::new(),
    })
}

/// True when `arg` names a project file (`lohuwika run <project>`).
pub(crate) fn is_project(arg: &str) -> bool {
    arg.ends_with(crate::pdf_report::project::PROJECT_SUFFIX)
        || arg.ends_with(crate::pdf_report::project::OLD_PROJECT_SUFFIX)
}

/// What `lohuwika run <project>` gave on the command line besides the project.
pub(crate) struct RunArgs<'a> {
    pub args: &'a [String],
    pub project: &'a str,
    pub libraries: &'a [String],
    pub mc: bool,
    pub seed: bool,
    pub wc: bool,
}

/// `lohuwika run <project>` (LoHuWiKa#335): the netlist of the project with the lines of its
/// devices, sweep and tolerance. `--mc`, `--seed` and `--wc` of the command line win over
/// `[tolerance]`. Problems of the project file: all on `err`, exit 1, nothing runs.
pub(crate) fn run_project(
    a: &RunArgs<'_>,
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> i32 {
    let fail = |err: &mut dyn std::io::Write, problems: &[Problem]| {
        for p in problems {
            let _ = writeln!(err, "{}", p.text());
        }
        crate::EXIT_INPUT
    };
    use crate::pdf_report::project;
    let loaded = project::load(a.project).and_then(|p| match p.file.clone() {
        Some(file) => Ok((p, file)),
        None => Err(project::no_project_file(a.project)),
    });
    let (p, file) = match loaded {
        Ok(found) => found,
        Err(f) => {
            for l in &f.lines {
                let _ = writeln!(err, "{l}");
            }
            return crate::EXIT_INPUT;
        }
    };
    let doc = match parse(&file) {
        Ok(d) => d,
        Err(p) => return fail(err, &[p]),
    };
    let Some(netlist) = p.netlist.clone() else {
        let text = format!(
            "invalid project file {}:1: no netlist; lohuwika run <project> needs the key netlist",
            file.display()
        );
        let _ = writeln!(err, "error E1304: {text}");
        return crate::EXIT_INPUT;
    };
    let mut problems = Vec::new();
    let library = library(a.libraries, &mut problems);
    let names = netlist.is_file().then_some(netlist.as_path());
    let sidecar = match read(
        &file,
        &doc,
        names,
        library.as_ref(),
        !a.libraries.is_empty(),
        &[],
    ) {
        Ok(s) if problems.is_empty() => s,
        Ok(_) => return fail(err, &problems),
        Err(more) => {
            problems.extend(more);
            return fail(err, &problems);
        }
    };
    if let (Some(_), Some(line)) = (sidecar.sweep_line, sidecar.tolerance_line) {
        let p = Problem {
            code: "E1547".to_owned(),
            message: "[[sweep]] and [tolerance] cannot run together in lohuwika run; remove one"
                .to_owned(),
            file: sidecar.file.clone(),
            line,
            col: 1,
            key: "tolerance".to_owned(),
        };
        return fail(err, &[p]);
    }
    let shown = netlist.display().to_string();
    let mut args: Vec<String> = a
        .args
        .iter()
        .map(|x| {
            if x == a.project {
                shown.clone()
            } else {
                x.clone()
            }
        })
        .collect();
    match sidecar.method {
        Some(Method::MonteCarlo { n, seed }) if !a.wc => {
            if !a.mc {
                args.extend(["--mc".to_owned(), n.to_string()]);
            }
            if let (Some(s), false) = (seed, a.seed) {
                args.extend(["--seed".to_owned(), s.to_string()]);
            }
        }
        Some(Method::WorstCase) if !a.mc && !a.wc => args.push("--wc".to_owned()),
        _ => {}
    }
    if !sidecar.adds_lines() {
        return crate::run_command(&args, out, err);
    }
    let lines = sidecar.lines(&shown, None);
    lohuwika_spice::netlist::with_project_lines(lines, || crate::run_command(&args, out, err))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantities_become_the_text_of_a_hand_written_card() {
        assert_eq!(spice_text("10 uF", true), "10u");
        assert_eq!(spice_text("2 MOhm", true), "2meg");
        assert_eq!(spice_text("2 mOhm", true), "2m");
        assert_eq!(spice_text("1.5e-3 kOhm", true), "1.5e-3k");
        assert_eq!(spice_text("5 m", false), "5");
        assert_eq!(spice_text("-3", false), "-3");
        assert_eq!(spice_text("4.7µF", true), "4.7u");
    }

    #[test]
    fn values_check_the_unit() {
        let node = |text: &str| Node {
            span: lohuwika_libformat::toml::Span {
                start: lohuwika_libformat::toml::Pos { line: 1, col: 1 },
                end: lohuwika_libformat::toml::Pos { line: 1, col: 1 },
            },
            data: Data::Str(text.to_owned()),
        };
        assert_eq!(
            value_in(&node("3 m"), "m", "p"),
            Ok(("3".to_owned(), Some(3.0)))
        );
        assert_eq!(
            value_in(&node("3 V"), "m", "p").map_err(|e| e.0),
            Err("E0031")
        );
        assert_eq!(
            value_in(&node("3 x"), "m", "p").map_err(|e| e.0),
            Err("E0030")
        );
        assert_eq!(
            value_in(&node("x"), "m", "p").map_err(|e| e.0),
            Err("E0032")
        );
        assert_eq!(
            value_in(&node("{2*a}"), "m", "p"),
            Ok(("{2*a}".to_owned(), None))
        );
    }

    #[test]
    fn names_and_words() {
        assert!(is_name("fan_1"));
        assert!(!is_name("1fan"));
        assert!(!is_name("fan.x"));
        assert!(is_word("J1"));
        assert!(!is_word("a b"));
        assert!(!is_word("a\nb"));
    }
}
