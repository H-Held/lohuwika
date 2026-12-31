// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tools `create_part` and `get_part_template` (LoHuWiKa#114): a new part as library file, KiCad
//! symbol and KiCad footprint in the library of the project (`--library`).
//!
//! Everything is built in a private temporary folder and checked there: the part with the checks
//! of `lohuwika-libcheck`, the pins against the pads, symbol and footprint with `kicad-cli`. Only
//! then the files go into the library. An error leaves the library as it was. Spec:
//! `docs/api/mcp.md`, "Tools of LoHuWiKa#114".

pub mod package;
mod symbol;
mod template;
mod text;

use crate::checks::{self, CheckConfig, TempDir};
use crate::error::McpError;
use crate::kicad::KicadClient;
use crate::kicad_cli::svg_args;
use crate::lock;
use crate::server::Context;
use crate::tools::{param as p, Kind, Level, Tool};
use lohuwika_libformat::diag::{render_report_text, Diagnostics, Severity};
use lohuwika_libformat::library::{glob_files, LibrarySet};
use lohuwika_libformat::part::{check_part_file, check_part_set, PartInfo};
use lohuwika_libformat::toml;
use package::{Package, Pad, Shape};
use serde_json::{json, Map, Value};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use symbol::{Pin, PIN_TYPES};

type Object = Map<String, Value>;
type R<T> = Result<T, McpError>;

/// Most characters of a text in `source`.
const MAX_SOURCE: usize = 300;
const MAX_PINS: usize = 2000;
const MANIFEST: &str = "library.toml";
/// Symbol library and footprint folder below the library.
const SYMBOLS: &str = "kicad/lohuwika.kicad_sym";
const FOOTPRINTS: &str = "kicad/lohuwika.pretty";
/// Tables of the part file that `data` may hold, in the order of the file.
const DATA: [&str; 11] = [
    "ratings",
    "limits",
    "parameters",
    "drives",
    "features",
    "power",
    "peaks",
    "inductor",
    "fuse",
    "registers",
    "tests",
];

/// Settings of the tools.
#[derive(Clone)]
pub struct PartConfig {
    /// `--library`: folder of the library of the project.
    pub library: Option<PathBuf>,
    /// How to run `kicad-cli`.
    pub checks: CheckConfig,
}

/// The tools `create_part` and `get_part_template`.
#[must_use]
pub fn tools(cfg: &PartConfig) -> Vec<Tool> {
    let cfg = cfg.clone();
    // One part at a time: the symbol library is read, extended and written.
    let busy = Arc::new(Mutex::new(()));
    vec![
        Tool {
            name: "get_part_template",
            description: "Skeleton of the arguments of create_part for a category, with the \
                          pins, parameters and model that such a part usually has. An empty \
                          text is a value to fill in.",
            level: Level::Read,
            needs: &[],
            params: vec![p(
                "category",
                Kind::Str,
                true,
                "Kind of the part, for example opamp.",
            )],
            handler: Arc::new(|_, args| {
                template::template(str_arg(args, "category")).map_err(McpError::invalid_params)
            }),
        },
        Tool {
            name: "create_part",
            description: "Create a part in the library of the project: LoHuWiKa part file, \
                          KiCad symbol and KiCad footprint. Everything is checked first; after \
                          an error nothing is written. Existing files are never overwritten. \
                          Start with get_part_template. Write only facts with their source, \
                          never text or figures of a datasheet.",
            level: Level::Edit,
            needs: &[],
            params: vec![
                p(
                    "id",
                    Kind::Str,
                    true,
                    "generic_<name>, never a real part number.",
                ),
                p("name", Kind::Str, true, "Short readable name."),
                p("category", Kind::Str, true, "Path such as analog/opamp."),
                p(
                    "description",
                    Kind::Str,
                    true,
                    "What the model covers and what it leaves out.",
                ),
                p(
                    "compatible",
                    Kind::StrList,
                    false,
                    "Real part numbers that this part stands for.",
                ),
                p(
                    "source",
                    Kind::TextOrObject,
                    true,
                    "Where the values come from: [part.source] of the library format, with kind, \
                     title, vendor, revision, section. A text is the title of an estimate. At \
                     most 300 characters per text: cite, do not copy.",
                ),
                p(
                    "pins",
                    Kind::Objects,
                    true,
                    "Pins in the order of the model: number (pad, or a list of pads), name, type \
                     (power, ground, input, output, bidirectional, analog, no_connect), and the \
                     other keys of [[pins]], for example driver or abs_max_voltage. Every pad of \
                     the footprint needs a pin.",
                ),
                p(
                    "package",
                    Kind::Str,
                    false,
                    "Name such as SOIC-8_3.9x4.9mm_P1.27mm, QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm, \
                     SOT-23-5 or 0603_1608Metric. With pads: the name of the new footprint.",
                ),
                p(
                    "pads",
                    Kind::Objects,
                    false,
                    "Pads of a package without a known name: number, x_mm, y_mm (right and down \
                     from the middle, seen from above), width_mm, height_mm, shape (rect, \
                     roundrect, circle, oval), drill_mm for a hole.",
                ),
                p(
                    "model",
                    Kind::Object,
                    true,
                    "[model] of the library format (library/SPEC.md, section 9).",
                ),
                p(
                    "data",
                    Kind::Object,
                    false,
                    "More tables of the library format: ratings, limits, parameters, drives, \
                     features, power, peaks, inductor, fuse, registers, tests. No data files.",
                ),
                p(
                    "power_states",
                    Kind::Objects,
                    false,
                    "[[power_states]] of the library format; needs data.power.",
                ),
                p(
                    "reference_layout",
                    Kind::Object,
                    false,
                    "[reference_layout] of the library format: source and roles.",
                ),
                p(
                    "quality",
                    Kind::Str,
                    false,
                    "draft (default), datasheet or measured.",
                ),
                p("author", Kind::Str, false, "Who made the part."),
                p(
                    "license",
                    Kind::Str,
                    false,
                    "CC-BY-4.0 (default) or CC0-1.0.",
                ),
            ],
            handler: Arc::new(move |ctx: &Context, args| {
                let _one = lock(&busy);
                create(&cfg, &ctx.kicad, args)
            }),
        },
    ]
}

fn str_arg<'a>(args: &'a Object, name: &str) -> &'a str {
    args.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn objects<'a>(args: &'a Object, name: &str) -> impl Iterator<Item = &'a Object> {
    let list = args.get(name).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_object)
}

/// Refusal with the code `code`.
fn refused(code: &str, text: &str) -> McpError {
    McpError::part_refused(format!("error {code}: {text}"))
}

fn exists(id: &str, file: &str) -> McpError {
    refused("E1430", &format!("part '{id}' already exists in {file}"))
}

fn no_pad(number: &str, place: &str) -> McpError {
    refused(
        "E1432",
        &format!("pin '{number}' in {place} but not in footprint"),
    )
}

fn invalid(text: impl Into<String>) -> McpError {
    McpError::invalid_params(text)
}

fn check_id(id: &str) -> R<()> {
    let Some(rest) = id.strip_prefix("generic_") else {
        return Err(refused("E1431", "part id must start with 'generic_'"));
    };
    let fits = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_';
    if rest.is_empty() || rest.len() > 100 || !rest.bytes().all(fits) {
        let text = "part id must be 'generic_' and 1 to 100 of a-z, 0-9 and _";
        return Err(refused("E1431", text));
    }
    Ok(())
}

/// No text below `value` is longer than a citation.
fn check_source(value: Option<&Value>) -> R<()> {
    let ok = match value {
        Some(Value::String(s)) => s.chars().count() <= MAX_SOURCE,
        Some(Value::Array(a)) => return a.iter().try_for_each(|v| check_source(Some(v))),
        Some(Value::Object(o)) => return o.values().try_for_each(|v| check_source(Some(v))),
        _ => true,
    };
    if ok {
        return Ok(());
    }
    let text = format!("source text over {MAX_SOURCE} characters; cite, do not copy");
    Err(refused("E1434", &text))
}

/// The part file would read another file: refused, the folder of the check has none.
fn check_no_files(value: &Value) -> R<()> {
    match value {
        Value::Object(o) if o.contains_key("file") => Err(invalid(
            "a data file ('file') cannot be stored with create_part",
        )),
        Value::Object(o) => o.values().try_for_each(check_no_files),
        Value::Array(a) => a.iter().try_for_each(check_no_files),
        _ => Ok(()),
    }
}

/// Number of a pin or pad: a text or an integer.
fn number(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(s) => s.clone(),
        Value::Number(n) if n.is_u64() => n.to_string(),
        _ => return None,
    };
    let fits = |c: char| c.is_ascii_graphic() && c != '"' && c != '\\';
    (!text.is_empty() && text.len() <= 20 && text.chars().all(fits)).then_some(text)
}

/// The pins, and the `[[pins]]` tables of the part file.
fn read_pins(args: &Object) -> R<(Vec<Pin>, Vec<Object>)> {
    let (mut pins, mut tables) = (Vec::new(), Vec::new());
    let mut seen: Vec<String> = Vec::new();
    for (k, given) in objects(args, "pins").enumerate() {
        let at = format!("pin {} of 'pins'", k + 1);
        let numbers: Option<Vec<String>> = match given.get("number") {
            Some(Value::Array(a)) if !a.is_empty() => a.iter().map(number).collect(),
            Some(v) => number(v).map(|n| vec![n]),
            None => None,
        };
        let numbers = numbers.ok_or_else(|| {
            invalid(format!(
                "{at} needs number: 1 to 20 characters, or a list of them"
            ))
        })?;
        if seen.len() + numbers.len() > MAX_PINS {
            return Err(invalid(format!("more than {MAX_PINS} pins")));
        }
        for n in &numbers {
            if seen.contains(n) {
                return Err(invalid(format!("pin number '{n}' is given twice")));
            }
            seen.push(n.clone());
        }
        let kind = PIN_TYPES
            .into_iter()
            .find(|t| *t == str_arg(given, "type"))
            .ok_or_else(|| invalid(format!("{at} needs type: one of {}", PIN_TYPES.join(", "))))?;
        let mut name = str_arg(given, "name").to_owned();
        if name.is_empty() {
            if kind != "no_connect" {
                return Err(invalid(format!("{at} needs name")));
            }
            name = "NC".to_owned();
        }
        if kind != "no_connect" {
            let mut table = given.clone();
            table.remove("number");
            table.remove("type");
            table.insert("role".to_owned(), kind.into());
            tables.push(table);
        }
        pins.push(Pin {
            name,
            numbers,
            kind,
            driver: given
                .get("driver")
                .and_then(Value::as_str)
                .map(str::to_owned),
        });
    }
    Ok((pins, tables))
}

fn read_pads(args: &Object) -> R<Vec<Pad>> {
    let known = [
        "number",
        "x_mm",
        "y_mm",
        "width_mm",
        "height_mm",
        "shape",
        "drill_mm",
    ];
    let mut pads = Vec::new();
    for (k, given) in objects(args, "pads").enumerate() {
        let at = format!("pad {} of 'pads'", k + 1);
        if let Some(key) = given.keys().find(|k| !known.contains(&k.as_str())) {
            return Err(invalid(format!("{at} has unknown key '{key}'")));
        }
        let size = |key: &str, least: f64, most: f64| {
            given
                .get(key)
                .and_then(Value::as_f64)
                .filter(|v| (least..=most).contains(v))
                .ok_or_else(|| invalid(format!("{at} needs {key}: {least} to {most}")))
        };
        let shape = match given.get("shape") {
            None => Some(Shape::RoundRect),
            Some(s) => s.as_str().and_then(Shape::parse),
        };
        let pad = Pad {
            number: given
                .get("number")
                .and_then(number)
                .ok_or_else(|| invalid(format!("{at} needs number: 1 to 20 characters")))?,
            x: size("x_mm", -500.0, 500.0)?,
            y: size("y_mm", -500.0, 500.0)?,
            w: size("width_mm", 0.05, 100.0)?,
            h: size("height_mm", 0.05, 100.0)?,
            shape: shape.ok_or_else(|| {
                invalid(format!(
                    "{at}: shape must be rect, roundrect, circle or oval"
                ))
            })?,
            drill: match given.get("drill_mm") {
                None => None,
                Some(_) => Some(size("drill_mm", 0.05, 100.0)?),
            },
            windows: false,
        };
        if pad.shape == Shape::Circle && pad.w != pad.h {
            return Err(invalid(format!(
                "{at}: a circle needs width_mm equal to height_mm"
            )));
        }
        if pad.drill.is_some_and(|d| !package::drill_fits(&pad, d)) {
            return Err(invalid(format!("{at}: the drill is larger than the pad")));
        }
        pads.push(pad);
    }
    if pads.len() > MAX_PINS {
        return Err(invalid(format!("more than {MAX_PINS} pads")));
    }
    Ok(pads)
}

/// Name and pads of the footprint; `true`: the name is of a known package.
fn read_package(args: &Object, id: &str) -> R<(String, Package, bool)> {
    let name = str_arg(args, "package");
    let pads = read_pads(args)?;
    if pads.is_empty() {
        if name.is_empty() {
            return Err(invalid("missing argument 'package' or 'pads'"));
        }
        let p = package::named(name).ok_or_else(|| {
            refused(
                "E1433",
                &format!("unknown package '{name}'; give a pad list"),
            )
        })?;
        return Ok((name.to_owned(), p, true));
    }
    let name = if name.is_empty() { id } else { name };
    let fits = |c: char| c.is_ascii_alphanumeric() || "_-.".contains(c);
    if name.len() > 100 && name != id || name.starts_with('.') || !name.chars().all(fits) {
        return Err(invalid(
            "the name of a footprint has 1 to 100 of A-Z, a-z, 0-9, _, - and .",
        ));
    }
    Ok((name.to_owned(), Package { pads, body: None }, false))
}

/// `source` as a table: a text is the title of an estimate.
fn source_table(args: &Object) -> Object {
    match args.get("source") {
        Some(Value::Object(o)) => o.clone(),
        Some(v) => Map::from_iter([
            ("kind".to_owned(), Value::from("estimate")),
            ("title".to_owned(), v.clone()),
        ]),
        None => Object::new(),
    }
}

/// The part file.
fn part_text(args: &Object, pins: &[Object]) -> R<String> {
    let empty = Object::new();
    let data = args
        .get("data")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    if let Some(k) = data.keys().find(|k| !DATA.contains(&k.as_str())) {
        let known = DATA.join(", ");
        return Err(invalid(format!(
            "unknown table '{k}' in 'data'; tables: {known}"
        )));
    }
    let or = |name: &str, default: &str| match str_arg(args, name) {
        "" => default.to_owned(),
        s => s.to_owned(),
    };
    let license = or("license", "CC-BY-4.0");
    if !license.bytes().all(|c| c.is_ascii_graphic()) {
        return Err(invalid("license must be an SPDX identifier"));
    }
    let mut part = Object::new();
    for key in ["id", "name", "category", "description"] {
        part.insert(key.to_owned(), str_arg(args, key).into());
    }
    if let Some(list) = args.get("compatible") {
        part.insert("compatible".to_owned(), list.clone());
    }
    part.insert("version".to_owned(), "0.1.0".into());
    part.insert(
        "author".to_owned(),
        or("author", "lohuwika-mcp create_part").into(),
    );
    part.insert("license".to_owned(), license.clone().into());
    part.insert("quality".to_owned(), or("quality", "draft").into());

    let mut out = format!("# SPDX-License-Identifier: {license}\nformat_version = \"0.2\"\n");
    let null = || invalid("null is not a value of the library format");
    let mut add = |path: &str, value: &Value| -> R<()> {
        match value {
            Value::Object(t) => text::table(&mut out, path, false, t).ok_or_else(null),
            Value::Array(list) => list.iter().try_for_each(|v| {
                let t = v
                    .as_object()
                    .ok_or_else(|| invalid(format!("'{path}' must be a list of objects")))?;
                text::table(&mut out, path, true, t).ok_or_else(null)
            }),
            _ => Err(invalid(format!(
                "'{path}' must be an object or a list of objects"
            ))),
        }
    };
    add("part", &Value::Object(part))?;
    add("part.source", &Value::Object(source_table(args)))?;
    for pin in pins {
        add("pins", &json!([pin]))?;
    }
    if let Some(layout) = args.get("reference_layout").and_then(Value::as_object) {
        // Its own header: a table on one line cannot be followed by `roles`.
        let mut rest = layout.clone();
        if let Some(source) = rest.remove("source") {
            add("reference_layout.source", &source)?;
        }
        if let Some(roles) = rest.remove("roles") {
            add("reference_layout.roles", &roles)?;
        }
        if let Some(k) = rest.keys().next() {
            return Err(invalid(format!("unknown key '{k}' in 'reference_layout'")));
        }
    }
    for key in DATA {
        // The tests come last, after the model.
        if let Some(v) = data.get(key).filter(|_| key != "tests") {
            add(key, v)?;
        }
    }
    if let Some(v) = args.get("power_states") {
        add("power_states", v)?;
    }
    add("model", args.get("model").unwrap_or(&Value::Null))?;
    if let Some(v) = data.get("tests") {
        add("tests", v)?;
    }
    Ok(out)
}

/// `<title>, <revision>, <section>` of the reference layout.
fn layout_source(args: &Object) -> Option<String> {
    let source = args.get("reference_layout")?.get("source")?.as_object()?;
    let texts = ["title", "revision", "section"].map(|k| str_arg(source, k));
    Some(texts.join(", "))
}

/// Every pin of the symbol has a pad and the other way round.
fn check_pads(pins: &[Pin], pads: &[String], args: &Object) -> R<()> {
    let numbers = || pins.iter().flat_map(|p| &p.numbers);
    if let Some(n) = numbers().find(|n| !pads.contains(n)) {
        return Err(no_pad(n, "symbol"));
    }
    if let Some(n) = pads.iter().find(|n| !numbers().any(|m| m == *n)) {
        let text = format!("pin '{n}' in footprint but not in symbol");
        return Err(refused("E1432", &text));
    }
    let layout = args.get("reference_layout").and_then(Value::as_object);
    for role in layout.into_iter().flat_map(|l| objects(l, "roles")) {
        let pin = str_arg(role, "pin");
        if !pin.is_empty() && !pads.iter().any(|p| p == pin) {
            return Err(no_pad(pin, "reference_layout"));
        }
    }
    Ok(())
}

/// The library before the part comes in.
struct Library {
    dir: PathBuf,
    /// Its parts; none without a manifest.
    parts: Vec<PartInfo>,
    has_manifest: bool,
    symbols: Option<String>,
}

fn failed(what: &str, path: &str, e: &std::io::Error) -> McpError {
    McpError::check_failed(format!("cannot {what} {path}: {e}"))
}

/// Text of `<dir>/<file>`; `None`: there is no such file.
fn read(dir: &Path, file: &str) -> R<Option<String>> {
    match std::fs::read_to_string(dir.join(file)) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(failed("read", file, &e)),
    }
}

impl Library {
    fn open(dir: &Path) -> R<Self> {
        if !dir.is_dir() {
            let text = format!("library folder {} does not exist", dir.display());
            return Err(McpError::check_failed(text));
        }
        let mut parts = Vec::new();
        let has_manifest = dir.join(MANIFEST).is_file();
        if has_manifest {
            let mut found = Diagnostics::new();
            let mut set = LibrarySet::new();
            set.load(&mut found, &dir.join(MANIFEST).to_string_lossy(), MANIFEST);
            if let Some(d) = found
                .items()
                .iter()
                .find(|d| d.severity == Severity::Error && d.loc.file == MANIFEST)
            {
                let text = format!("cannot use {MANIFEST}: {}: {}", d.code, d.message);
                return Err(McpError::check_failed(text));
            }
            parts = set.libs.into_iter().flat_map(|l| l.parts).collect();
        }
        Ok(Self {
            dir: dir.to_owned(),
            parts,
            has_manifest,
            symbols: read(dir, SYMBOLS)?,
        })
    }

    /// The part `id` is new.
    fn check_new(&self, id: &str, file: &str) -> R<()> {
        if let Some(p) = self.parts.iter().find(|p| p.id == id) {
            return Err(exists(id, &p.display));
        }
        if std::fs::symlink_metadata(self.dir.join(file)).is_ok() {
            return Err(exists(id, file));
        }
        let symbols = self
            .symbols
            .as_deref()
            .map_or(Ok(Vec::new()), symbol::names);
        let symbols =
            symbols.map_err(|e| McpError::check_failed(format!("cannot use {SYMBOLS}: {e}")))?;
        if symbols.iter().any(|s| s == id) {
            return Err(exists(id, SYMBOLS));
        }
        Ok(())
    }

    /// The manifest takes in the part `file`, which is there below `stage`.
    fn check_listed(&self, stage: &Path, file: &str) -> R<()> {
        let Some(text) = read(&self.dir, MANIFEST)? else {
            return Ok(());
        };
        let doc = toml::parse(&text).ok();
        let library = doc.as_ref().and_then(|d| d.get("library")?.as_table());
        let listed = |key: &str| {
            let patterns = library.and_then(|l| l.get(key)?.as_array()).unwrap_or(&[]);
            patterns.iter().filter_map(|p| p.as_str()).any(|p| {
                let p = p.strip_prefix("./").unwrap_or(p);
                glob_files(&stage.to_string_lossy(), p)
                    .iter()
                    .any(|f| f == file)
            })
        };
        if listed("parts") && !listed("exclude") {
            return Ok(());
        }
        Err(McpError::check_failed(format!(
            "{MANIFEST} does not list {file}; add \"parts/*.toml\" to 'parts'"
        )))
    }
}

/// The checks of `lohuwika-libcheck` on the part file; its report.
fn libcheck(path: &Path, file: &str, library: &Library) -> R<String> {
    let mut found = Diagnostics::new();
    let part = check_part_file(&path.to_string_lossy(), file, &mut found);
    // Parts that this one uses. Errors among the others are not its errors.
    let mut others = Diagnostics::new();
    let mut all: Vec<&PartInfo> = vec![&part];
    all.extend(&library.parts);
    check_part_set(&all, &mut others, false, true);
    for d in others.items().iter().filter(|d| d.loc.file == file) {
        found.report(
            &d.code,
            d.loc.clone(),
            d.message.clone(),
            d.hint.clone(),
            d.len,
        );
    }
    found.finalize();
    let report = render_report_text(&found, 1);
    if found.errors() > 0 {
        return Err(McpError::part_refused(format!(
            "the part file has errors, nothing was written\n{}",
            report.trim_end()
        )));
    }
    Ok(report)
}

fn write(dir: &Path, file: &str, text: &str) -> R<()> {
    let path = dir.join(file);
    let parent = path.parent().unwrap_or(dir);
    std::fs::create_dir_all(parent)
        .and_then(|()| crate::write_new(&path, text.as_bytes()))
        .map_err(|e| failed("write", file, &e))
}

/// Pads of the footprint `text`.
fn pads_of(text: &str) -> Option<Vec<String>> {
    let doc = lohuwika_sexpr::parse(text).ok()?;
    if doc.head() != Some("footprint") {
        return None;
    }
    let pads = doc.children("pad").filter_map(|p| p.str_arg(0));
    Some(pads.filter(|n| !n.is_empty()).map(str::to_owned).collect())
}

/// KiCad loads the symbol `id` and the footprints below `stage`.
fn check_with_kicad(cfg: &CheckConfig, kicad: &KicadClient, stage: &Path, id: &str) -> R<()> {
    let cli = checks::find_cli(cfg, kicad)?;
    let out = stage.join("svg");
    std::fs::create_dir_all(&out).map_err(|e| failed("write", "svg", &e))?;
    let (symbols, footprints) = (stage.join(SYMBOLS), stage.join(FOOTPRINTS));
    let export = |kind, more: &[&OsStr], library: &Path| {
        let args = svg_args(kind, more, &out, library);
        checks::run_checked(cfg, "the check of the part", &cli, &args, stage, &[0])
    };
    export("sym", &["--symbol".as_ref(), id.as_ref()], &symbols)?;
    export("fp", &[], &footprints)
}

fn create(cfg: &PartConfig, kicad: &KicadClient, args: &Object) -> R<Value> {
    let id = str_arg(args, "id");
    check_id(id)?;
    check_source(args.get("source"))?;
    check_source(args.get("reference_layout").and_then(|l| l.get("source")))?;
    let curve = args.get("data").and_then(|d| d.get("fuse")?.get("curve"));
    for point in curve.and_then(Value::as_array).into_iter().flatten() {
        check_source(point.get("source"))?;
    }
    for key in ["data", "model"] {
        args.get(key).map_or(Ok(()), check_no_files)?;
    }
    let (pins, pin_tables) = read_pins(args)?;
    let (footprint, package, known) = read_package(args, id)?;
    let part = part_text(args, &pin_tables)?;

    let dir = cfg.library.as_deref().ok_or_else(|| {
        McpError::check_failed("no library of the project; start with --library <dir>")
    })?;
    let library = Library::open(dir)?;
    let part_file = format!("parts/{id}.toml");
    library.check_new(id, &part_file)?;
    let footprint_file = format!("{FOOTPRINTS}/{footprint}.kicad_mod");
    // Another part may have the same known package: its footprint is used as it is.
    let old = read(dir, &footprint_file)?;
    if old.is_some() && !known {
        let text = format!("footprint '{footprint}' already exists in {footprint_file}");
        return Err(refused("E1430", &text));
    }
    let reused = old.is_some();
    let footprint_text = old.unwrap_or_else(|| {
        let origin = if known {
            "IPC-7351 level B"
        } else {
            "pads as given to create_part"
        };
        package::footprint(&footprint, &format!("{footprint}, {origin}"), &package)
    });
    let pads = pads_of(&footprint_text).ok_or_else(|| {
        McpError::check_failed(format!("cannot use {footprint_file}: no footprint"))
    })?;
    check_pads(&pins, &pads, args)?;
    let symbol = symbol::symbol(
        id,
        str_arg(args, "name"),
        &format!("lohuwika:{footprint}"),
        &pins,
    );
    let symbols = symbol::library(library.symbols.as_deref(), &symbol)
        .map_err(|e| McpError::check_failed(format!("cannot use {SYMBOLS}: {e}")))?;

    let stage = TempDir::create(&cfg.checks.temp_root, "part").map_err(McpError::check_failed)?;
    let stage = &stage.0;
    write(stage, &part_file, &part)?;
    library.check_listed(stage, &part_file)?;
    let report = libcheck(&stage.join(&part_file), &part_file, &library)?;
    write(stage, SYMBOLS, &symbols)?;
    write(stage, &footprint_file, &footprint_text)?;
    check_with_kicad(&cfg.checks, kicad, stage, id)?;

    let mut new = vec![(part_file.as_str(), part.as_str())];
    if !reused {
        new.push((&footprint_file, &footprint_text));
    }
    if !library.has_manifest {
        new.push((MANIFEST, NEW_MANIFEST));
    }
    store(&library, &new, &symbols)?;

    let mut files = vec![part_file.as_str(), SYMBOLS];
    let mut messages = Vec::new();
    if reused {
        messages.push(format!(
            "footprint {footprint_file} was there and is used as it is"
        ));
    } else {
        files.push(&footprint_file);
    }
    if !library.has_manifest {
        messages.push(format!("new library: {MANIFEST} written"));
    }
    if let Some(source) = layout_source(args) {
        messages.push(format!("reference layout stored ({source})"));
    }
    let summary = |l: &&str| l.starts_with("checked ");
    // The pads in the order of the model, for `[kicad.parts]` of the project file.
    let order: Vec<&str> = pins
        .iter()
        .filter(|p| p.kind != "no_connect")
        .map(|p| p.numbers[0].as_str())
        .collect();
    Ok(json!({
        "id": id,
        "library": dir.to_string_lossy(),
        "files": files,
        "libcheck": report.lines().find(summary).unwrap_or_default(),
        "report": report,
        "messages": messages,
        "kicad_parts": {"part": id, "pins": order},
    }))
}

const NEW_MANIFEST: &str = "\
# SPDX-License-Identifier: CC-BY-4.0
format_version = \"0.2\"

[library]
name = \"project\"
version = \"0.1.0\"
description = \"Parts of this project\"
license = \"CC-BY-4.0\"
parts = [\"parts/*.toml\"]
";

/// Write the files `new` and the symbol library. After an error the library is as before.
fn store(library: &Library, new: &[(&str, &str)], symbols: &str) -> R<()> {
    let dir = &library.dir;
    let mut written = Vec::new();
    let mut all = || -> R<()> {
        for (file, text) in new {
            write(dir, file, text)?;
            written.push(*file);
        }
        // Someone else, for example KiCad, may have saved it since.
        if read(dir, SYMBOLS)? != library.symbols {
            let text = format!("{SYMBOLS} was changed during the check; try again");
            return Err(McpError::check_failed(text));
        }
        if library.symbols.is_none() {
            return write(dir, SYMBOLS, symbols);
        }
        crate::write_replace(&dir.join(SYMBOLS), symbols.as_bytes())
            .map_err(|e| failed("write", SYMBOLS, &e))
    };
    let result = all();
    if result.is_err() {
        for file in written {
            let _ = std::fs::remove_file(dir.join(file));
        }
    }
    result
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn args(v: Value) -> Object {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn a_part_id_has_at_most_100_characters_after_the_prefix() {
        assert_eq!(check_id(&format!("generic_{}", "a".repeat(100))), Ok(()));
        let e = check_id(&format!("generic_{}", "a".repeat(101))).unwrap_err();
        assert_eq!(
            e.message,
            "error E1431: part id must be 'generic_' and 1 to 100 of a-z, 0-9 and _"
        );
    }

    #[test]
    fn the_citation_limit_counts_characters_at_every_depth() {
        // 300 characters of two bytes each are still 300 characters.
        let v = json!({"a": [{"title": "µ".repeat(300)}]});
        assert_eq!(check_source(Some(&v)), Ok(()));
        let v = json!({"a": [{"title": "µ".repeat(301)}]});
        let e = check_source(Some(&v)).unwrap_err();
        assert_eq!(
            e.message,
            "error E1434: source text over 300 characters; cite, do not copy"
        );
    }

    #[test]
    fn a_data_file_is_found_inside_lists() {
        assert_eq!(check_no_files(&json!({"a": [{"files": 1}]})), Ok(()));
        let e = check_no_files(&json!({"a": [{"b": {"file": "x"}}]})).unwrap_err();
        assert_eq!(
            e.message,
            "a data file ('file') cannot be stored with create_part"
        );
    }

    #[test]
    fn a_pad_number_is_a_short_text_or_a_whole_number() {
        let twenty = "A".repeat(20);
        for (v, want) in [
            (json!(7), "7"),
            (json!("A1"), "A1"),
            (json!(twenty), &twenty),
        ] {
            assert_eq!(number(&v).as_deref(), Some(want), "{v}");
        }
        for v in [
            json!("A".repeat(21)),
            json!(""),
            json!("a b"),
            json!("a\"b"),
            json!("a\\b"),
            json!(-1),
            json!(1.5),
            json!(null),
        ] {
            assert_eq!(number(&v), None, "{v}");
        }
    }

    #[test]
    fn a_source_text_is_the_title_of_an_estimate() {
        let t = source_table(&args(json!({"source": "guess"})));
        assert_eq!(
            Value::Object(t),
            json!({"kind": "estimate", "title": "guess"})
        );
        let own = json!({"kind": "datasheet"});
        let t = source_table(&args(json!({"source": own})));
        assert_eq!(Value::Object(t), own);
        assert!(source_table(&Object::new()).is_empty());
    }

    #[test]
    fn pads_are_read_from_a_footprint_only() {
        let text = "(footprint \"f\" (pad \"1\" smd) (pad \"\" smd) (pad \"2\" smd))";
        assert_eq!(pads_of(text), Some(vec!["1".to_owned(), "2".to_owned()]));
        assert_eq!(pads_of("(kicad_pcb (pad \"1\"))"), None);
        assert_eq!(pads_of("(footprint"), None);
    }

    #[test]
    fn a_wrong_part_table_is_named() {
        let text = |extra: Value| {
            let mut a = args(json!({"id": "generic_x", "model": {"kind": "primitive"}}));
            a.extend(args(extra));
            part_text(&a, &[]).map_err(|e| e.message)
        };
        let ok = text(json!({})).unwrap();
        assert!(
            ok.starts_with("# SPDX-License-Identifier: CC-BY-4.0\n"),
            "{ok}"
        );
        for (extra, want) in [
            (
                json!({"license": "CC BY"}),
                "license must be an SPDX identifier",
            ),
            (
                json!({"model": 1}),
                "'model' must be an object or a list of objects",
            ),
            (
                json!({"model": null}),
                "'model' must be an object or a list of objects",
            ),
            (
                json!({"model": {"a": null}}),
                "null is not a value of the library format",
            ),
            (
                json!({"reference_layout": {"note": 1}}),
                "unknown key 'note' in 'reference_layout'",
            ),
        ] {
            assert_eq!(text(extra.clone()).unwrap_err(), want, "{extra}");
        }
    }
}
