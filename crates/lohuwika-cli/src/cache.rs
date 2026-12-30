// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Stored results (LoHuWiKa#166): `run --cache`, `run --reuse <file.bin>`, `cache info|clear`.
//!
//! The key is one text of everything that decides the values: logical netlist lines (includes
//! expanded, comments, spaces, title and output-only directives left out), files of the part
//! libraries and of their dependencies, every [`Settings`] field, `.tran` start, engine
//! version and a checksum of the running program. The file name holds only a hash of it; a
//! hit compares the whole text, so a hash collision gives a miss, never a wrong result.
//! Entries are binary tables (`LHWKTAB2`, docs/api/table-file.md) with the key and the
//! counters of the run.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lohuwika_core::sim::circuit::{SimResult, Table};
use lohuwika_libformat::diag::Diagnostics;
use lohuwika_libformat::library::LibrarySet;
use lohuwika_libformat::paths::lexically_normal;
use lohuwika_libformat::toml;
use lohuwika_spice::import::Simulation;
use lohuwika_spice::netlist::{read_spice_file, ReadOptions};
use serde_json::{json, Value};

use crate::pdf_report::project::{Utc, PROJECT_SUFFIX};
use crate::table_file::{self, fnv, AnyTable, Format, Output};

/// First line of every key; a new key layout gets a new number.
const KEY_FORMAT: &str = "lohuwika result key 1";
/// First line of the key in a file for the user: no folders (LoHuWiKa#270).
const FILE_KEY_FORMAT: &str = "lohuwika result key 2";
/// Between key and result text in a file.
const MARK: &str = "\n## result\n";
/// Largest cache: 2 GB, or 10 % of the free disk if that is less (R7).
const MAX_BYTES: u64 = 2_000_000_000;
/// Default of `cache_min_seconds` (R6).
const MIN_SECONDS: f64 = 1.0;
/// Reading speed assumed for a stored result, below the 450 MB/s measured for unpacking
/// (165): an entry that would load slower than its run took is not stored (R9).
const LOAD_BYTES_PER_SECOND: f64 = 300e6;
/// Directives that only choose what is written or measured: not in the key (R4).
const OUTPUT_ONLY: [&str; 10] = [
    ".meas", ".measure", ".check", ".save", ".print", ".plot", ".probe", ".width", ".title", ".fft",
];

/// `[simulation]` of the project file `<netlist stem>.lohuwika.toml`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sidecar {
    pub cache: bool,
    pub min_seconds: f64,
    /// `cache_max_megabytes`: lower limit than [`MAX_BYTES`].
    pub max_bytes: Option<u64>,
    /// `cache_dir`, relative to the project file.
    pub dir: Option<PathBuf>,
    /// `threads` (LoHuWiKa#008): `Some(None)` for `"auto"`; `None`: not given.
    pub threads: Option<Option<usize>>,
    /// `max_ram` (LoHuWiKa#194): `Some(None)` for `"auto"`; `None`: not given.
    pub max_ram: Option<Option<u64>>,
}

/// Error in the project file: usage (exit code 2: `threads`, LoHuWiKa#008 R7) or input.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SidecarError {
    Usage(String),
    Input(String),
}

impl Default for Sidecar {
    fn default() -> Self {
        Self {
            cache: false,
            min_seconds: MIN_SECONDS,
            max_bytes: None,
            dir: None,
            threads: None,
            max_ram: None,
        }
    }
}

/// Project file next to `netlist`.
pub(crate) fn sidecar_path(netlist: &str) -> PathBuf {
    let p = Path::new(netlist);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    p.with_file_name(format!("{stem}{PROJECT_SUFFIX}"))
}

/// Read `[simulation]` of the project file of `netlist`; none: defaults.
///
/// # Errors
/// The text of the error line: `<file>:<line>: error: <message>`.
pub(crate) fn read_sidecar(netlist: &str) -> Result<Sidecar, SidecarError> {
    let file = sidecar_path(netlist);
    let mut s = Sidecar::default();
    let Ok(bytes) = fs::read(&file) else {
        return Ok(s);
    };
    let name = file.display().to_string();
    let bad = |line: usize, m: &str| SidecarError::Input(format!("{name}:{line}: error: {m}"));
    let doc =
        toml::parse(&String::from_utf8_lossy(&bytes)).map_err(|e| bad(e.pos.line, &e.message))?;
    let Some(sim) = doc.entry("simulation") else {
        return Ok(s);
    };
    let line = sim.key_span.start.line;
    let table = sim
        .value
        .as_table()
        .ok_or_else(|| bad(line, "simulation must be a table"))?;
    for e in &table.entries {
        let line = e.key_span.start.line;
        match e.key.as_str() {
            "cache" => {
                s.cache = e
                    .value
                    .as_bool()
                    .ok_or_else(|| bad(line, "cache must be true or false"))?;
            }
            "cache_min_seconds" => {
                s.min_seconds = e
                    .value
                    .as_f64()
                    .filter(|v| *v >= 0.0)
                    .ok_or_else(|| bad(line, "cache_min_seconds must be a number >= 0"))?;
            }
            "cache_max_megabytes" => {
                let mb = e
                    .value
                    .as_f64()
                    .filter(|v| *v > 0.0)
                    .ok_or_else(|| bad(line, "cache_max_megabytes must be a number > 0"))?;
                s.max_bytes = Some((mb * 1e6) as u64);
            }
            "cache_dir" => {
                let d = e
                    .value
                    .as_str()
                    .ok_or_else(|| bad(line, "cache_dir must be a string"))?;
                s.dir = Some(file.parent().unwrap_or(Path::new(".")).join(d));
            }
            "threads" => {
                let n = if e.value.as_str() == Some("auto") {
                    Some(None)
                } else {
                    let whole = e.value.as_i64().filter(|&n| n >= 1);
                    whole.and_then(|n| usize::try_from(n).ok()).map(Some)
                };
                let usage = || {
                    let m = "threads needs a positive integer or 'auto'";
                    SidecarError::Usage(format!("{name}:{line}: {m}"))
                };
                s.threads = Some(n.ok_or_else(usage)?);
            }
            "max_ram" => {
                // A size text as for `--max-ram`, or a whole number of bytes.
                let m = match (e.value.as_str(), e.value.as_i64()) {
                    (Some(text), _) => crate::ram::parse(text),
                    (None, Some(n)) if n >= 1 => u64::try_from(n).ok().map(Some),
                    _ => None,
                };
                let usage = || {
                    let m = "max_ram needs a size like 512M or 8G, or auto";
                    SidecarError::Usage(format!("{name}:{line}: {m}"))
                };
                s.max_ram = Some(m.ok_or_else(usage)?);
            }
            other => return Err(bad(line, &format!("unknown key '{other}' in [simulation]"))),
        }
    }
    Ok(s)
}

/// Folder of the cache: `LOHUWIKA_CACHE_DIR`, else the user cache folder of the system.
pub(crate) fn default_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("LOHUWIKA_CACHE_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("LOCALAPPDATA").map(|d| d.join("lohuwika").join("cache"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Caches/lohuwika"))
    } else {
        var("XDG_CACHE_HOME")
            .map(|d| d.join("lohuwika"))
            .or_else(|| var("HOME").map(|h| h.join(".cache/lohuwika")))
    };
    base.unwrap_or_else(|| std::env::temp_dir().join("lohuwika-cache"))
}

/// Checksum of a program file (LoHuWiKa#227): four lanes of 64-bit words and the length, for
/// 40 MB about 7 times as fast as [`fnv`]. Read on every run: a stored checksum could be the one
/// of a replaced program. Every step can be inverted, so one changed word always changes the
/// sum; the rotation brings high bits down, which a multiplication alone never does.
fn program_sum(path: &Path) -> io::Result<u64> {
    const LANES: usize = 4;
    const PART: u64 = 1 << 18;
    let file = fs::File::open(path)?;
    let mut lanes: [u64; LANES] = std::array::from_fn(|i| fnv(&[i as u8]));
    let mut bytes = Vec::with_capacity(PART as usize);
    let mut length = 0_u64;
    loop {
        bytes.clear();
        let n = (&file).take(PART).read_to_end(&mut bytes)?;
        if n == 0 {
            break;
        }
        length += n as u64;
        bytes.resize(n.next_multiple_of(8 * LANES), 0);
        for words in bytes.chunks_exact(8 * LANES) {
            for (h, w) in lanes.iter_mut().zip(words.chunks_exact(8)) {
                let w = u64::from_le_bytes([w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7]]);
                *h = (*h ^ w).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
            }
        }
    }
    let end: Vec<u8> = lanes
        .iter()
        .chain([&length])
        .flat_map(|v| v.to_le_bytes())
        .collect();
    Ok(fnv(&end))
}

/// Version and checksum of the running program: another build is another engine.
fn engine() -> &'static str {
    static ENGINE: OnceLock<String> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let sum = std::env::current_exe()
            .and_then(|p| program_sum(&p))
            .map_or_else(|_| "unknown".to_owned(), |sum| format!("{sum:016x}"));
        format!("{} {sum}", env!("CARGO_PKG_VERSION"))
    })
}

/// Logical line without comments and with single spaces; `None` for lines without effect on
/// the values.
fn key_line(orig: &str) -> Option<String> {
    let words: Vec<&str> = orig.split_whitespace().collect();
    let first = words.first()?.to_ascii_lowercase();
    if OUTPUT_ONLY.contains(&first.as_str()) || first == ".end" {
        return None;
    }
    Some(words.join(" "))
}

/// Limit of the cache folder `dir`: `max_bytes` (at most [`MAX_BYTES`]) and a tenth of the
/// free disk space.
fn limit(dir: &Path, max_bytes: Option<u64>) -> u64 {
    let disk = free_disk(dir).map_or(u64::MAX, |f| f / 10);
    max_bytes.unwrap_or(MAX_BYTES).min(MAX_BYTES).min(disk)
}

/// Files below `dir`, sorted, with their checksum. Directory links are not followed, like the
/// part globs of the library loader: a link to a parent folder cannot loop (LoHuWiKa#188 R2).
/// Files the loader reads through such a link come from [`dependency_lines`]. The cache folder may
/// lie in the library: its entries do not count (LoHuWiKa#257).
fn library_lines(dir: &Path, out: &mut Vec<String>) {
    let Ok(read) = fs::read_dir(dir) else {
        out.push(format!("{} missing", dir.display()));
        return;
    };
    let mut paths: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for p in paths {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        if is_entry(&name) || is_unfinished(&name) {
            continue;
        }
        if p.is_dir() {
            if !p.is_symlink() {
                library_lines(&p, out);
            }
        } else if let Ok(b) = fs::read(&p) {
            out.push(format!("{} {:016x}", p.display(), fnv(&b)));
        }
    }
}

/// Files the part library loader reads for `dirs` and their dependencies: manifests, part files
/// and data files. Loader errors are left to the run.
pub(crate) fn library_files(dirs: &[String]) -> Vec<PathBuf> {
    let mut diags = Diagnostics::new();
    let mut set = LibrarySet::new();
    for d in dirs {
        let manifest = Path::new(d).join("library.toml");
        if manifest.is_file() {
            let m = manifest.to_string_lossy();
            set.load(&mut diags, &m, &m);
        }
    }
    let mut read = Vec::new();
    for lib in &set.libs {
        read.push(PathBuf::from(&lib.manifest_path));
        for part in &lib.parts {
            let file = PathBuf::from(&part.path);
            let folder = file.parent().map(Path::to_path_buf).unwrap_or_default();
            read.extend(part.data_files.iter().map(|d| folder.join(d)));
            read.push(file);
        }
    }
    read
}

/// Files the part library loader reads for `dirs` outside these folders, with their checksum:
/// manifests, part files and data files of dependencies (LoHuWiKa#188 R1). Each file once, by
/// its real path; sorted. Nothing for libraries without such files, so their key stays as
/// before (R3). Loader errors are left to the run.
fn dependency_lines(dirs: &[String], out: &mut Vec<String>) {
    let roots: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| fs::canonicalize(d).ok())
        .collect();
    let mut files: BTreeMap<PathBuf, String> = BTreeMap::new();
    for f in library_files(dirs) {
        let Ok(real) = fs::canonicalize(&f) else {
            continue;
        };
        if !roots.iter().any(|r| real.starts_with(r)) {
            let shown = lexically_normal(&f.to_string_lossy().replace('\\', "/"));
            files.entry(real).or_insert(shown);
        }
    }
    let mut lines: Vec<String> = files
        .into_iter()
        .map(|(real, shown)| match fs::read(&real) {
            Ok(b) => format!("{shown} {:016x}", fnv(&b)),
            Err(_) => format!("{shown} missing"),
        })
        .collect();
    lines.sort();
    out.extend(lines);
}

/// The key of a run in its two forms, with the same lines in the same order.
pub(crate) struct Key {
    /// For the cache, with full library paths. Also in result files before LoHuWiKa#270.
    pub text: String,
    /// For result files (`run --format bin`), which people share: no folders (LoHuWiKa#270).
    pub file: String,
}

impl Key {
    /// The line of `text` in the place of `line` in `file`: messages name the whole path.
    fn full_line(&self, line: String) -> String {
        let mut pairs = self.file.lines().zip(self.text.lines());
        match pairs.find(|(f, _)| *f == line) {
            Some((_, t)) => t.to_owned(),
            None => line,
        }
    }
}

/// Last part of a path with `/` or `\`.
fn last_part(path: &str) -> &str {
    let separator = ['/', '\\'];
    let path = path.trim_end_matches(separator);
    path.rsplit(separator).next().unwrap_or_default()
}

/// Library line `<path> <state>` without the folder: `<file name> <state> <hash of the path>`.
/// The hash keeps another folder another key, as before LoHuWiKa#270.
fn line_without_folder(line: &str) -> String {
    let (path, state) = line.rsplit_once(' ').unwrap_or((line, ""));
    format!("{} {state} {:016x}", last_part(path), fnv(path.as_bytes()))
}

/// The key of the run of `netlist` as `simulation` will do it.
pub(crate) fn key_text(netlist: &str, simulation: &Simulation, libraries: &[String]) -> Key {
    let mut lines = Vec::new();
    for d in libraries {
        library_lines(Path::new(d), &mut lines);
    }
    if !libraries.is_empty() {
        dependency_lines(libraries, &mut lines);
    }
    let mut short: Vec<String> = lines.iter().map(|l| line_without_folder(l)).collect();
    // Files of the `.stim` lines (LoHuWiKa#012), as they were read; also a file with the same
    // name that changed.
    for f in &simulation.stimulus_files {
        let line = format!("{} {:016x}", f.path, f.sum);
        short.push(format!("stimulus {}", line_without_folder(&line)));
        lines.push(format!("stimulus {line}"));
    }
    // Board and config of the coils (LoHuWiKa#178), as they were read.
    if let Some(sum) = &simulation.board_sum {
        short.push(format!("board {sum}"));
        lines.push(format!("board {sum}"));
    }
    Key {
        file: key_with(FILE_KEY_FORMAT, short, netlist, simulation),
        text: key_with(KEY_FORMAT, lines, netlist, simulation),
    }
}

/// The key with the first line `format` and the lines `library` of the library files.
fn key_with(format: &str, library: Vec<String>, netlist: &str, simulation: &Simulation) -> String {
    let mut k = vec![
        format.to_owned(),
        format!("engine {}", engine()),
        format!("start {:?}", simulation.start),
        format!("transient {}", simulation.transient),
        format!("temperature {:?}", simulation.temperature),
        "[netlist]".to_owned(),
    ];
    let deck = read_spice_file(netlist, &ReadOptions::default());
    k.extend(deck.lines.iter().filter_map(|l| key_line(&l.orig)));
    k.push("[library]".to_owned());
    k.extend(library);
    // Columns of the result, although the lines that ask for them are not in the key.
    let pins = simulation.pin_columns();
    k.extend(pins.iter().map(|p| format!("pin current {p}")));
    k.push("[settings]".to_owned());
    let mut text = k.join("\n");
    text.push('\n');
    text.push_str(&simulation.settings.key_text());
    text
}

/// First line of `new` that is not in the same place in `old` (R5).
fn first_change(old: &str, new: &str) -> String {
    let (mut a, mut b) = (old.lines(), new.lines());
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) if x == y => {}
            (_, Some(y)) => return y.to_owned(),
            (Some(x), None) => return format!("removed: {x}"),
            (None, None) => return "nothing".to_owned(),
        }
    }
}

/// A result read back: table, warnings of its run and its date.
pub(crate) struct Loaded {
    pub table: Table,
    pub warning: String,
    pub date: Utc,
}

/// Why a stored result was not used.
enum Refused {
    /// Another circuit or other settings: the first different line.
    Changed(String),
    /// No key in the file.
    NoKey,
    /// Damaged or unreadable.
    Damaged(String),
}

impl Refused {
    /// A read or check error of the file.
    fn damaged(e: io::Error) -> Self {
        Self::Damaged(e.to_string())
    }
}

/// How a stored result is read (LoHuWiKa#226).
#[derive(Debug, Clone, Default)]
pub(crate) struct Take {
    /// Only these columns of a row, time first (`--save` without measurements); `None`: all.
    pub keep: Option<Vec<usize>>,
    /// Threads that check and unpack; 0 as 1.
    pub threads: usize,
}

/// Read `path` if its key is `key`.
fn load(path: &Path, key: &str, take: &Take) -> Result<Loaded, Refused> {
    let damaged = Refused::damaged;
    let file = fs::File::open(path).map_err(damaged)?;
    let length = file.metadata().map_err(damaged)?.len();
    load_from(io::BufReader::new(file), length, key, take)
}

/// Read the table file `input` of `length` bytes if its key is `key`. The key is compared from
/// the head alone; the blocks are read and checked once, only for a fitting key (LoHuWiKa#191).
fn load_from<R: io::Read + io::Seek>(
    input: R,
    length: u64,
    key: &str,
    take: &Take,
) -> Result<Loaded, Refused> {
    let damaged = Refused::damaged;
    let table = AnyTable::open_head(input, length).map_err(damaged)?;
    let Some(extra) = table.extra() else {
        return Err(Refused::NoKey);
    };
    let Some(at) = extra.rfind(MARK) else {
        return Err(Refused::NoKey);
    };
    let (stored, meta) = (&extra[..at], &extra[at + MARK.len()..]);
    if stored != key {
        return Err(Refused::Changed(first_change(stored, key)));
    }
    let bad = || Refused::Damaged("result text".to_owned());
    let meta: Value = serde_json::from_str(meta.trim_end()).map_err(|_| bad())?;
    let AnyTable::V2(packed) = table else {
        return Err(Refused::NoKey);
    };
    if !packed.all_bits() {
        return Err(Refused::NoKey);
    }
    let strings = |k: &str| -> Option<Vec<String>> {
        meta[k]
            .as_array()?
            .iter()
            .map(|v| v.as_str().map(str::to_owned))
            .collect()
    };
    let text = |k: &str| meta[k].as_str().map(str::to_owned);
    let count = |k: &str| {
        meta["counters"][k]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
    };
    let result = (|| {
        Some(SimResult {
            nodes: strings("nodes")?,
            currents: strings("currents")?,
            samples: Vec::new(),
            switch_events: count("switch_events")?,
            accepted: count("accepted")?,
            rejected: count("rejected")?,
            newton_iterations: count("newton_iterations")?,
            matrix_reuses: count("matrix_reuses")?,
            post_switch_skipped: count("post_switch_skipped")?,
            sparse_symbolic_analyses: count("sparse_symbolic_analyses")?,
            sparse_fallbacks: count("sparse_fallbacks")?,
            plan_builds: count("plan_builds")?,
            plan_fallbacks: count("plan_fallbacks")?,
            backend: text("backend")?,
            warning: text("warning")?,
            notices: strings("notices")?,
            operating_point: meta["operating_point"].as_bool()?,
            // Entries of 166 have no `threads`; a stored run had at least one.
            threads: meta["threads"].as_u64().map_or(1, |t| t.max(1) as usize),
            // Only a co-simulation has links, and it is not stored.
            link_violations: Vec::new(),
            // Not stored either: `--shoot` runs without the cache.
            shoot: None,
            pattern: None,
            period_cache: None,
            // Not stored: `--timing` of a stored run tells the reason of the general solver only.
            interpreted: None,
        })
    })()
    .ok_or_else(bad)?;
    if result.nodes.len() + result.currents.len() != packed.columns() {
        return Err(bad());
    }
    // LoHuWiKa#012: with library parts the user sees the columns in another order.
    let order = match &meta["order"] {
        Value::Null => None,
        list => {
            let list: Option<Vec<usize>> = list.as_array().and_then(|l| {
                let index = |v: &Value| v.as_u64().and_then(|v| usize::try_from(v).ok());
                l.iter().map(index).collect()
            });
            let width = packed.columns();
            let fits = |l: &Vec<usize>| l.len() == width && l.iter().all(|&k| k < width);
            Some(list.filter(fits).ok_or_else(bad)?)
        }
    };
    let mut t = Table::default();
    t.result = result;
    t.plan = meta["plan_s"]
        .as_f64()
        .and_then(|s| Duration::try_from_secs_f64(s).ok())
        .ok_or_else(bad)?;
    // The few reasons of the general solver are texts of the engine: one leak per run.
    t.fallback = text("fallback").map(|f| &*Box::leak(f.into_boxed_str()));
    t.fast = meta["fast"].as_u64().and_then(|v| u8::try_from(v).ok());
    t.keep_columns(take.keep.clone());
    if let Some(order) = order {
        let from: Vec<usize> = match &take.keep {
            Some(keep) => keep.iter().map(|&k| order.get(k).copied()).collect(),
            None => Some(order),
        }
        .ok_or_else(bad)?;
        let mut row = Vec::with_capacity(from.len());
        packed.rows(None, take.threads, &mut |r| {
            row.clear();
            row.extend(from.iter().map(|&k| r[k]));
            t.push_kept(&row);
        })
    } else {
        packed.rows(take.keep.as_deref(), take.threads, &mut |r| t.push_kept(r))
    }
    .map_err(damaged)?;
    t.room()
        .map_err(|e| Refused::Damaged(e.message().to_owned()))?;
    Ok(Loaded {
        table: t,
        warning: text("run_warning").ok_or_else(bad)?,
        date: Utc(meta["date"].as_i64().ok_or_else(bad)?),
    })
}

/// Key plus the result text of a finished run.
///
/// `order`: for each column of a solver row its column in the file ([`order_in_file`]); `None`:
/// the file has the solver rows.
pub(crate) fn extra(
    key: &str,
    netlist: &str,
    t: &Table,
    warning: &str,
    solve: Duration,
    order: Option<&[usize]>,
) -> String {
    let r = &t.result;
    let date = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let meta = json!({
        "netlist": netlist,
        "date": date,
        "nodes": r.nodes,
        "currents": r.currents,
        "counters": {
            "switch_events": r.switch_events,
            "accepted": r.accepted,
            "rejected": r.rejected,
            "newton_iterations": r.newton_iterations,
            "matrix_reuses": r.matrix_reuses,
            "post_switch_skipped": r.post_switch_skipped,
            "sparse_symbolic_analyses": r.sparse_symbolic_analyses,
            "sparse_fallbacks": r.sparse_fallbacks,
            "plan_builds": r.plan_builds,
            "plan_fallbacks": r.plan_fallbacks,
        },
        "backend": r.backend,
        "warning": r.warning,
        "notices": r.notices,
        "operating_point": r.operating_point,
        "threads": r.threads,
        "plan_s": t.plan.as_secs_f64(),
        "solve_s": solve.as_secs_f64(),
        "fallback": t.fallback,
        "fast": t.fast,
        "run_warning": warning,
        "order": order,
    });
    format!("{key}{MARK}{meta}\n")
}

/// For each column of a solver row its column in a file of the columns the user sees: the
/// inverse of `shown` ([`lohuwika_spice::import::Simulation::shown_columns`]). `None`: the file
/// lacks a solver column, so that it cannot be taken again (LoHuWiKa#012).
pub(crate) fn order_in_file(shown: &[usize], width: usize) -> Option<Vec<usize>> {
    if shown.len() != width {
        return None;
    }
    (0..width)
        .map(|k| shown.iter().position(|&s| s == k))
        .collect()
}

/// The binary table of `run --format bin` with key and result text, so that `--reuse` can
/// take it (R2). Only a complete result: all columns, all bits, no thinning, and no rows
/// dropped before the `.tran` start `start`, because measurements use them (LoHuWiKa#187).
pub(crate) fn key_for_file(output: &Output, table: &Table, start: f64) -> bool {
    output.format == Format::Binary
        && output.digits >= 17
        && output.thin.is_none()
        && output.save.is_none()
        && output.window.is_none()
        && table.kept().is_none()
        && table.rows().next().map_or(true, |r| r[0] >= start)
}

/// Key and result text of a file for the user: no folders (LoHuWiKa#270).
pub(crate) fn extra_for_file(
    key: &Key,
    netlist: &str,
    t: &Table,
    warning: &str,
    solve: Duration,
    order: &[usize],
) -> String {
    let netlist = last_part(netlist);
    extra(&key.file, netlist, t, warning, solve, Some(order))
}

/// Lines of `run --reuse`: the result of `file`, or the error of R2.
pub(crate) fn reuse(file: &str, key: &Key, take: &Take) -> Result<Loaded, (String, String)> {
    let path = Path::new(file);
    let loaded = match load(path, &key.text, take) {
        // Not the form with folders.
        Err(Refused::Changed(line)) if line == KEY_FORMAT => {
            load(path, &key.file, take).map_err(|e| match e {
                Refused::Changed(line) => Refused::Changed(key.full_line(line)),
                other => other,
            })
        }
        other => other,
    };
    match loaded {
        Ok(l) => Ok(l),
        Err(Refused::Changed(line)) => Err((
            "E1460".to_owned(),
            format!("stored result does not fit: changed: {line}"),
        )),
        Err(Refused::NoKey) => Err((
            "E1461".to_owned(),
            "result file has no circuit information".to_owned(),
        )),
        Err(Refused::Damaged(why)) => {
            Err((crate::report::INPUT.to_owned(), format!("{file}: {why}")))
        }
    }
}

/// The cache of one run.
pub(crate) struct Store {
    pub dir: PathBuf,
    pub min_seconds: f64,
    pub max_bytes: Option<u64>,
    /// File name of an entry from the hashes of netlist path and key.
    pub name: fn(&str, &str) -> String,
}

/// Hash of the netlist path, then hash of the key.
pub(crate) fn entry_name(netlist: &str, key: &str) -> String {
    format!(
        "{:016x}-{:016x}.bin",
        fnv(netlist.as_bytes()),
        fnv(key.as_bytes())
    )
}

/// `name` is an entry the cache made ([`entry_name`]).
fn is_entry(name: &str) -> bool {
    let hash = |s: &str| {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        s.len() == 16 && s.bytes().all(hex)
    };
    name.strip_suffix(".bin")
        .and_then(|n| n.split_once('-'))
        .is_some_and(|(netlist, key)| hash(netlist) && hash(key))
}

/// `name` is an entry that is not complete: `<entry>.<process>-<time>.tmp`.
fn is_unfinished(name: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    name.strip_suffix(".tmp")
        .and_then(|n| n.rsplit_once('.'))
        .is_some_and(|(entry, own)| {
            is_entry(entry)
                && own
                    .split_once('-')
                    .is_some_and(|(process, time)| number(process) && number(time))
        })
}

/// Outcome of [`Store::lookup`].
pub(crate) enum Lookup {
    Hit(Box<Loaded>),
    /// Simulate; the text of the miss line, if any.
    Miss(Option<String>),
}

impl Store {
    /// Look for the result of `key`. Damaged entries are deleted (W1460).
    pub(crate) fn lookup(
        &self,
        netlist: &str,
        key: &str,
        take: &Take,
        err: &mut dyn Write,
    ) -> Lookup {
        let path = self.dir.join((self.name)(netlist, key));
        if path.exists() {
            match load(&path, key, take) {
                Ok(l) => {
                    // The last use decides which entries go first (R7).
                    let _ = fs::File::options()
                        .append(true)
                        .open(&path)
                        .and_then(|f| f.set_modified(SystemTime::now()));
                    return Lookup::Hit(Box::new(l));
                }
                Err(Refused::Damaged(_)) => {
                    let _ = fs::remove_file(&path);
                    let _ = writeln!(
                        err,
                        "lohuwika: warning W1460: cache entry damaged, simulated again"
                    );
                    return Lookup::Miss(None);
                }
                // Same file name, other circuit (hash collision): simulate, keep the entry.
                Err(Refused::Changed(_) | Refused::NoKey) => {}
            }
        }
        Lookup::Miss(self.changed_line(netlist, key))
    }

    /// `cache: miss, changed: …` against the newest entry of the same netlist path.
    fn changed_line(&self, netlist: &str, key: &str) -> Option<String> {
        let prefix = format!("{:016x}-", fnv(netlist.as_bytes()));
        let same = |p: &Path| {
            let name = p.file_name().unwrap_or_default();
            name.to_string_lossy().starts_with(&prefix)
        };
        let (_, newest) = entries(&self.dir)
            .into_iter()
            .filter(|(_, _, path)| same(path))
            .map(|(used, _, path)| (used, path))
            .max()?;
        match load(&newest, key, &Take::default()) {
            Err(Refused::Changed(line)) => Some(format!("cache: miss, changed: {line}")),
            _ => None,
        }
    }

    /// Store the finished run (R6, R9), then keep the size limit (R7). `true`: stored.
    pub(crate) fn store(
        &self,
        netlist: &str,
        key: &str,
        t: &Table,
        warning: &str,
        solve: Duration,
        err: &mut dyn Write,
    ) -> bool {
        if solve.as_secs_f64() < self.min_seconds || t.kept().is_some() {
            return false;
        }
        match self.write(netlist, key, t, warning, solve) {
            Ok(stored) => {
                self.trim();
                // The size limit may have removed it again.
                stored && self.dir.join((self.name)(netlist, key)).exists()
            }
            Err(e) => {
                let _ = writeln!(err, "lohuwika: warning W1461: cache not writable: {e}");
                false
            }
        }
    }

    fn write(
        &self,
        netlist: &str,
        key: &str,
        t: &Table,
        warning: &str,
        solve: Duration,
    ) -> io::Result<bool> {
        create_private_dir(&self.dir)?;
        let name = (self.name)(netlist, key);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        // Own name per process: two processes and a crash leave no half entry.
        let temp = self
            .dir
            .join(format!("{name}.{}-{nanos}.tmp", std::process::id()));
        let output = Output {
            format: Format::Binary,
            extra: Some(extra(key, netlist, t, warning, solve, None)),
            ..Output::default()
        };
        let written = create_private_file(&temp).and_then(|f| {
            let mut w = BufWriter::new(f);
            // All rows, also before the `.tran` start: measurements may use them.
            table_file::write(t, f64::NEG_INFINITY, &output, None, &mut w)?;
            w.into_inner()
                .map_err(io::IntoInnerError::into_error)?
                .sync_all()
        });
        if let Err(e) = written {
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
        let size = fs::metadata(&temp)?.len();
        if size as f64 / LOAD_BYTES_PER_SECOND > solve.as_secs_f64() {
            // Loading would take longer than the run (R9).
            let _ = fs::remove_file(&temp);
            return Ok(false);
        }
        fs::rename(&temp, self.dir.join(name)).inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })?;
        Ok(true)
    }

    /// Limit of the cache folder.
    fn limit(&self) -> u64 {
        limit(&self.dir, self.max_bytes)
    }

    /// Delete the entries used last longest ago until the folder fits the limit.
    fn trim(&self) {
        let mut entries = entries(&self.dir);
        let mut total: u64 = entries.iter().map(|e| e.1).sum();
        entries.sort_by_key(|e| e.0);
        let limit = self.limit();
        for (_, size, path) in entries {
            if total <= limit {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total -= size;
            }
        }
    }
}

/// Entries of a cache folder: last use, size, path. The folder may hold files of the user
/// (LoHuWiKa#257).
fn entries(dir: &Path) -> Vec<(SystemTime, u64, PathBuf)> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    read.filter_map(Result::ok)
        .filter(|e| is_entry(&e.file_name().to_string_lossy()))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect()
}

/// Folder only the user may read (the key holds the netlist).
fn create_private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(dir)
    }
}

/// New file only the user may read (mode 600, Linux and macOS; LoHuWiKa#189); rename keeps it.
/// Windows: the file inherits the ACL of its folder.
fn create_private_file(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// `lohuwika cache info|clear [<netlist>]`.
pub(crate) fn command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let (what, netlist) = match args {
        [w] => (w.as_str(), None),
        [w, n] => (w.as_str(), Some(n.as_str())),
        _ => return crate::usage_error(err, "cache needs info or clear, and at most a netlist"),
    };
    let sidecar = match netlist.map(read_sidecar) {
        Some(Err(SidecarError::Input(text))) => {
            let _ = writeln!(err, "{text}");
            return crate::EXIT_INPUT;
        }
        Some(Err(SidecarError::Usage(text))) => return crate::usage_error(err, &text),
        Some(Ok(s)) => s,
        None => Sidecar::default(),
    };
    let dir = sidecar.dir.clone().unwrap_or_else(default_dir);
    let found = entries(&dir);
    match what {
        "info" => {
            let size: u64 = found.iter().map(|e| e.1).sum();
            let _ = writeln!(out, "folder: {}", dir.display());
            let _ = writeln!(out, "entries: {}", found.len());
            let _ = writeln!(out, "size: {:.1} MB", size as f64 / 1e6);
            let _ = writeln!(
                out,
                "limit: {:.1} MB",
                limit(&dir, sidecar.max_bytes) as f64 / 1e6
            );
            crate::EXIT_OK
        }
        "clear" => {
            let mut removed = 0;
            for (_, _, p) in &found {
                if fs::remove_file(p).is_ok() {
                    removed += 1;
                }
            }
            if let Ok(read) = fs::read_dir(&dir) {
                for e in read.filter_map(Result::ok) {
                    if is_unfinished(&e.file_name().to_string_lossy()) {
                        let _ = fs::remove_file(e.path());
                    }
                }
            }
            let _ = writeln!(
                out,
                "cache: {removed} entries removed from {}",
                dir.display()
            );
            crate::EXIT_OK
        }
        other => crate::usage_error(
            err,
            &format!("unknown cache command '{other}'; known: info, clear"),
        ),
    }
}

/// Free bytes on the disk of `dir` (or of its first existing parent); `None`: unknown.
fn free_disk(dir: &Path) -> Option<u64> {
    let mut d = dir;
    while !d.exists() {
        d = d.parent()?;
    }
    os::free_disk(d)
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[allow(unsafe_code)] // statvfs of the C library
mod os {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    extern "C" {
        fn statvfs(path: *const std::ffi::c_char, buf: *mut u64) -> i32;
    }

    pub(super) fn free_disk(dir: &Path) -> Option<u64> {
        let path = CString::new(dir.as_os_str().as_bytes()).ok()?;
        // `struct statvfs` of 64-bit Linux (glibc and musl): 11 fields of 8 bytes, then
        // 6 `int`; 16 words leave room. Field 1: fragment size, field 4: blocks free for users.
        let mut buf = [0_u64; 16];
        // SAFETY: `path` is a valid C string, `buf` is larger than `struct statvfs`.
        let ok = unsafe { statvfs(path.as_ptr(), buf.as_mut_ptr()) } == 0;
        ok.then(|| buf[1].saturating_mul(buf[4]))
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // GetDiskFreeSpaceExW of kernel32
mod os {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            path: *const u16,
            free: *mut u64,
            total: *mut u64,
            all: *mut u64,
        ) -> i32;
    }

    pub(super) fn free_disk(dir: &Path) -> Option<u64> {
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        let (mut free, mut total, mut all) = (0_u64, 0_u64, 0_u64);
        // SAFETY: `wide` ends with 0; the three pointers are valid `u64`.
        let ok =
            unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut all) } != 0;
        ok.then_some(free)
    }
}

#[cfg(not(any(windows, all(target_os = "linux", target_pointer_width = "64"))))]
mod os {
    pub(super) fn free_disk(_dir: &std::path::Path) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_lines_drop_comments_spaces_and_output_directives() {
        assert_eq!(key_line("R1   a\tb  1k").as_deref(), Some("R1 a b 1k"));
        assert_eq!(key_line(".MEAS tran x max v(a)"), None);
        assert_eq!(key_line(".save v(a)"), None);
        assert_eq!(key_line(".end"), None);
        assert_eq!(key_line(".tran 1u 1m").as_deref(), Some(".tran 1u 1m"));
        assert_eq!(key_line("   "), None);
    }

    /// 227 R2: every change of a program file changes its checksum, also changes of top bits
    /// that a multiplication alone would cancel, swapped blocks and added zeros.
    #[test]
    fn program_checksum_changes_with_the_file() {
        let file = std::env::temp_dir().join(format!("lohuwika-cache-227-{}", std::process::id()));
        let sum = |b: &[u8]| {
            fs::write(&file, b).expect("write");
            program_sum(&file).expect("checksum")
        };
        let base: Vec<u8> = (0..600_000_u32).map(|i| (i * 7 / 3) as u8).collect();
        let mut variants = vec![base.clone()];
        for at in [0, 63, 64, 262_143, 262_144, 599_999] {
            let mut b = base.clone();
            b[at] ^= 1;
            variants.push(b);
        }
        // Top bit of two words of one lane.
        for (a, b) in [(7, 39), (15, 262_159)] {
            let mut v = base.clone();
            v[a] ^= 0x80;
            v[b] ^= 0x80;
            variants.push(v);
        }
        let mut swapped = base.clone();
        swapped.swap(3, 70_000);
        variants.push(swapped);
        variants.push(base[..599_999].to_vec());
        for zeros in [1, 40, 64] {
            let mut v = base.clone();
            v.resize(base.len() + zeros, 0);
            variants.push(v);
        }
        variants.push(Vec::new());
        let sums: std::collections::BTreeSet<u64> = variants.iter().map(|v| sum(v)).collect();
        assert_eq!(sums.len(), variants.len());
        assert_eq!(sum(&base), sum(&base));
        fs::remove_file(&file).expect("remove");
        assert!(program_sum(&file).is_err());
    }

    /// 188: a dependency of two libraries is in the key once; a dependency inside a given
    /// folder adds nothing; without the dependency nothing is added.
    #[test]
    fn dependency_files_are_in_the_key_once() {
        let dir = std::env::temp_dir().join(format!("lohuwika-cache-188-{}", std::process::id()));
        let manifest = |name: &str, dep: &str| {
            format!(
                "format_version = \"0.1\"\n[library]\nname = \"{name}\"\nversion = \"1.0.0\"\n\
                 description = \"d\"\nlicense = \"CC0-1.0\"\nparts = []\n{dep}"
            )
        };
        let dep = "[[dependencies]]\nname = \"base\"\npath = \"../base\"\n";
        for (lib, text) in [
            ("a", manifest("a", dep)),
            ("b", manifest("b", dep)),
            ("base", manifest("base", "")),
        ] {
            fs::create_dir_all(dir.join(lib)).expect("folder");
            fs::write(dir.join(lib).join("library.toml"), text).expect("write");
        }
        let path = |lib: &str| dir.join(lib).to_string_lossy().into_owned();
        let mut lines = Vec::new();
        dependency_lines(&[path("a"), path("b")], &mut lines);
        let base = format!("{}/library.toml ", path("base").replace('\\', "/"));
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with(&base), "{lines:?}");
        let mut lines = Vec::new();
        dependency_lines(&[path("a"), path("base")], &mut lines);
        assert_eq!(lines, Vec::<String>::new());
        let mut lines = Vec::new();
        dependency_lines(&[path("base")], &mut lines);
        assert_eq!(lines, Vec::<String>::new());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn first_change_names_the_new_line() {
        assert_eq!(first_change("a\nb\nc", "a\nB\nc"), "B");
        assert_eq!(first_change("a\nb", "a\nb\nc"), "c");
        assert_eq!(first_change("a\nb", "a"), "removed: b");
    }

    #[test]
    fn free_disk_is_known_where_supported() {
        let free = free_disk(&std::env::temp_dir());
        if cfg!(any(
            windows,
            all(target_os = "linux", target_pointer_width = "64")
        )) {
            assert!(free.is_some_and(|f| f > 0), "{free:?}");
        }
    }

    /// Reader that counts the bytes read (LoHuWiKa#191).
    struct Counted<'a> {
        inner: io::Cursor<&'a [u8]>,
        read: u64,
    }

    impl io::Read for Counted<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.inner.read(buf)?;
            self.read += n as u64;
            Ok(n)
        }
    }

    impl io::Seek for Counted<'_> {
        fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
            self.inner.seek(to)
        }
    }

    /// An entry of `rows` rows with the key `key`, as [`Store::write`] writes it.
    fn entry(key: &str, rows: usize) -> Vec<u8> {
        let r = SimResult {
            nodes: vec!["0".into(), "a".into()],
            currents: Vec::new(),
            samples: (0..rows)
                .map(|k| lohuwika_core::sim::circuit::Sample {
                    time: k as f64 * 1e-9,
                    volts: vec![0.0, (k % 997) as f64 * 1e-3],
                    amps: Vec::new(),
                })
                .collect(),
            ..SimResult::default()
        };
        let t = Table::from_samples(&r);
        let output = Output {
            format: Format::Binary,
            extra: Some(extra(key, "x.cir", &t, "", Duration::from_secs(1), None)),
            ..Output::default()
        };
        let mut bytes = Vec::new();
        table_file::write(&t, f64::NEG_INFINITY, &output, None, &mut bytes).expect("memory");
        bytes
    }

    /// Bytes `load_from` reads of `bytes` for `key`, and its outcome.
    fn read_for(bytes: &[u8], key: &str) -> (u64, Result<Loaded, Refused>) {
        let mut input = Counted {
            inner: io::Cursor::new(bytes),
            read: 0,
        };
        let loaded = load_from(&mut input, bytes.len() as u64, key, &Take::default());
        (input.read, loaded)
    }

    /// LoHuWiKa#191 R2: another key is found from the head; a hit reads every byte once.
    #[test]
    fn key_compare_reads_the_head_and_a_hit_reads_once() {
        let bytes = entry("key one", 50_000);
        let length = bytes.len() as u64;
        let (read, loaded) = read_for(&bytes, "key two");
        assert!(matches!(loaded, Err(Refused::Changed(ref l)) if l == "key two"));
        assert!(read < 4096, "{read} of {length} bytes read for another key");
        let (read, loaded) = read_for(&bytes, "key one");
        let loaded = loaded.ok().expect("hit");
        assert_eq!(loaded.table.rows().count(), 50_000);
        // 8 bytes of magic, then the file once.
        assert_eq!(read, length + 8);
    }

    /// LoHuWiKa#191 R3: a damaged block of a fitting entry is still found (W1460 in
    /// `lookup`); a damaged key text too, also for another key.
    #[test]
    fn damage_is_found_from_the_head_or_while_reading_the_rows() {
        let bytes = entry("key one", 50_000);
        let damaged = "table file is damaged or incomplete";
        let refused = |b: &[u8], key: &str| match read_for(b, key).1 {
            Err(Refused::Damaged(why)) => why,
            Err(Refused::Changed(l)) => format!("changed: {l}"),
            Err(Refused::NoKey) => "no key".to_owned(),
            Ok(_) => "loaded".to_owned(),
        };
        let mut block = bytes.clone();
        let at = block.len() / 2;
        block[at] ^= 0x40;
        assert_eq!(refused(&block, "key one"), damaged);
        assert_eq!(refused(&bytes[..bytes.len() - 1], "key one"), damaged);
        // Key text: 24 bytes fixed part, then header, then checksum and text.
        let head = u32::from_le_bytes(bytes[12..16].try_into().expect("4")) as usize;
        let mut text = bytes.clone();
        text[24 + head + 8] ^= 0x40;
        assert_eq!(refused(&text, "key one"), damaged);
        assert_eq!(refused(&text, "key two"), damaged);
    }

    /// LoHuWiKa#257: a time that no run can have is damage, no panic.
    #[test]
    fn impossible_plan_time_is_damage() {
        let bytes = entry("key one", 10);
        let at = bytes
            .windows(8)
            .position(|w| w == b"\"plan_s\"")
            .expect("plan time");
        let end = at + bytes[at..].iter().position(|b| *b == b',').expect("end");
        let width = end - at - 9;
        // Same length: only the checksum of the text changes.
        let mut b = bytes;
        b[at + 9..end].copy_from_slice(format!("{:>width$}", "-1").as_bytes());
        let word = |k: usize| u32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]) as usize;
        let (from, length) = (24 + word(12), word(20));
        let sum = fnv(&b[from + 8..from + length]);
        b[from..from + 8].copy_from_slice(&sum.to_le_bytes());
        assert!(matches!(
            read_for(&b, "key one").1,
            Err(Refused::Damaged(_))
        ));
    }

    /// C9: two circuits with the same file name: each gets its own result.
    #[test]
    fn equal_file_names_never_give_another_result() {
        let dir = std::env::temp_dir().join(format!("lohuwika-cache-c9-{}", std::process::id()));
        let store = Store {
            dir: dir.clone(),
            min_seconds: 0.0,
            max_bytes: None,
            name: |_, _| "0.bin".to_owned(),
        };
        let table = |v: f64| {
            let r = SimResult {
                nodes: vec!["0".into(), "a".into()],
                currents: Vec::new(),
                samples: (0..3)
                    .map(|k| lohuwika_core::sim::circuit::Sample {
                        time: f64::from(k),
                        volts: vec![0.0, v],
                        amps: Vec::new(),
                    })
                    .collect(),
                ..SimResult::default()
            };
            Table::from_samples(&r)
        };
        let mut sink = Vec::new();
        let one = Duration::from_secs(1);
        assert!(store.store("x.cir", "key one", &table(1.0), "", one, &mut sink));
        let Lookup::Hit(hit) = store.lookup("x.cir", "key one", &Take::default(), &mut sink) else {
            panic!("hit expected");
        };
        assert_eq!(hit.table.rows().nth(2).expect("row")[1], 1.0);
        // Same name, other key: a miss, the entry of circuit one stays until replaced.
        assert!(matches!(
            store.lookup("y.cir", "key two", &Take::default(), &mut sink),
            Lookup::Miss(None)
        ));
        assert!(store.store("y.cir", "key two", &table(2.0), "", one, &mut sink));
        let Lookup::Hit(hit) = store.lookup("y.cir", "key two", &Take::default(), &mut sink) else {
            panic!("hit expected");
        };
        assert_eq!(hit.table.rows().nth(2).expect("row")[1], 2.0);
        assert!(matches!(
            store.lookup("x.cir", "key one", &Take::default(), &mut sink),
            Lookup::Miss(_)
        ));
        assert!(sink.is_empty(), "{}", String::from_utf8_lossy(&sink));
        let _ = fs::remove_dir_all(dir);
    }
}
