// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Mechanics of the board (LoHuWiKa#103): eigenfrequencies (modal analysis) with part masses,
//! mounting holes and edge clamps. CLI `lohuwika mech modal`, format `docs/api/mech.md`.
//!
//! ```no_run
//! use lohuwika_layout::mech::{modal, ModalOptions};
//! let out = modal(&ModalOptions::new("board.kicad_pcb")).expect("modal analysis");
//! print!("{}", out.stdout);
//! ```

pub mod config;
pub mod eigen;
pub mod outline;
pub mod plate;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::board::{self, Footprint};
use crate::geom::{self, BBox, Pt};
use crate::json::{fmt4, J};
use crate::{png, sexpr, sha256, LayoutError, EXIT_USAGE};

use config::{MechConfig, Support};
use plate::{hold, Grid, Kind, Material, Mode, Plate};

/// Default number of modes (R1).
pub const DEFAULT_MODES: usize = 6;
/// Largest `--modes`.
pub const MAX_MODES: usize = 100;
/// Board thickness when neither the board nor the config gives one.
pub const DEFAULT_THICKNESS_MM: f64 = 1.6;
/// A part heavier than this times the board mass gets a notice.
pub const HEAVY_FACTOR: f64 = 100.0;
/// Notice of a board without supports.
pub const NO_SUPPORT_NOTICE: &str = "notice: no supports; free-free modes (first 6 are rigid body)";
/// Longest image side in pixels.
const PNG_MAX_PX: f64 = 800.0;
/// Pixels per mm at most.
const PNG_PX_PER_MM: f64 = 8.0;

/// File name of the image of mode `k`, counted from 1, in the folder of `--png-dir`.
#[must_use]
pub fn image_name(k: usize) -> String {
    format!("mode_{k:02}.png")
}

/// Command line of `lohuwika mech modal`.
#[derive(Clone, Debug, PartialEq)]
pub struct ModalOptions {
    pub board: PathBuf,
    pub modes: i64,
    pub config: Option<PathBuf>,
    pub json: Option<PathBuf>,
    pub png_dir: Option<PathBuf>,
}

impl ModalOptions {
    pub fn new(board: impl Into<PathBuf>) -> Self {
        ModalOptions {
            board: board.into(),
            modes: DEFAULT_MODES as i64,
            config: None,
            json: None,
            png_dir: None,
        }
    }
}

/// One mode in the result.
#[derive(Clone, Debug, PartialEq)]
pub struct ModeResult {
    pub frequency_hz: f64,
    pub kind: Kind,
    pub mass_share: f64,
    /// Board position of the largest displacement (mm).
    pub max_at: Pt,
}

/// Result of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct ModalOutcome {
    /// Text report for standard output.
    pub stdout: String,
    /// Lines for standard error: `notice: ...` and `no mass for: ...`.
    pub notices: Vec<String>,
    pub modes: Vec<ModeResult>,
    /// The JSON document (also written with `--json`).
    pub doc: J,
}

fn usage(message: String) -> LayoutError {
    LayoutError {
        code: "E1331",
        message,
        exit: EXIT_USAGE,
    }
}

fn cannot_write(path: &Path, e: &std::io::Error) -> LayoutError {
    LayoutError::input("E1333", format!("cannot write '{}': {e}", path.display()))
}

/// A mounting hole on the board.
struct HoleAt {
    reference: String,
    pos: Pt,
    /// Drill radius in mm: no board material inside.
    drill_r: f64,
    /// Radius of the held ring (pad, screw head) in mm.
    contact_r: f64,
    support: Support,
}

fn is_mounting_hole(fp: &Footprint) -> bool {
    fp.lib_id.contains("MountingHole")
}

fn hole_of(fp: &Footprint, support: Support) -> HoleAt {
    let drill_r = fp.pads.iter().filter_map(|p| p.drill).fold(0.0, f64::max) / 2.0;
    let pad_r = fp
        .pads
        .iter()
        .map(|p| p.size.0.max(p.size.1))
        .fold(0.0, f64::max)
        / 2.0;
    HoleAt {
        reference: fp.reference.clone(),
        pos: fp.pos,
        drill_r,
        contact_r: pad_r.max(drill_r),
        support,
    }
}

/// Run the modal analysis.
pub fn modal(opts: &ModalOptions) -> Result<ModalOutcome, LayoutError> {
    if !(1..=MAX_MODES as i64).contains(&opts.modes) {
        return Err(usage(format!("--modes must be 1..{MAX_MODES}")));
    }
    let p = opts.modes as usize;
    let (board, bytes) = board::read(&opts.board)?;
    let root = sexpr::parse(&String::from_utf8_lossy(&bytes))
        .map_err(|e| LayoutError::input("E0701", e))?;
    let (shape, extras) = outline::read(&root)?;
    let cfg = config::load(opts.config.as_deref(), &opts.board)?;
    let mut notices = Vec::new();

    // Holes: library id or config list (R3).
    for h in &cfg.holes {
        if board.footprint(&h.reference).is_none() {
            return Err(LayoutError::input(
                "E1332",
                format!("mounting hole '{}' not found", h.reference),
            ));
        }
    }
    for m in &cfg.masses {
        if board.footprint(&m.reference).is_none() {
            return Err(LayoutError::input(
                "E1334",
                format!(
                    "invalid config {}:{}: part '{}' not found",
                    cfg.path.display(),
                    m.line,
                    m.reference
                ),
            ));
        }
    }
    let holes: Vec<HoleAt> = board
        .footprints
        .iter()
        .filter_map(|fp| {
            let listed = cfg.holes.iter().find(|h| h.reference == fp.reference);
            match listed {
                Some(h) => Some(hole_of(fp, h.support)),
                None if is_mounting_hole(fp) => Some(hole_of(fp, Support::Pinned)),
                None => None,
            }
        })
        .collect();

    let thickness_mm = match (cfg.thickness_mm, board.thickness_mm) {
        (Some(t), _) => t,
        (None, Some(t)) if t > 0.0 => t,
        _ => {
            notices.push(format!(
                "notice: board has no thickness; {} mm assumed",
                fmt4(DEFAULT_THICKNESS_MM)
            ));
            DEFAULT_THICKNESS_MM
        }
    };
    let mat = Material {
        e: cfg.e_gpa * 1e9,
        nu: cfg.nu,
        rho: cfg.rho_kg_m3,
        h: thickness_mm * 1e-3,
    };

    // Mesh (R2).
    let bb = shape.bbox();
    let size = cfg.element_mm;
    let cells = (bb.width() / size).ceil() * (bb.height() / size).ceil();
    if cells > config::MAX_CELLS as f64 {
        return Err(LayoutError::input(
            "E1335",
            format!(
                "mesh has {cells} cells; raise element_mm (limit {})",
                config::MAX_CELLS
            ),
        ));
    }
    let inside = |x: f64, y: f64| {
        shape.contains((x, y))
            && !holes
                .iter()
                .any(|h| h.drill_r > 0.0 && geom::dist(h.pos, (x, y)) < h.drill_r)
    };
    let grid = Grid::new(bb.min, (bb.width(), bb.height()), size, &inside);
    if grid.cells() == 0 {
        return Err(LayoutError::input(
            "E1335",
            format!(
                "mesh has no elements; element_mm {} is too large for the board",
                fmt4(size)
            ),
        ));
    }
    let mut plate = Plate::new(grid);

    // Supports (R3).
    let bits = |s: Support| match s {
        Support::Fixed => hold::FIXED,
        Support::Pinned => hold::PINNED,
        Support::Free => 0,
    };
    let mut supports_json = Vec::new();
    for h in &holes {
        let mut nodes: Vec<usize> = (0..plate.nodes.len())
            .filter(|&n| geom::dist(plate.pos(n), h.pos) <= h.contact_r + 1e-9)
            .collect();
        if nodes.is_empty() {
            nodes.extend(nearest(&plate, h.pos));
        }
        for &n in &nodes {
            plate.fix[n] |= bits(h.support);
        }
        supports_json.push(J::obj([
            ("ref", J::str(&h.reference)),
            ("support", J::str(h.support.as_str())),
            ("x_mm", J::Num(h.pos.0)),
            ("y_mm", J::Num(h.pos.1)),
            ("nodes", J::count(nodes.len())),
        ]));
    }
    let boundary = plate.boundary();
    let tol = 0.5 * plate.grid.dx.max(plate.grid.dy) + 1e-9;
    let mut clamps_json = Vec::new();
    for c in &cfg.clamps {
        let nodes: Vec<usize> = boundary
            .iter()
            .copied()
            .filter(|&n| seg_dist(plate.pos(n), c.from, c.to) <= tol)
            .collect();
        if nodes.is_empty() {
            notices.push(format!(
                "notice: clamp from ({}, {}) to ({}, {}) mm touches no board edge",
                fmt4(c.from.0),
                fmt4(c.from.1),
                fmt4(c.to.0),
                fmt4(c.to.1)
            ));
        }
        // A pinned edge also holds the rotation along the edge ("hard" simple support):
        // `w = 0` along the edge makes the slope along it 0, as in the Kirchhoff (Navier)
        // solution. Without it the shear-deformable plate gets a boundary layer and 0.9 %
        // lower frequencies (100 x 80 x 1.6 mm, 1.25 mm mesh, 2026-12-11). Only for edges
        // along x or y; a slanted pinned edge holds deflection only.
        let along = if (c.to.1 - c.from.1).abs() <= 1e-9 {
            hold::BX
        } else if (c.to.0 - c.from.0).abs() <= 1e-9 {
            hold::BY
        } else {
            0
        };
        for &n in &nodes {
            plate.fix[n] |= bits(c.support) | along;
        }
        clamps_json.push(J::obj([
            ("from_mm", J::Arr(vec![J::Num(c.from.0), J::Num(c.from.1)])),
            ("to_mm", J::Arr(vec![J::Num(c.to.0), J::Num(c.to.1)])),
            ("support", J::str(c.support.as_str())),
            ("nodes", J::count(nodes.len())),
        ]));
    }
    let supported = plate.fix.iter().any(|f| *f != 0);
    if !supported {
        notices.push(NO_SUPPORT_NOTICE.to_owned());
    }

    // Part masses (R4).
    let board_mass_kg = plate::total_mass(&plate, &mat);
    let mut masses_json = Vec::new();
    let mut no_mass = Vec::new();
    for fp in &board.footprints {
        if holes.iter().any(|h| h.reference == fp.reference) {
            continue;
        }
        let extra = extras.get(&fp.reference);
        let from_cfg = cfg.masses.iter().find(|m| m.reference == fp.reference);
        let (mass_g, source) = match (from_cfg, extra.and_then(|e| e.mass_g.as_deref())) {
            (Some(m), _) => (m.mass_g, "config"),
            (None, Some(text)) => match text.trim().parse::<f64>() {
                Ok(v) if v.is_finite() && v >= 0.0 => (v, "board"),
                _ => {
                    notices.push(format!(
                        "notice: mass_g '{text}' of {} is not a number >= 0",
                        fp.reference
                    ));
                    no_mass.push(fp.reference.clone());
                    continue;
                }
            },
            (None, None) => {
                no_mass.push(fp.reference.clone());
                continue;
            }
        };
        let area = extra
            .and_then(|e| e.courtyard)
            .unwrap_or_else(|| pads_box(fp));
        let mut nodes: Vec<usize> = (0..plate.nodes.len())
            .filter(|&n| in_box(&area, plate.pos(n)))
            .collect();
        if nodes.is_empty() {
            nodes.extend(nearest(&plate, fp.pos));
        }
        let each = mass_g * 1e-3 / nodes.len() as f64;
        for &n in &nodes {
            plate.mass[n] += each;
        }
        if mass_g * 1e-3 > HEAVY_FACTOR * board_mass_kg {
            notices.push(format!(
                "notice: mass of {} ({} g) is more than {} times the board mass ({} g)",
                fp.reference,
                fmt4(mass_g),
                HEAVY_FACTOR,
                fmt4(board_mass_kg * 1e3)
            ));
        }
        masses_json.push(J::obj([
            ("ref", J::str(&fp.reference)),
            ("mass_g", J::Num(mass_g)),
            ("source", J::str(source)),
            ("nodes", J::count(nodes.len())),
        ]));
    }
    if !no_mass.is_empty() {
        notices.push(format!("no mass for: {}", no_mass.join(", ")));
    }
    let total_kg = plate::total_mass(&plate, &mat);

    // Solve.
    let modes = plate::solve(&plate, &mat, p).map_err(|e| match e {
        eigen::EigenError::NoConvergence(n) => LayoutError::input(
            "E1336",
            format!("eigen solver did not converge after {n} iterations"),
        ),
        eigen::EigenError::NotDefinite => LayoutError::input(
            "E1336",
            "eigen solver failed: matrix not positive definite".to_owned(),
        ),
    })?;
    let results: Vec<ModeResult> = modes
        .iter()
        .map(|m| ModeResult {
            frequency_hz: m.frequency_hz(),
            kind: m.kind,
            mass_share: m.mass_share,
            max_at: plate.pos(argmax(m)),
        })
        .collect();

    // Images first, then JSON: a failed image leaves no JSON (E1333).
    let mut png_names = Vec::new();
    if let Some(dir) = &opts.png_dir {
        std::fs::create_dir_all(dir).map_err(|e| cannot_write(dir, &e))?;
        for (k, m) in modes.iter().enumerate() {
            let name = image_name(k + 1);
            let path = dir.join(&name);
            std::fs::write(&path, render(&plate, m)).map_err(|e| cannot_write(&path, &e))?;
            png_names.push(name);
        }
    }

    let has_cfg = !cfg.sha256.is_empty();
    let modes_json: Vec<J> = results
        .iter()
        .enumerate()
        .map(|(k, r)| {
            J::obj([
                ("mode", J::count(k + 1)),
                ("frequency_hz", J::Num(r.frequency_hz)),
                ("kind", J::str(r.kind.as_str())),
                ("effective_mass_share", J::Num(r.mass_share)),
                (
                    "max_deflection",
                    J::obj([("x_mm", J::Num(r.max_at.0)), ("y_mm", J::Num(r.max_at.1))]),
                ),
                ("png", png_names.get(k).map_or(J::Null, |n| J::str(n))),
            ])
        })
        .collect();
    let mut d = BTreeMap::new();
    d.insert("tool".to_owned(), J::str("mech modal"));
    d.insert("board".to_owned(), J::Str(file_name(&opts.board)));
    d.insert("board_sha256".to_owned(), J::Str(sha256::hex(&bytes)));
    d.insert(
        "config".to_owned(),
        if has_cfg {
            J::Str(file_name(&cfg.path))
        } else {
            J::Null
        },
    );
    d.insert(
        "config_sha256".to_owned(),
        if has_cfg {
            J::Str(cfg.sha256.clone())
        } else {
            J::Null
        },
    );
    d.insert("material".to_owned(), material_json(&cfg, thickness_mm));
    d.insert(
        "mesh".to_owned(),
        J::obj([
            ("element_mm", J::Num(size)),
            ("dx_mm", J::Num(plate.grid.dx)),
            ("dy_mm", J::Num(plate.grid.dy)),
            ("elements", J::count(plate.grid.cells())),
            ("nodes", J::count(plate.nodes.len())),
        ]),
    );
    d.insert("supports".to_owned(), J::Arr(supports_json));
    d.insert("clamps".to_owned(), J::Arr(clamps_json));
    d.insert("masses".to_owned(), J::Arr(masses_json));
    d.insert(
        "no_mass".to_owned(),
        J::Arr(no_mass.iter().map(|r| J::str(r)).collect()),
    );
    d.insert("board_mass_g".to_owned(), J::Num(board_mass_kg * 1e3));
    d.insert("total_mass_g".to_owned(), J::Num(total_kg * 1e3));
    d.insert("modes".to_owned(), J::Arr(modes_json));
    d.insert(
        "notices".to_owned(),
        J::Arr(notices.iter().map(|n| J::str(n)).collect()),
    );
    let doc = J::Obj(d);
    if let Some(path) = &opts.json {
        std::fs::write(path, doc.to_text()).map_err(|e| cannot_write(path, &e))?;
    }

    let stdout = text(
        &opts.board,
        &mat,
        thickness_mm,
        &plate,
        board_mass_kg,
        total_kg,
        &results,
    );
    Ok(ModalOutcome {
        stdout,
        notices,
        modes: results,
        doc,
    })
}

fn material_json(cfg: &MechConfig, thickness_mm: f64) -> J {
    J::obj([
        ("e_gpa", J::Num(cfg.e_gpa)),
        ("nu", J::Num(cfg.nu)),
        ("rho_kg_m3", J::Num(cfg.rho_kg_m3)),
        ("thickness_mm", J::Num(thickness_mm)),
    ])
}

fn text(
    board: &Path,
    mat: &Material,
    thickness_mm: f64,
    plate: &Plate,
    board_kg: f64,
    total_kg: f64,
    modes: &[ModeResult],
) -> String {
    let name = file_name(board);
    let mut out = format!("mech modal: {name}\n");
    out.push_str(&format!(
        "material: E {} GPa, nu {}, rho {} kg/m3, thickness {} mm\n",
        fmt4(mat.e * 1e-9),
        fmt4(mat.nu),
        fmt4(mat.rho),
        fmt4(thickness_mm)
    ));
    out.push_str(&format!(
        "mesh: {} elements of {} x {} mm, {} nodes\n",
        plate.grid.cells(),
        fmt4(plate.grid.dx),
        fmt4(plate.grid.dy),
        plate.nodes.len()
    ));
    out.push_str(&format!(
        "mass: board {} g, total {} g\n",
        fmt4(board_kg * 1e3),
        fmt4(total_kg * 1e3)
    ));
    out.push_str("mode  frequency_hz  kind          mass_share  max_deflection_mm\n");
    for (k, m) in modes.iter().enumerate() {
        out.push_str(&format!(
            "{:>4}  {:>12}  {:<12}  {:>10}  ({}, {})\n",
            k + 1,
            fmt4(m.frequency_hz),
            m.kind.as_str(),
            fmt4(m.mass_share),
            fmt4(m.max_at.0),
            fmt4(m.max_at.1)
        ));
    }
    out
}

/// Node of the largest displacement; first one on ties.
fn argmax(m: &Mode) -> usize {
    let mut best = 0;
    for n in 0..m.shape.len() {
        if m.amplitude(n) > m.amplitude(best) {
            best = n;
        }
    }
    best
}

fn nearest(plate: &Plate, p: Pt) -> Option<usize> {
    (0..plate.nodes.len())
        .min_by(|&a, &b| geom::dist(plate.pos(a), p).total_cmp(&geom::dist(plate.pos(b), p)))
}

fn in_box(b: &BBox, p: Pt) -> bool {
    p.0 >= b.min.0 - 1e-9 && p.0 <= b.max.0 + 1e-9 && p.1 >= b.min.1 - 1e-9 && p.1 <= b.max.1 + 1e-9
}

/// Box of the pads of a footprint (no courtyard); the position when it has no pads.
fn pads_box(fp: &Footprint) -> BBox {
    let mut b = BBox::of(fp.pos);
    for p in &fp.pads {
        let r = p.size.0.max(p.size.1) / 2.0;
        b.add((p.pos.0 - r, p.pos.1 - r));
        b.add((p.pos.0 + r, p.pos.1 + r));
    }
    b
}

/// Distance of `p` to the segment `a`-`b`.
fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let l2 = vx * vx + vy * vy;
    let t = if l2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * vx + (p.1 - a.1) * vy) / l2).clamp(0.0, 1.0)
    };
    geom::dist(p, (a.0 + t * vx, a.1 + t * vy))
}

/// Mode shape image: out of plane signed deflection (blue - white - red), in plane the size
/// of the motion (white - red), normalised to the largest value; grey outside the board.
pub fn render(plate: &Plate, mode: &Mode) -> Vec<u8> {
    let g = &plate.grid;
    let (w_mm, h_mm) = (g.dx * g.nx as f64, g.dy * g.ny as f64);
    let s = PNG_PX_PER_MM.min(PNG_MAX_PX / w_mm.max(h_mm));
    let (w, h) = (
        ((w_mm * s).ceil() as usize).max(1),
        ((h_mm * s).ceil() as usize).max(1),
    );
    let value = |n: usize| match mode.kind {
        Kind::OutOfPlane => mode.shape[n].0,
        Kind::InPlane => mode.amplitude(n),
    };
    let max = (0..plate.nodes.len())
        .map(|n| value(n).abs())
        .fold(0.0, f64::max);
    let scale = if max > 0.0 { 1.0 / max } else { 0.0 };
    let mut rgb = Vec::with_capacity(w * h * 3);
    for py in 0..h {
        for px in 0..w {
            let x = (px as f64 + 0.5) / s;
            let y = (py as f64 + 0.5) / s;
            let (fi, fj) = (x / g.dx, y / g.dy);
            let (i, j) = (fi.floor() as usize, fj.floor() as usize);
            if !g.cell(i, j) {
                rgb.extend_from_slice(&[235, 235, 235]);
                continue;
            }
            let (u, v) = (fi - i as f64, fj - j as f64);
            let at = |a: usize, b: usize| plate.node(a, b).map_or(0.0, value);
            let val = (1.0 - u) * (1.0 - v) * at(i, j)
                + u * (1.0 - v) * at(i + 1, j)
                + u * v * at(i + 1, j + 1)
                + (1.0 - u) * v * at(i, j + 1);
            rgb.extend_from_slice(&color((val * scale).clamp(-1.0, 1.0)));
        }
    }
    png::encode_rgb(w, h, &rgb)
}

/// Diverging colour map: -1 blue, 0 white, +1 red.
fn color(t: f64) -> [u8; 3] {
    let (end, a) = if t < 0.0 {
        ([59.0, 76.0, 192.0], -t)
    } else {
        ([180.0, 4.0, 38.0], t)
    };
    let mix = |e: f64| (255.0 + (e - 255.0) * a).round().clamp(0.0, 255.0) as u8;
    [mix(end[0]), mix(end[1]), mix(end[2])]
}

/// Last part of `p` as text; empty when there is none.
fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_distance() {
        assert!((seg_dist((5.0, 3.0), (0.0, 0.0), (10.0, 0.0)) - 3.0).abs() < 1e-12);
        assert!((seg_dist((13.0, 4.0), (0.0, 0.0), (10.0, 0.0)) - 5.0).abs() < 1e-12);
    }

    #[test]
    fn colour_map_ends() {
        assert_eq!(color(0.0), [255, 255, 255]);
        assert_eq!(color(1.0), [180, 4, 38]);
        assert_eq!(color(-1.0), [59, 76, 192]);
    }

    fn part(pads: &[(Pt, Pt, Option<f64>)]) -> Footprint {
        let text = format!(
            "(kicad_pcb (version 20260206) (footprint \"MountingHole:M3\" (at 10 10) {}))",
            pads.iter()
                .map(|(at, size, drill)| format!(
                    "(pad \"1\" thru_hole circle (at {} {}) (size {} {}) {})",
                    at.0,
                    at.1,
                    size.0,
                    size.1,
                    drill.map_or(String::new(), |d| format!("(drill {d})"))
                ))
                .collect::<String>()
        );
        let board = board::parse(text.as_bytes(), Path::new("b")).expect("valid");
        board.footprints[0].clone()
    }

    #[test]
    fn a_hole_touches_the_plate_with_its_largest_pad_or_at_least_the_drill() {
        let fp = part(&[
            ((0.0, 0.0), (6.0, 5.0), Some(3.2)),
            ((0.0, 0.0), (1.0, 1.0), Some(0.5)),
        ]);
        assert!(is_mounting_hole(&fp));
        let h = hole_of(&fp, Support::Fixed);
        assert_eq!((h.drill_r, h.contact_r), (1.6, 3.0));
        // A hole without a land.
        let h = hole_of(&part(&[((0.0, 0.0), (0.0, 0.0), Some(2.0))]), Support::Free);
        assert_eq!((h.drill_r, h.contact_r), (1.0, 1.0));
    }

    #[test]
    fn the_box_of_the_pads_reaches_half_a_pad_beyond_its_centre() {
        let b = pads_box(&part(&[((2.0, 0.0), (1.0, 4.0), None)]));
        // From the part origin (10, 10) to the pad at (12, 10) with half size 2 around it.
        assert_eq!((b.min, b.max), ((10.0, 8.0), (14.0, 12.0)));
        assert!(in_box(&b, (14.0, 12.0)));
        // Just outside each of the four edges.
        for p in [(14.001, 12.0), (9.999, 10.0), (12.0, 7.999), (12.0, 12.001)] {
            assert!(!in_box(&b, p), "{p:?}");
        }
    }
}
