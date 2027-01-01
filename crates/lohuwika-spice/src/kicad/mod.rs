// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! KiCad 10 projects as netlists, read only (LoHuWiKa#242, docs/api/import-kicad.md). Own
//! reader of `.kicad_sch`, no KiCad code; KiCad need not be installed.
//!
//! ```
//! use lohuwika_spice::kicad::{compare_board, import, nets};
//! let project = std::path::Path::new("../../examples/kicad-rc/rc.kicad_pro");
//! let r = import(project, None)?;
//! assert!(r.netlist.contains("\nR1 /out /in 1k\n"));
//! assert_eq!(compare_board(&r, &[]).len(), 2); // R1 and C1 are not on this empty board
//! let mut names: Vec<String> = nets(project)?.into_iter().map(|n| n.name).collect();
//! names.sort();
//! assert_eq!(names, ["/in", "/out", "GND"]);
//! # Ok::<(), lohuwika_spice::kicad::KicadError>(())
//! ```

mod connect;
mod model;
mod project;
mod read;
mod value;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub use connect::Net;
pub use read::MAX_VERSION;

use connect::{Instance, PinOn};
use model::{Component, Places};
use read::{Power, Sheet};

pub(crate) type Result<T> = std::result::Result<T, KicadError>;

/// Why a project cannot be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KicadError {
    /// `E1490` to `E1498`.
    pub code: &'static str,
    /// Text without the code.
    pub message: String,
}

impl KicadError {
    pub(crate) fn new(code: &'static str, message: String) -> Self {
        Self { code, message }
    }
}

impl std::fmt::Display for KicadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for KicadError {}

/// A project as netlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// Netlist text, with title line and `.end`.
    pub netlist: String,
    /// Whole lines: `warning: ...` or `warning W1490: ...`.
    pub warnings: Vec<String>,
    /// All nets with KiCad names, in the order of the pins in the files. Power symbols are not in the pin lists.
    pub nets: Vec<Net>,
    /// Every file read: sheets, project file.
    pub files: Vec<PathBuf>,
    /// `<project>.kicad_pcb` when it exists.
    pub board: Option<PathBuf>,
    /// Symbols on the board: reference -> pin number -> KiCad net name.
    pub board_pins: BTreeMap<String, BTreeMap<String, String>>,
}

/// Pads of one footprint of the board: (number, net name).
pub type Footprint = (String, Vec<(String, Option<String>)>);

const MOST_INSTANCES: usize = 10_000;

struct Loaded {
    sheets: Vec<Sheet>,
    files: Vec<PathBuf>,
    instances: Vec<Instance>,
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned())
}

/// Load `file` as instance with `path`, then its sheets.
fn walk(
    l: &mut Loaded,
    root_dir: &Path,
    file: &Path,
    inst: Instance,
    above: &mut Vec<PathBuf>,
) -> Result<()> {
    let key = canonical(file);
    let sheet = match l.files.iter().position(|f| canonical(f) == key) {
        Some(k) => k,
        None => {
            l.sheets.push(read::sheet(file)?);
            l.files.push(file.to_owned());
            l.sheets.len() - 1
        }
    };
    let me = l.instances.len();
    let inst = Instance { sheet, ..inst };
    let (path, uuid_path, depth) = (inst.path.clone(), inst.uuid_path.clone(), inst.depth);
    l.instances.push(inst);
    above.push(key);
    let folder = file.parent().unwrap_or(Path::new(""));
    let children: Vec<_> = l.sheets[sheet].sheets.clone();
    for (k, s) in children.iter().enumerate() {
        let name = &s.file.replace('\\', "/");
        let mut child = folder.join(name);
        if !child.is_file() {
            child = root_dir.join(name);
        }
        if !child.is_file() {
            return Err(KicadError::new(
                "E1492",
                format!("sheet file '{}' of sheet '{}' not found", s.file, s.name),
            ));
        }
        if above.contains(&canonical(&child)) {
            return Err(KicadError::new(
                "E1495",
                format!("sheet '{}' contains itself", s.name),
            ));
        }
        if l.instances.len() >= MOST_INSTANCES {
            return Err(KicadError::new(
                "E1495",
                format!(
                    "sheet '{}': more than {MOST_INSTANCES} sheet instances",
                    s.name
                ),
            ));
        }
        let next = Instance {
            sheet: 0,
            path: format!("{path}{}/", s.name),
            uuid_path: format!("{uuid_path}/{}", s.uuid),
            parent: Some((me, k)),
            depth: depth + 1,
        };
        walk(l, root_dir, &child, next, above)?;
    }
    above.pop();
    Ok(())
}

/// Net name without the characters that end a word in a netlist.
fn clean(name: &str) -> String {
    let bad = |c: char| c.is_whitespace() || ",()={}'\";$".contains(c);
    name.replace(bad, "_")
}

/// Netlist node of every net; warnings for names that become equal.
fn nodes(nets: &[Net], warnings: &mut Vec<String>) -> Vec<String> {
    let mut taken: BTreeMap<String, String> = BTreeMap::new();
    let mut out = Vec::with_capacity(nets.len());
    // `lohuwika run` takes `0` and `gnd` in any case as ground; KiCad keeps them apart.
    let is_ground = |n: &str| n == "0" || n.eq_ignore_ascii_case("GND");
    let mut ground: Vec<&str> = nets
        .iter()
        .map(|n| n.name.as_str())
        .filter(|n| is_ground(n))
        .collect();
    ground.sort_unstable_by(|a, b| b.cmp(a));
    ground.dedup();
    if ground.len() > 1 {
        let quoted: Vec<String> = ground.iter().map(|n| format!("'{n}'")).collect();
        let (last, rest) = quoted.split_last().expect("two names");
        let all = if rest.len() == 1 { "both" } else { "all" };
        warnings.push(format!(
            "warning: nets {} and {last} {all} become node 0",
            rest.join(", ")
        ));
    }
    taken.insert("0".to_owned(), "0".to_owned());
    for n in nets {
        if is_ground(&n.name) {
            out.push("0".to_owned());
            continue;
        }
        let base = clean(&n.name);
        let mut node = base.clone();
        let mut k = 1;
        while let Some(other) = taken.get(&node.to_ascii_lowercase()) {
            k += 1;
            let next = format!("{base}_{k}");
            if k == 2 {
                warnings.push(format!(
                    "warning: nets '{other}' and '{}' have the same netlist name; '{}' becomes '{next}'",
                    n.name, n.name
                ));
            }
            node = next;
        }
        taken.insert(node.to_ascii_lowercase(), n.name.clone());
        out.push(node);
    }
    out
}

/// Simulation directives of the text items: lines that start with `.`.
fn directives(sheets: &[Sheet], warnings: &mut Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut control = false;
    for s in sheets {
        for t in s.texts.iter().filter(|t| t.trim_start().starts_with('.')) {
            let mut skip = false;
            for line in t.lines().map(str::trim).filter(|l| !l.is_empty()) {
                let low = line.to_ascii_lowercase();
                if low.starts_with(".control") {
                    skip = true;
                    control = true;
                } else if low.starts_with(".endc") {
                    skip = false;
                } else if !skip && low != ".end" {
                    out.push(line.to_owned());
                }
            }
        }
    }
    if control {
        warnings.push("warning: .control blocks are left out".to_owned());
    }
    out
}

fn excluded(fields: &BTreeMap<String, String>) -> bool {
    fields
        .get("Sim.Enable")
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false"))
}

struct Gathered {
    components: BTreeMap<String, (Component, bool)>,
    board_pins: BTreeMap<String, BTreeMap<String, String>>,
}

fn gather(
    l: &Loaded,
    refs: &[Vec<String>],
    pins: &[PinOn],
    nets: &[Net],
    node: &[String],
    warnings: &mut Vec<String>,
) -> Gathered {
    let mut g = Gathered {
        components: BTreeMap::new(),
        board_pins: BTreeMap::new(),
    };
    let mut units: BTreeSet<(String, u32)> = BTreeSet::new();
    let mut seen: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut unannotated = BTreeSet::new();
    for p in pins {
        let inst = &l.instances[p.instance];
        let sheet = &l.sheets[inst.sheet];
        let sym = &sheet.symbols[p.symbol];
        let lib = sheet.lib.get(&sym.lib);
        let reference = &refs[p.instance][p.symbol];
        if reference.starts_with('#') || lib.is_some_and(|x| x.power != Power::No) {
            continue;
        }
        if seen.insert((p.instance, p.symbol)) && !units.insert((reference.clone(), sym.unit)) {
            warnings.push(format!(
                "warning: two symbols have the reference {reference}"
            ));
        }
        if reference.contains('?') {
            unannotated.insert(reference.clone());
        }
        let (c, out) = g.components.entry(reference.clone()).or_insert_with(|| {
            (
                Component {
                    reference: reference.clone(),
                    value: sym.prop("Value").unwrap_or("").to_owned(),
                    fields: BTreeMap::new(),
                    pins: BTreeMap::new(),
                },
                false,
            )
        });
        for (k, v) in &sym.props {
            c.fields.entry(k.clone()).or_insert_with(|| v.clone());
        }
        *out |=
            sym.exclude_from_sim || lib.is_some_and(|x| x.exclude_from_sim) || excluded(&sym.props);
        c.pins
            .entry(p.number.clone())
            .or_insert_with(|| node[p.net].clone());
        if sym.on_board {
            g.board_pins
                .entry(reference.clone())
                .or_default()
                .entry(p.number.clone())
                .or_insert_with(|| nets[p.net].name.clone());
        }
    }
    for r in unannotated {
        warnings.push(format!("warning: symbol {r} is not annotated"));
    }
    g
}

struct Project {
    l: Loaded,
    root: PathBuf,
    dir: PathBuf,
    stem: String,
    refs: Vec<Vec<String>>,
    connected: connect::Connected,
}

fn load(input: &Path) -> Result<Project> {
    let is = |ext: &str| {
        input
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    };
    let root = if is("kicad_pro") {
        std::fs::metadata(input).map_err(|e| {
            KicadError::new("E1498", format!("{}: cannot read: {e}", input.display()))
        })?;
        input.with_extension("kicad_sch")
    } else if is("kicad_sch") {
        input.to_owned()
    } else {
        return Err(KicadError::new(
            "E1490",
            format!(
                "{}: not a KiCad schematic (expected .kicad_pro or .kicad_sch)",
                input.display()
            ),
        ));
    };
    let dir = root.parent().unwrap_or(Path::new("")).to_owned();
    let stem = root
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut l = Loaded {
        sheets: Vec::new(),
        files: Vec::new(),
        instances: Vec::new(),
    };
    let first = Instance {
        sheet: 0,
        path: "/".to_owned(),
        uuid_path: String::new(),
        parent: None,
        depth: 0,
    };
    // The root uuid is known only after reading the root sheet.
    l.sheets.push(read::sheet(&root)?);
    l.files.push(root.clone());
    let first = Instance {
        uuid_path: format!("/{}", l.sheets[0].uuid),
        ..first
    };
    walk(&mut l, &dir, &root, first, &mut Vec::new())?;
    let refs: Vec<Vec<String>> = l
        .instances
        .iter()
        .map(|i| {
            l.sheets[i.sheet]
                .symbols
                .iter()
                .map(|s| connect::reference(s, &i.uuid_path, &l.sheets[0]))
                .collect()
        })
        .collect();
    let connected = connect::connect(&l.sheets, &l.instances, &refs);
    Ok(Project {
        l,
        root,
        dir,
        stem,
        refs,
        connected,
    })
}

/// Nets of the project of `input` with KiCad names, without models. The order is not fixed.
pub fn nets(input: &Path) -> Result<Vec<Net>> {
    Ok(load(input)?.connected.nets)
}

/// Read the project of `input` (`.kicad_pro` or root `.kicad_sch`). `output`: the netlist
/// file, for the paths of `.include` lines.
pub fn import(input: &Path, output: Option<&Path>) -> Result<Imported> {
    let Project {
        l,
        root,
        dir,
        stem,
        refs,
        connected,
    } = load(input)?;
    let mut warnings = Vec::new();
    let node = nodes(&connected.nets, &mut warnings);
    let g = gather(
        &l,
        &refs,
        &connected.pins,
        &connected.nets,
        &node,
        &mut warnings,
    );
    let mut files = l.files.clone();
    let project_file = dir.join(format!("{stem}.lohuwika.toml"));
    let parts = project::parts(&project_file)?;
    if project_file.is_file() {
        files.push(project_file.clone());
    }
    if let Some(unknown) = parts.keys().find(|r| !g.components.contains_key(*r)) {
        return Err(KicadError::new(
            "E1493",
            format!("[kicad.parts]: no symbol '{unknown}' in the schematic"),
        ));
    }
    let places = Places {
        project: &dir,
        output,
    };
    let mut list: Vec<&(Component, bool)> = g.components.values().collect();
    list.sort_by(|a, b| model::natural(&a.0.reference, &b.0.reference));
    let (mut lines, mut models, mut includes, mut missing) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (c, out) in list {
        if *out {
            continue;
        }
        match model::element(c, parts.get(&c.reference), &places)? {
            Some(e) => {
                lines.push(e.line);
                models.extend(e.models);
                if let Some(i) = e.include {
                    if !includes.contains(&i) {
                        includes.push(i);
                    }
                }
            }
            None => missing.push(format!("{} ({})", c.reference, c.value)),
        }
    }
    if !missing.is_empty() {
        let n = missing.len();
        let what = if n == 1 { "symbol" } else { "symbols" };
        return Err(KicadError::new(
            "E1491",
            format!("{n} {what} without a model: {}", missing.join(", ")),
        ));
    }
    let title = root.file_name().unwrap_or_default().to_string_lossy();
    let mut netlist = format!("* {title}, imported by lohuwika import kicad\n");
    for part in [
        includes,
        lines,
        models,
        directives(&l.sheets, &mut warnings),
    ] {
        for line in part {
            netlist.push_str(&line);
            netlist.push('\n');
        }
    }
    netlist.push_str(".end\n");
    let board = dir.join(format!("{stem}.kicad_pcb"));
    Ok(Imported {
        netlist,
        warnings,
        nets: connected.nets,
        files,
        board: board.is_file().then_some(board),
        board_pins: g.board_pins,
    })
}

/// No net, or KiCad's net of a single pin.
fn open(net: Option<&str>) -> bool {
    net.map_or(true, |n| n.is_empty() || n.starts_with("unconnected-"))
}

/// `warning W1490` lines, one per reference, for pads on other nets than the pins of the
/// schematic, symbols without footprint and footprints without symbol.
pub fn compare_board(imported: &Imported, footprints: &[Footprint]) -> Vec<String> {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let board: BTreeMap<&str, &Vec<(String, Option<String>)>> =
        footprints.iter().map(|(r, p)| (r.as_str(), p)).collect();
    for (reference, pins) in &imported.board_pins {
        let what = found.entry(reference.clone()).or_default();
        let Some(pads) = board.get(reference.as_str()) else {
            what.push("no footprint in the board".to_owned());
            continue;
        };
        let mut in_order: Vec<(&String, &String)> = pins.iter().collect();
        in_order.sort_by(|a, b| model::natural(a.0, b.0));
        for (pin, net) in in_order {
            let mut on: Vec<Option<&str>> = Vec::new();
            for (n, net) in pads.iter() {
                if n == pin && !on.contains(&net.as_deref()) {
                    on.push(net.as_deref());
                }
            }
            if on.is_empty() {
                what.push(format!("pin {pin} has no pad"));
            }
            for b in on {
                let same = b == Some(net.as_str()) || (open(b) && open(Some(net)));
                if !same {
                    what.push(format!(
                        "pad {pin} is on net '{}' in the board, on '{net}' in the schematic",
                        b.unwrap_or("")
                    ));
                }
            }
        }
        let mut extra: Vec<&str> = pads
            .iter()
            .filter(|(n, net)| !n.is_empty() && !pins.contains_key(n) && !open(net.as_deref()))
            .map(|(n, _)| n.as_str())
            .collect();
        extra.sort_by(|a, b| model::natural(a, b).then(a.cmp(b)));
        extra.dedup();
        for n in extra {
            what.push(format!("pad {n} has no pin"));
        }
    }
    for (reference, pads) in footprints {
        let real = !reference.is_empty()
            && !reference.starts_with('#')
            && !reference.contains('*')
            && pads.iter().any(|(n, _)| !n.is_empty());
        if real && !imported.board_pins.contains_key(reference) {
            found
                .entry(reference.clone())
                .or_default()
                .push("footprint not in the schematic".to_owned());
        }
    }
    found
        .into_iter()
        .filter(|(_, w)| !w.is_empty())
        .map(|(r, w)| {
            format!(
                "warning W1490: {r}: schematic and board differ: {}",
                w.join("; ")
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(name: &str) -> Net {
        Net {
            name: name.to_owned(),
            pins: Vec::new(),
        }
    }

    /// LoHuWiKa#348: every pad and pin once, in natural order.
    #[test]
    fn board_differences_come_once_in_natural_order() {
        let pins = ["1", "2", "10", "3"].map(|n| (n.to_owned(), format!("/{n}")));
        let imported = Imported {
            netlist: String::new(),
            warnings: Vec::new(),
            nets: Vec::new(),
            files: Vec::new(),
            board: None,
            board_pins: BTreeMap::from([("U1".to_owned(), BTreeMap::from(pins))]),
        };
        let pad = |n: &str, net: &str| (n.to_owned(), Some(net.to_owned()));
        let differ = |pads: Vec<(String, Option<String>)>| {
            compare_board(&imported, &[("U1".to_owned(), pads)])
        };
        let mut pads = vec![
            pad("1", "/1"),
            pad("2", "/x"),
            pad("2", "/x"),
            pad("3", "/3"),
        ];
        for n in ["5", "6", "12", "5"] {
            pads.push(pad(n, "/y"));
        }
        assert_eq!(
            differ(pads),
            [
                "warning W1490: U1: schematic and board differ: pad 2 is on net '/x' in the board, \
                 on '/2' in the schematic; pin 10 has no pad; pad 5 has no pin; pad 6 has no pin; \
                 pad 12 has no pin"
            ]
        );
        let good = ["1", "2", "3", "10", "2"].map(|n| pad(n, &format!("/{n}")));
        assert_eq!(differ(good.to_vec()), [""; 0]);
    }

    #[test]
    fn names_that_become_equal_get_a_warning_with_both() {
        let nets = [net("/A"), net("/a"), net("Net-(R1-Pad1)"), net("x y")];
        let mut w = Vec::new();
        assert_eq!(nodes(&nets, &mut w), ["/A", "/a_2", "Net-_R1-Pad1_", "x_y"]);
        assert_eq!(
            w,
            ["warning: nets '/A' and '/a' have the same netlist name; '/a' becomes '/a_2'"]
        );
        let mut w = Vec::new();
        assert_eq!(
            nodes(&[net("0"), net("GND"), net("gnd"), net("/gnd")], &mut w),
            ["0", "0", "0", "/gnd"]
        );
        assert_eq!(w, ["warning: nets 'gnd', 'GND' and '0' all become node 0"]);
        let mut w = Vec::new();
        assert_eq!(nodes(&[net("Gnd"), net("R")], &mut w), ["0", "R"]);
        assert_eq!(w, Vec::<String>::new());
    }

    #[test]
    fn directives_are_the_dot_lines_without_control_blocks_and_end() {
        let sheet = Sheet {
            texts: vec![
                " .tran 1m\n\n.control\nrun\n.endc\n.END\n.op".to_owned(),
                "a note\n.ac dec 1 1 2".to_owned(),
            ],
            ..Sheet::default()
        };
        let mut warnings = Vec::new();
        // A text that does not start with a dot is a note.
        assert_eq!(directives(&[sheet], &mut warnings), [".tran 1m", ".op"]);
        assert_eq!(warnings, ["warning: .control blocks are left out"]);
    }

    #[test]
    fn only_a_sim_enable_of_0_or_false_excludes() {
        let with = |v: &str| excluded(&BTreeMap::from([("Sim.Enable".to_owned(), v.to_owned())]));
        assert!(with("0") && with(" FALSE "));
        assert!(!with("1") && !with("no") && !with(""));
        assert!(!excluded(&BTreeMap::new()));
    }
}
