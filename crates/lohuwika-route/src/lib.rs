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
pub mod pairs;
pub mod post;
pub mod router;
pub mod rules;
pub mod shape;
pub mod smooth;
pub mod state;
pub mod tune;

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
    /// What the pairs and length groups did not reach (LoHuWiKa#108), as on standard error.
    pub findings: Vec<String>,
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

fn micrometres(mm: f64) -> f64 {
    (mm * 1000.0).round() / 1000.0
}

/// Net and length of every track of the input board.
fn track_lengths(p: &model::Problem) -> Vec<(usize, f64)> {
    let tracks = p.items.iter().filter(|it| it.kind == model::Kind::Track);
    tracks
        .filter_map(|it| match &it.shape {
            shape::Shape::Capsule { a, b, .. } => {
                Some((it.net?, lohuwika_layout::geom::dist(*a, *b)))
            }
            _ => None,
        })
        .collect()
}

/// Route the coupled sections of the pairs, those with a place in `order` first, and add them to
/// the board. `None` for a pair without a section.
fn couple(
    problem: &mut model::Problem,
    cfg: &config::PairConfig,
    grid: f64,
    selected: &[usize],
    order: &[Option<usize>],
    (findings, err): (&mut Vec<String>, &mut dyn Write),
) -> Vec<(pairs::Pair, Option<pairs::Coupled>)> {
    let to_route = |k: usize| {
        let net = &problem.nets[k];
        let pads = net
            .items
            .iter()
            .filter(|&&i| problem.items[i].kind == model::Kind::Pad);
        selected.contains(&k)
            && pads.count() >= 2
            && net
                .items
                .iter()
                .all(|&i| problem.items[i].kind == model::Kind::Pad)
            && !problem.zones.iter().any(|z| z.net == k)
    };
    let (mut all, alone) = pairs::find(problem, cfg);
    for k in alone.into_iter().filter(|&k| to_route(k)) {
        findings.push(format!("pair_incomplete: {}", problem.nets[k].name));
    }
    let mut thin = Vec::new();
    all.retain(|x| {
        let names = [x.p, x.n].map(|k| &problem.nets[k].name);
        let by_name = !cfg.nets.iter().any(|(p, _)| p == names[0]);
        let skip = by_name && pairs::too_thin(problem, *x);
        if skip && to_route(x.p) && to_route(x.n) {
            let [p, n] = names;
            thin.push(format!(
                "'{p}' and '{n}' are not routed as a pair: the pair width of their class is less than half of its track width"
            ));
        }
        !skip
    });
    let mut todo: Vec<pairs::Pair> = (all.iter().copied())
        .filter(|x| to_route(x.p) && to_route(x.n))
        .collect();
    let place = |x: &pairs::Pair| {
        let one = |k: usize| order[k].unwrap_or(usize::MAX);
        one(x.p).min(one(x.n))
    };
    todo.sort_by_key(place);
    for text in &thin {
        let _ = writeln!(err, "route: warning: {text}");
    }
    problem.warnings.extend(thin);
    problem.pairs = all;
    todo.into_iter()
        .map(|x| {
            let nets = [x.p, x.n];
            let classes = nets.map(|k| problem.nets[k].rule.track_width);
            for k in nets {
                let rule = &mut problem.nets[k].rule;
                rule.track_width = rule.pair_width;
            }
            let found = pairs::route(problem, grid, x);
            match &found {
                Some(c) => pairs::add_tracks(problem, &c.tracks),
                // Alone they are tracks of their class.
                None => {
                    for (k, width) in nets.into_iter().zip(classes) {
                        problem.nets[k].rule.track_width = width;
                    }
                }
            }
            (x, found)
        })
        .collect()
}

/// JSON of the pairs; `length` is that of all tracks of a net. More than `max_uncoupled` mm outside
/// of the coupled section is a finding.
fn pair_report(
    problem: &model::Problem,
    coupled: &[(pairs::Pair, Option<pairs::Coupled>)],
    length: &dyn Fn(usize) -> f64,
    max_uncoupled: f64,
    findings: &mut Vec<String>,
) -> Vec<serde_json::Value> {
    let mut pairs_json = Vec::new();
    for (pair, found) in coupled {
        let part = |k: usize, net: usize| {
            let coupled = found.as_ref().map_or(0.0, |c| c.coupled[k]);
            (coupled, length(net) - coupled)
        };
        let (p, n) = (part(0, pair.p), part(1, pair.n));
        let uncoupled = p.1.max(n.1);
        let names = [pair.p, pair.n].map(|k| problem.nets[k].name.as_str());
        if uncoupled > max_uncoupled + 1e-9 {
            let mm = output::mm(micrometres(uncoupled));
            findings.push(format!(
                "pair_uncoupled: {}, {}: {mm} mm",
                names[0], names[1]
            ));
        }
        pairs_json.push(
            json!({"nets": names, "coupled_mm": micrometres(p.0.min(n.0)),
                               "uncoupled_mm": micrometres(uncoupled)}),
        );
    }
    pairs_json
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
    let mut problem = model::build(&file.root, rules, &blocked)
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
    if let Some(name) = cfg.named_nets().find(|n| problem.net_index(n).is_none()) {
        return Err(RouteError::input(
            "E1367",
            format!(
                "invalid config {}: unknown net '{name}'",
                cfg.path.display()
            ),
        ));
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
    let old: Vec<(usize, f64)> = track_lengths(&problem);
    let place = |k: usize| cfg.order.iter().position(|n| *n == problem.nets[k].name);
    let order: Vec<Option<usize>> = (0..problem.nets.len()).map(place).collect();
    let mut findings = Vec::new();
    let coupled = couple(
        &mut problem,
        &cfg.pairs,
        opts.grid,
        &selected,
        &order,
        (&mut findings, &mut *err),
    );
    let mut setup = router::setup(&problem, opts.grid, &selected);
    for ns in &mut setup.nets {
        ns.priority = order[ns.net];
    }
    let mut first: Vec<_> = setup.nets.iter().filter(|n| n.priority.is_some()).collect();
    first.sort_by_key(|n| n.priority);
    if !first.is_empty() {
        let names: Vec<&str> = first.iter().map(|n| n.name.as_str()).collect();
        let _ = writeln!(err, "route: order: {}", names.join(", "));
    }
    let fingerprint = {
        let layers: Vec<String> = problem
            .layers
            .iter()
            .map(|l| format!("{}={}", l.name, if l.route { "route" } else { "blocked" }))
            .collect();
        let nets: Vec<&str> = setup.nets.iter().map(|n| n.name.as_str()).collect();
        // Only when they exist: a state file from before LoHuWiKa#108 stays valid.
        let more = if first.is_empty() && coupled.is_empty() {
            String::new()
        } else {
            let first: Vec<&str> = first.iter().map(|n| n.name.as_str()).collect();
            let pairs =
                (coupled.iter()).map(|(x, c)| ([x.p, x.n].map(|k| &problem.nets[k].name), c));
            format!(";order={first:?};pairs={:?}", pairs.collect::<Vec<_>>())
        };
        sha256::hex(
            format!(
                "route-state v1;grid={};layers={layers:?};nets={nets:?};rules={}{more}",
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
            findings: Vec::new(),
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
    let mut pair_tracks = Vec::new();
    for (_, found) in &coupled {
        pair_tracks.extend(found.iter().flat_map(|c| c.tracks.iter().cloned()));
    }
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
    let kept = pair_tracks.len();
    tracks.splice(0..0, pair_tracks);
    let open = |k: usize| unrouted.iter().any(|u| u.net == problem.nets[k].name);
    let groups: Vec<_> = (cfg.matches.iter())
        .map(|g| {
            let nets = g.nets.iter().filter_map(|n| problem.net_index(n));
            // Nets outside of `--nets` count with the length they have.
            let nets = nets.map(|k| (k, selected.contains(&k)));
            let nets =
                nets.filter(|&(k, free)| !open(k) && (free || tune::length(k, &old, &[]) > 0.0));
            (g.clone(), nets.collect::<Vec<_>>())
        })
        .collect();
    let matched = tune::run(&problem, &groups, &old, kept, &mut tracks, &vias);
    let before = findings.len();
    let pairs_json = pair_report(
        &problem,
        &coupled,
        &|net| tune::length(net, &old, &tracks),
        cfg.pairs.max_uncoupled,
        &mut findings,
    );
    let mut missed = cfg.pairs.given && findings.len() > before;
    for m in &matched {
        if m.shortfall() > 0.0 {
            let mm = output::mm(micrometres(m.shortfall()));
            missed = true;
            findings.push(format!("match_failed: {}: {mm} mm", m.name));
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
    for f in &findings {
        let _ = writeln!(err, "route: {f}");
    }
    if !unrouted.is_empty() && coupled.iter().any(|c| c.1.is_some()) {
        let _ = writeln!(
            err,
            "route: pairs were placed before the other nets; without them: [route.pairs] by_name = false"
        );
    }
    let exit = if unrouted.is_empty() {
        if missed {
            EXIT_UNROUTED
        } else {
            EXIT_OK
        }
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
        "findings": findings,
        "pairs": pairs_json,
        "matches": matched.iter().map(|m| json!({
            "name": m.name,
            "tolerance_mm": m.tolerance,
            "target_mm": micrometres(m.target),
            "nets": m.nets.iter().map(|&(k, l)| json!({"net": problem.nets[k].name, "length_mm": micrometres(l)})).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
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
        findings,
        tracks: tracks.len(),
        vias: vias.len(),
        json: report_json,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_and_state_paths_follow_the_board_name() {
        let mut o = Options::new("dir/amp.kicad_pcb");
        assert_eq!(o.out_path(), Path::new("dir/amp-routed.kicad_pcb"));
        assert_eq!(
            o.state_path(),
            Path::new("dir/amp-routed.kicad_pcb.route-state")
        );
        o.out = Some("x.kicad_pcb".into());
        assert_eq!(o.state_path(), Path::new("x.kicad_pcb.route-state"));
    }

    #[test]
    fn the_output_must_not_be_the_input() {
        let mut o = Options::new("no-such-dir/amp.kicad_pcb");
        o.out = Some("no-such-dir/amp.kicad_pcb".into());
        let e = run(&o, &mut Vec::new(), &AtomicBool::new(false)).expect_err("same file");
        assert_eq!((e.code, e.exit), ("E1363", EXIT_USAGE));
    }

    #[test]
    fn a_grid_of_1_mm_is_the_largest_one() {
        let run_grid = |grid: f64| {
            let mut o = Options::new("no-such-dir/amp.kicad_pcb");
            o.grid = grid;
            let e = run(&o, &mut Vec::new(), &AtomicBool::new(false)).expect_err("no board");
            e.code
        };
        // 1 mm passes the check: the run then fails at the missing board.
        assert_eq!(run_grid(1.0), "E1360");
        for bad in [1.000_001, 0.0, -0.1, f64::NAN] {
            assert_eq!(run_grid(bad), "E1361", "{bad}");
        }
    }

    #[test]
    fn project_files_are_copied_but_never_over_an_existing_one() {
        let dir = std::env::temp_dir().join(format!("lohuwika-route-copy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let file = |name: &str| dir.join(name);
        for (name, text) in [
            ("a.kicad_pro", "new"),
            ("a.kicad_dru", "rules"),
            ("b.kicad_pro", "mine"),
        ] {
            std::fs::write(file(name), text).expect("write");
        }
        let copied = copy_project_files(&file("a.kicad_pcb"), &file("b.kicad_pcb"));
        let read = |name: &str| std::fs::read_to_string(file(name)).expect("read");
        let texts = (read("b.kicad_pro"), read("b.kicad_dru"));
        std::fs::remove_dir_all(&dir).expect("remove");
        assert_eq!(copied, [file("b.kicad_dru")]);
        assert_eq!(texts, ("mine".to_owned(), "rules".to_owned()));
    }

    #[test]
    fn a_peak_at_the_limit_is_too_much() {
        assert_eq!(check_peak(99, 100), Ok(()));
        assert_eq!(
            check_peak(100, 100),
            Err("peak memory 100 bytes is not below the limit of 100 bytes".to_owned())
        );
    }

    #[test]
    fn lengths_are_rounded_to_a_micrometre() {
        assert_eq!(micrometres(1.234_49), 1.234);
        assert_eq!(micrometres(1.234_51), 1.235);
    }
}
