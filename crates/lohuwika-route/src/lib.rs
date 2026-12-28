// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Multicore PathFinder autorouter for KiCad 10 boards (LoHuWiKa#107). Reads a `.kicad_pcb`
//! with its rules, routes the nets on a grid with negotiated congestion, writes a new board
//! with tracks and vias. CLI and formats: `docs/api/route.md`.
//!
//! ```no_run
//! use std::sync::atomic::AtomicBool;
//! use lohuwika_route::{run, Options};
//! let opts = Options::new("board.kicad_pcb");
//! let report = run(&opts, &mut std::io::stderr(), &AtomicBool::new(false)).expect("route");
//! assert_eq!(report.exit, 0);
//! ```

pub mod check;
pub mod config;
pub mod grid;
pub mod model;
pub mod output;
pub mod post;
pub mod router;
pub mod rules;
pub mod shape;
pub mod smooth;
pub mod state;

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use lohuwika_layout::sha256;
use serde_json::{json, Value};

use router::{End, PassStats};

/// All nets routed.
pub const EXIT_OK: i32 = 0;
/// Input error (board, rules, config, state).
pub const EXIT_INPUT: i32 = 1;
/// Invalid command line.
pub const EXIT_USAGE: i32 = 2;
/// At least one net unrouted; the routed nets are written.
pub const EXIT_UNROUTED: i32 = 3;
/// Stopped by Ctrl+C; the state of the last full pass is saved.
pub const EXIT_INTERRUPTED: i32 = 130;

/// Default grid in mm (Henry's prototype).
pub const DEFAULT_GRID_MM: f64 = 0.1;
/// Default pass limit.
pub const DEFAULT_MAX_PASSES: usize = 60;
/// Largest grid: route-layer cells over all routing layers.
pub const MAX_STATES: usize = 200_000_000;

/// Error with a code `E136x`. Text: `error <code>: <message>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteError {
    pub code: &'static str,
    pub message: String,
    pub exit: i32,
}

impl RouteError {
    pub fn input(code: &'static str, message: String) -> Self {
        RouteError {
            code,
            message,
            exit: EXIT_INPUT,
        }
    }

    pub fn usage(code: &'static str, message: String) -> Self {
        RouteError {
            code,
            message,
            exit: EXIT_USAGE,
        }
    }
}

impl fmt::Display for RouteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error {}: {}", self.code, self.message)
    }
}

/// Options of `lohuwika route`.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub board: PathBuf,
    /// Output board; default `<board>-routed.kicad_pcb`.
    pub out: Option<PathBuf>,
    /// Worker threads; 0: all cores.
    pub threads: usize,
    pub grid: f64,
    /// Only these nets; `None`: all.
    pub nets: Option<Vec<String>>,
    pub max_passes: usize,
    /// Result as JSON into this file.
    pub json: Option<PathBuf>,
    /// Progress as JSON lines instead of text.
    pub progress_json: bool,
    /// Continue from `<out>.route-state`.
    pub resume: bool,
    /// Config file; default `lohuwika-layout.toml` next to the board.
    pub config: Option<PathBuf>,
    /// Post steps (LoHuWiKa#240); any step given: no routing.
    pub post: post::PostSteps,
}

impl Options {
    pub fn new(board: impl Into<PathBuf>) -> Options {
        Options {
            board: board.into(),
            out: None,
            threads: 0,
            grid: DEFAULT_GRID_MM,
            nets: None,
            max_passes: DEFAULT_MAX_PASSES,
            json: None,
            progress_json: false,
            resume: false,
            config: None,
            post: post::PostSteps::default(),
        }
    }

    /// Output path: `--out` or `<dir>/<stem>-routed.kicad_pcb`.
    pub fn out_path(&self) -> PathBuf {
        self.out.clone().unwrap_or_else(|| {
            let stem = self
                .board
                .file_stem()
                .map_or("board".into(), |s| s.to_string_lossy().into_owned());
            self.board
                .with_file_name(format!("{stem}-routed.kicad_pcb"))
        })
    }

    /// State file: `<out>.route-state`.
    pub fn state_path(&self) -> PathBuf {
        let out = self.out_path();
        let mut name = out.file_name().unwrap_or_default().to_os_string();
        name.push(".route-state");
        out.with_file_name(name)
    }
}

/// Unrouted net and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unrouted {
    pub net: String,
    pub reason: String,
}

/// Result of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub exit: i32,
    pub out: PathBuf,
    pub passes: usize,
    pub unrouted: Vec<Unrouted>,
    pub tracks: usize,
    pub vias: usize,
    pub json: Value,
}

/// Peak resident memory of this process (Linux `VmHWM`), bytes; `None` elsewhere.
pub fn peak_rss_bytes() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// Check a measured peak against a limit (R8 test helper): `Err` names both numbers.
pub fn check_peak(peak: u64, limit: u64) -> Result<(), String> {
    if peak < limit {
        Ok(())
    } else {
        Err(format!(
            "peak memory {peak} bytes is not below the limit of {limit} bytes"
        ))
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Copy `<board>.kicad_pro` / `.kicad_dru` next to the output if they do not exist there, so
/// KiCad uses the same rules for the routed board.
fn copy_project_files(board: &Path, out: &Path) -> Vec<PathBuf> {
    let mut copied = Vec::new();
    for ext in ["kicad_pro", "kicad_dru"] {
        let (src, dst) = (board.with_extension(ext), out.with_extension(ext));
        if src.is_file() && !dst.exists() && std::fs::copy(&src, &dst).is_ok() {
            copied.push(dst);
        }
    }
    copied
}

/// Route a board. Progress lines go to `err`. `stop` ends the run after the current batch.
pub fn run(opts: &Options, err: &mut dyn Write, stop: &AtomicBool) -> Result<Report, RouteError> {
    run_with(opts, err, stop, &mut |_| {})
}

/// [`run`] with a callback after every pass (tests use it to stop at a given pass).
pub fn run_with(
    opts: &Options,
    err: &mut dyn Write,
    stop: &AtomicBool,
    hook: &mut dyn FnMut(&PassStats),
) -> Result<Report, RouteError> {
    if !(opts.grid > 0.0 && opts.grid <= 1.0) {
        return Err(RouteError::usage(
            "E1361",
            "--grid must be > 0 and ≤ 1 mm".to_owned(),
        ));
    }
    let out_path = opts.out_path();
    if same_file(&out_path, &opts.board) {
        return Err(RouteError::usage(
            "E1363",
            "--out must differ from the input board".to_owned(),
        ));
    }
    if opts.post.any() {
        return post::run(opts, err);
    }
    let file = model::read_board(&opts.board)?;
    let board_sha = sha256::hex(&file.bytes);
    let rules = rules::Rules::load(&opts.board)?;
    let cfg = config::load(opts.config.as_deref(), &opts.board)?;
    let blocked = cfg.blocked();
    let problem = model::build(&file.root, rules, &blocked)
        .map_err(|why| model::board_error(&opts.board, why))?;
    for name in cfg.layers.keys() {
        if !problem.layers.iter().any(|l| &l.name == name) {
            return Err(RouteError::input(
                "E1367",
                format!(
                    "invalid config {}: unknown copper layer '{name}'",
                    cfg.path.display()
                ),
            ));
        }
    }
    if problem.nets.len() > grid::MAX_NETS {
        return Err(RouteError::input(
            "E1369",
            format!(
                "board has {} nets; at most {} are supported",
                problem.nets.len(),
                grid::MAX_NETS
            ),
        ));
    }
    let mut selected: Vec<usize> = match &opts.nets {
        None => (0..problem.nets.len()).collect(),
        Some(list) => {
            let mut v = Vec::new();
            for name in list {
                let k = problem
                    .net_index(name)
                    .ok_or_else(|| RouteError::usage("E1364", format!("unknown net '{name}'")))?;
                v.push(k);
            }
            v.sort_unstable();
            v.dedup();
            v
        }
    };
    selected.retain(|&k| {
        problem.nets[k]
            .items
            .iter()
            .any(|&i| problem.items[i].kind == model::Kind::Pad)
    });
    let route_layers = problem.layers.iter().filter(|l| l.route).count();
    // Counted before the grid exists: a very fine grid overflows `usize` (LoHuWiKa#126).
    match grid::Grid::count(problem.bbox, opts.grid, route_layers.max(1)) {
        Some(states) if states <= MAX_STATES as u128 => {}
        Some(states) => {
            return Err(RouteError::input(
                "E1369",
                format!("grid has {states} cells; raise --grid"),
            ))
        }
        None => {
            return Err(RouteError::input(
                "E1369",
                format!("grid has more than {} cells; raise --grid", u128::MAX),
            ))
        }
    }
    for w in &problem.warnings {
        let _ = writeln!(err, "route: warning: {w}");
    }
    let setup = router::setup(&problem, opts.grid, &selected);
    let fingerprint = {
        let layers: Vec<String> = problem
            .layers
            .iter()
            .map(|l| format!("{}={}", l.name, if l.route { "route" } else { "blocked" }))
            .collect();
        let nets: Vec<&str> = setup.nets.iter().map(|n| n.name.as_str()).collect();
        sha256::hex(
            format!(
                "route-state v1;grid={};layers={layers:?};nets={nets:?};rules={}",
                opts.grid.to_bits(),
                sha256::hex(&problem.rules.bytes)
            )
            .as_bytes(),
        )
    };
    let state_path = opts.state_path();
    let mut neg = if opts.resume {
        let neg = state::load(&state_path, &board_sha, &fingerprint)?;
        let total = setup.nr() * setup.cells();
        let valid = neg.hist.len() == total
            && neg.routes.len() == setup.nets.len()
            && neg.to_route.iter().all(|&k| k < setup.nets.len())
            && neg
                .routes
                .iter()
                .chain(neg.best.iter().flat_map(|b| &b.routes))
                .flat_map(|r| &r.paths)
                .all(|p| !p.states.is_empty() && p.states.iter().all(|&s| (s as usize) < total))
            && neg
                .best
                .as_ref()
                .map_or(true, |b| b.routes.len() == setup.nets.len());
        if !valid {
            return Err(RouteError::input(
                "E1368",
                format!(
                    "cannot use route state '{}': file is damaged",
                    state_path.display()
                ),
            ));
        }
        neg
    } else {
        router::Negotiation::new(&setup)
    };
    let threads = if opts.threads == 0 {
        std::thread::available_parallelism().map_or(1, |n| n.get())
    } else {
        opts.threads
    };
    let progress_json = opts.progress_json;
    let mut save_err = None;
    let end = router::negotiate(
        &setup,
        &mut neg,
        opts.max_passes,
        threads,
        stop,
        &mut |st, neg| {
            let line = if progress_json {
                json!({"pass": st.pass, "conflicts": st.conflict_nets,
                       "conflict_cells": st.conflict_cells, "open": st.open})
                .to_string()
            } else {
                format!(
                    "route: pass {}: {} conflicts, {} nets open",
                    st.pass, st.conflict_nets, st.open
                )
            };
            let _ = writeln!(err, "{line}");
            if let Err(e) = state::save(&state_path, &state::encode(&board_sha, &fingerprint, neg))
            {
                save_err = Some(e.clone());
                return Err(e);
            }
            hook(st);
            Ok(())
        },
    );
    if let Some(e) = save_err {
        return Err(e);
    }
    let end = end?;
    if end == End::Interrupted {
        let _ = writeln!(
            err,
            "route: interrupted after pass {}; state saved to '{}', continue with --resume",
            neg.pass,
            state_path.display()
        );
        return Ok(Report {
            exit: EXIT_INTERRUPTED,
            out: out_path,
            passes: neg.pass,
            unrouted: Vec::new(),
            tracks: 0,
            vias: 0,
            json: json!({"interrupted": true, "passes": neg.pass}),
        });
    }
    let (mut routes, removed, mut occ) = router::resolve(&setup, &neg);
    smooth::smooth(&setup, &mut routes, &mut occ);
    let widths: Vec<(f64, f64, f64)> = setup
        .nets
        .iter()
        .map(|ns| {
            let r = &problem.nets[ns.net].rule;
            (r.track_width, r.via_diameter, r.via_drill)
        })
        .collect();
    let (mut tracks, mut vias) = smooth::geometry(&setup, &routes, &widths);
    // Safety net: exact clearance check of the new copper; nets with a violation are dropped.
    let violations = check::violations(&problem, &tracks, &vias);
    let mut bad: Vec<usize> = violations.iter().map(|v| v.net).collect();
    bad.sort_unstable();
    bad.dedup();
    tracks.retain(|t| !bad.contains(&t.net));
    vias.retain(|v| !bad.contains(&v.net));
    let mut unrouted = Vec::new();
    for (k, ns) in setup.nets.iter().enumerate() {
        let reason = if bad.contains(&ns.net) {
            Some("clearance check failed".to_owned())
        } else if removed.contains(&k) {
            Some("conflict left after the last pass".to_owned())
        } else if !routes[k].unreachable.is_empty() {
            Some(format!("no path to {}", routes[k].unreachable.join(", ")))
        } else {
            None
        };
        if let Some(reason) = reason {
            unrouted.push(Unrouted {
                net: ns.name.clone(),
                reason,
            });
        }
    }
    let bytes = output::write(&file.bytes, &problem, &tracks, &vias, &board_sha);
    std::fs::write(&out_path, &bytes).map_err(|e| {
        RouteError::input(
            "E1366",
            format!("cannot write '{}': {e}", out_path.display()),
        )
    })?;
    let copied = copy_project_files(&opts.board, &out_path);
    let length: f64 = tracks
        .iter()
        .map(|t| lohuwika_layout::geom::dist(t.a, t.b))
        .sum();
    let exit = if unrouted.is_empty() {
        EXIT_OK
    } else {
        let names: Vec<&str> = unrouted.iter().map(|u| u.net.as_str()).collect();
        let _ = writeln!(
            err,
            "route: {} nets unrouted: {}",
            unrouted.len(),
            names.join(", ")
        );
        EXIT_UNROUTED
    };
    let report_json = json!({
        "board": opts.board.display().to_string(),
        "out": out_path.display().to_string(),
        "board_sha256": board_sha,
        "grid_mm": opts.grid,
        "threads": threads,
        "passes": neg.pass,
        "converged": neg.done,
        "nets_routed": setup.nets.len() - unrouted.len(),
        "nets_unrouted": unrouted.iter().map(|u| json!({"net": u.net, "reason": u.reason})).collect::<Vec<_>>(),
        "tracks": tracks.len(),
        "vias": vias.len(),
        "track_length_mm": (length * 1000.0).round() / 1000.0,
        "grid_bytes": setup.grid_bytes(threads),
        "peak_rss_bytes": peak_rss_bytes(),
        "project_files_copied": copied.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
        "warnings": problem.warnings,
    });
    if let Some(j) = &opts.json {
        let mut text = serde_json::to_string_pretty(&report_json).unwrap_or_default();
        text.push('\n');
        std::fs::write(j, text).map_err(|e| {
            RouteError::input("E1366", format!("cannot write '{}': {e}", j.display()))
        })?;
    }
    Ok(Report {
        exit,
        out: out_path,
        passes: neg.pass,
        unrouted,
        tracks: tracks.len(),
        vias: vias.len(),
        json: report_json,
    })
}
