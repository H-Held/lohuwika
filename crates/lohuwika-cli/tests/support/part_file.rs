// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Helpers for tests of one shipped part: runs with the library of the repository, and the
//! parameters, drives and signals of the part file.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use lohuwika_libformat::diag::Diagnostics;
use lohuwika_libformat::part::check_part_file;
use lohuwika_libformat::toml::{parse, Node, Table as Toml};
use lohuwika_libformat::units::{parse_quantity, QuantityError};
use serde_json::Value;

use super::support::{cli, unique_temp_dir, Run, Scratch, Table, ROOT};

/// Run a netlist with the shipped library; paths in the messages are `t.cir` and `library`.
pub fn run(body: &str) -> Run {
    run_with(&format!("{ROOT}/library"), body)
}

/// The same with the library folder `library`.
pub fn run_with(library: &str, body: &str) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
    let mut r = cli(&["run", "--library", library, &path]);
    let shown = r.err.replace(&path, "t.cir").replace('\\', "/");
    r.err = shown.replace(&library.replace('\\', "/"), "library");
    r
}

/// Table of a run without any message.
pub fn table(body: &str) -> Table {
    table_of(&run(body), body)
}

/// Table of the run `r` of `body`, which gave no message.
#[track_caller]
pub fn table_of(r: &Run, body: &str) -> Table {
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{body}");
    Table::parse(&r.out)
}

/// A library with copies of a few shipped parts and their data files, for tests with many runs of
/// them: `run --library` reads and checks every part of a library before each run, which
/// took nine tenths of their time with the shipped library. The first run is repeated with the
/// shipped library and must give the same output.
pub struct FewParts {
    dir: PathBuf,
    compared: AtomicBool,
}

impl FewParts {
    /// `files`: part files below `library/parts`.
    pub fn new(files: &[&str]) -> Self {
        let dir = unique_temp_dir("lohuwika-few-parts");
        let parts = Path::new(ROOT).join("library/parts");
        for file in files {
            let source = parts.join(file);
            let mut diags = Diagnostics::new();
            let info = check_part_file(&source.to_string_lossy(), file, &mut diags);
            assert!(info.loaded && diags.errors() == 0, "{file}");
            let folder = Path::new(file).parent().expect("folder");
            let data = info.data_files.iter().map(|d| folder.join(d));
            for path in data.chain([PathBuf::from(file)]) {
                let to = dir.join("parts").join(&path);
                fs::create_dir_all(to.parent().expect("folder")).expect("folder");
                fs::copy(parts.join(&path), to).expect("copy");
            }
        }
        let shipped = fs::read_to_string(format!("{ROOT}/library/library.toml"));
        let shipped = shipped.expect("manifest").replace("\r\n", "\n");
        let (head, _) = shipped.split_once("\nparts = [").expect("parts");
        let list: String = files.iter().map(|f| format!("\"parts/{f}\", ")).collect();
        let manifest = format!("{head}\nparts = [{list}]\n");
        fs::write(dir.join("library.toml"), manifest).expect("manifest");
        Self {
            dir,
            compared: AtomicBool::new(false),
        }
    }

    /// The library folder.
    pub fn folder(&self) -> String {
        self.dir.to_string_lossy().into_owned()
    }

    /// As the function [`run`].
    pub fn run(&self, body: &str) -> Run {
        let r = run_with(&self.folder(), body);
        if !self.compared.swap(true, Ordering::Relaxed) {
            let shipped = run(body);
            assert_eq!((r.code, &r.err), (shipped.code, &shipped.err), "{body}");
            assert!(r.out == shipped.out, "other output: {body}");
        }
        r
    }

    /// As the function [`table`].
    pub fn table(&self, body: &str) -> Table {
        table_of(&self.run(body), body)
    }
}

impl Drop for FewParts {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// The only message of a run that stops: `t.cir:<line>:1: <text>`.
pub fn refused(body: &str, line: usize, text: &str) {
    let r = run(body);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    assert_eq!(r.err, format!("t.cir:{line}:1: {text}\n"));
}

/// `body` stops before the run, because the bounds of the limit `limit` of the part `file` (below
/// `library/parts`) are in the wrong order. The place in the message is the one in the part file.
#[track_caller]
pub fn refused_by_limit(file: &str, limit: &str, body: &str) {
    let r = run(body);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{limit}: {}", r.err);
    assert!(
        r.err.contains(&format!("library/parts/{file}:")),
        "{}",
        r.err
    );
    let id = file
        .rsplit('/')
        .next()
        .and_then(|n| n.strip_suffix(".toml"));
    let id = id.expect("part file");
    let text = format!("error[E1472]: {id}: limit '{limit}': min must not be above max\n");
    assert!(r.err.ends_with(&text), "{}", r.err);
    assert_eq!(r.err.lines().count(), 1, "{}", r.err);
}

/// Text of a `library.toml` with the only part file `part.toml`.
pub fn one_part_manifest(name: &str) -> String {
    format!(
        "format_version = \"0.2\"\n\n[library]\nname = \"{name}\"\nversion = \"0.1.0\"\n\
         description = \"Test.\"\nlicense = \"CC-BY-4.0\"\nauthors = [\"A\"]\n\
         parts = [\"part.toml\"]\n"
    )
}

/// A library with a copy of the part `file` under an id without `generic_` is refused with E0010.
pub fn refuses_a_vendor_id(file: &str) {
    let dir = unique_temp_dir("lohuwika-vendor-id");
    fs::create_dir_all(&dir).expect("folder");
    let text = fs::read_to_string(format!("{ROOT}/library/parts/{file}")).expect("part");
    let name = file.rsplit('/').next().expect("name");
    let id = name.strip_suffix(".toml").expect("part file");
    let text = text.replace(&format!("\"{id}\""), "\"servo_vendor_x\"");
    fs::write(dir.join("part.toml"), text).expect("part");
    fs::write(dir.join("library.toml"), one_part_manifest("copy")).expect("manifest");
    let r = cli(&["library-test", &dir.to_string_lossy()]);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!((r.code, r.err.as_str()), (1, ""), "{}", r.out);
    let shown = r.out.replace('\\', "/");
    let text = "part.toml:5:6: error[E0010]: invalid part id `servo_vendor_x`\n";
    assert!(shown.contains(text), "{shown}");
}

/// Last value of a column.
pub fn last(t: &Table, column: &str) -> f64 {
    *t.col(column).last().expect("row")
}

/// Values of the signal or drive `signal` of the part `X1`.
pub fn signal<'a>(t: &'a Table, signal: &str) -> &'a [f64] {
    t.col(&format!("s(x1.{signal})"))
}

/// Value of a signal of `X1` at `time`.
pub fn signal_at(t: &Table, signal: &str, time: f64) -> f64 {
    t.at(&format!("s(x1.{signal})"), time)
}

/// Last value of a signal of `X1`.
pub fn signal_last(t: &Table, signal: &str) -> f64 {
    last(t, &format!("s(x1.{signal})"))
}

/// Integral of `f(row)` over the time from the row `from` on.
pub fn integral(t: &Table, from: usize, f: impl Fn(usize) -> f64) -> f64 {
    let time = t.col("time");
    let part = |k: usize| (time[k] - time[k - 1]) * (f(k) + f(k - 1)) / 2.0;
    (from + 1..time.len()).map(part).sum()
}

/// `got` is `want` within `relative` of `want`.
#[track_caller]
pub fn close(got: f64, want: f64, relative: f64) {
    let limit = relative * want.abs();
    assert!((got - want).abs() <= limit, "{got}, not {want}");
}

/// Every value of the table is finite.
pub fn finite(t: &Table) {
    for (name, values) in &t.cols {
        assert!(!values.is_empty(), "{name}: no row");
        assert!(values.iter().all(|v| v.is_finite()), "{name}: not finite");
    }
}

/// Parameter or drive of a part file.
pub struct Quantity {
    pub name: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub default: Option<f64>,
    pub feature: Option<String>,
}

/// Tables of a part file.
pub struct PartFile {
    /// Part files that the runs need: this one first.
    files: Vec<String>,
    root: Toml,
}

fn text(t: &Toml, key: &str) -> Option<String> {
    t.get(key).and_then(Node::as_str).map(str::to_owned)
}

fn number(t: &Toml, key: &str) -> Option<f64> {
    let node = t.get(key)?;
    node.as_f64().or_else(|| {
        let q = parse_quantity(node.as_str()?);
        (q.kind() == QuantityError::None).then_some(q.q.value)
    })
}

impl PartFile {
    /// Part file below `library/parts`.
    pub fn read(name: &str) -> Self {
        let path = Path::new(ROOT).join("library/parts").join(name);
        let content = fs::read_to_string(path).expect("part file");
        Self {
            files: vec![name.to_owned()],
            root: parse(&content).expect("TOML"),
        }
    }

    /// The runs also need the part file `other`.
    pub fn and(mut self, other: &str) -> Self {
        self.files.push(other.to_owned());
        self
    }

    fn tables(&self, root: Option<&Toml>, key: &str) -> Vec<Quantity> {
        let entries = root.and_then(|r| r.get(key)).and_then(Node::as_array);
        let entries = entries.unwrap_or(&[]).iter().filter_map(Node::as_table);
        entries
            .map(|t| Quantity {
                name: text(t, "name").expect("name"),
                min: number(t, "min"),
                max: number(t, "max"),
                default: number(t, "default"),
                feature: text(t, "feature"),
            })
            .collect()
    }

    pub fn parameters(&self) -> Vec<Quantity> {
        self.tables(Some(&self.root), "parameters")
    }

    pub fn drives(&self) -> Vec<Quantity> {
        self.tables(Some(&self.root), "drives")
    }

    /// Names of the signals and drives: the columns `s(<instance>.<name>)`.
    pub fn columns(&self) -> Vec<String> {
        let model = self.root.get("model").and_then(Node::as_table);
        let signals = self.tables(model, "signals");
        let all = signals.into_iter().chain(self.drives());
        all.map(|q| q.name).collect()
    }

    /// Run `body(<parameter setting with the switch of its feature>, <.stim line>)` with every
    /// parameter and every drive at its `min` and at its `max`. `check` holds for the table of each
    /// run. Returns the number of runs.
    pub fn checked_at_every_limit(
        &self,
        body: impl Fn(&str, &str) -> String,
        check: impl Fn(&Case, &Table) -> Result<(), String>,
    ) -> usize {
        let mut runs = 0;
        let files: Vec<&str> = self.files.iter().map(String::as_str).collect();
        let library = FewParts::new(&files);
        let mut run = |set: &str, stim: &str| {
            let text = body(set, stim);
            let t = library.table(&text);
            finite(&t);
            if let Err(e) = check(&self.case(&text), &t) {
                panic!("{e}\n{text}");
            }
            runs += 1;
        };
        for p in self.parameters() {
            let feature = p.feature.map(|f| format!(" +{f}")).unwrap_or_default();
            for v in [p.min, p.max].into_iter().flatten() {
                run(&format!("{}={v:e}{feature}", p.name), "");
            }
        }
        for d in self.drives() {
            for v in [d.min, d.max].into_iter().flatten() {
                run("", &format!(".stim X1 {} constant {v:e}", d.name));
            }
        }
        runs
    }

    /// The parameters of `X1` in the netlist `body`.
    pub fn case(&self, body: &str) -> Case {
        let line = body.lines().find(|l| l.starts_with("X1 ")).expect("X1");
        let mut values = BTreeMap::new();
        for p in self.parameters() {
            values.extend(p.default.map(|v| (p.name, v)));
        }
        for (name, v) in line.split(' ').filter_map(|w| w.split_once('=')) {
            values.extend(spice_number(v).map(|v| (name.to_owned(), v)));
        }
        let on = line.split(' ').filter_map(|w| w.strip_prefix('+'));
        Case {
            values,
            features: on.map(str::to_owned).collect(),
        }
    }
}

/// Number of a netlist: `1.5`, `1e-3`, `0.92m`, `100k`, `1meg`.
fn spice_number(text: &str) -> Option<f64> {
    let units = [("meg", 1e6), ("k", 1e3), ("m", 1e-3), ("u", 1e-6)];
    let scaled =
        |(unit, by): &(&str, f64)| Some(text.strip_suffix(unit)?.parse::<f64>().ok()? * by);
    text.parse().ok().or_else(|| units.iter().find_map(scaled))
}

/// Parameters and features of the part `X1` in one netlist.
pub struct Case {
    values: BTreeMap<String, f64>,
    features: Vec<String>,
}

impl Case {
    /// Value of a parameter: from the netlist, else its default.
    pub fn value(&self, name: &str) -> f64 {
        *self.values.get(name).unwrap_or_else(|| panic!("no {name}"))
    }

    /// The same, 0 when `feature` is off.
    pub fn value_if(&self, feature: &str, name: &str) -> f64 {
        if self.has(feature) {
            self.value(name)
        } else {
            0.0
        }
    }

    /// The part has the parameter `name`.
    pub fn knows(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    /// Switched on in the netlist.
    pub fn has(&self, feature: &str) -> bool {
        self.features.iter().any(|f| f == feature)
    }
}

/// Results of the reference script in `tests/data/<name>/reference.json`.
pub fn reference(name: &str) -> Value {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
    let path = Path::new(dir).join(name).join("reference.json");
    let content = fs::read_to_string(path).expect("reference.json");
    serde_json::from_str(&content).expect("JSON")
}

/// Number at the JSON pointer `at`.
pub fn value(v: &Value, at: &str) -> f64 {
    let found = v.pointer(at).and_then(Value::as_f64);
    found.unwrap_or_else(|| panic!("no number {at}"))
}
