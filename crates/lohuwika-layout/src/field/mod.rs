// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `field`: current flow on the board as vector field, hotspots, interactive viewer
//! (LoHuWiKa#046). Uses the solution of `dc` (LoHuWiKa#036). Format: `docs/api/layout.md`.

pub mod emc;

use std::path::Path;

use crate::board::Board;
use crate::config::{Config, FieldConfig};
use crate::dc::raster::{self, NONE};
use crate::dc::{self, Solution};
use crate::geom::Pt;
use crate::json::J;
use crate::png;
use crate::{Direction, LayoutError, ToolOutput};

/// Most entries per hotspot list (R5).
pub const TOP: usize = 10;
/// Smallest distance between two entries of the density list, mm (assumed: else the
/// list holds 10 cells of one spot).
pub const TOP_SPACING_MM: f64 = 1.0;
/// Drill size the via limit is given for, mm (R5).
pub const VIA_LIMIT_DRILL_MM: f64 = 0.3;
/// HTML size above which a warning is given (R8).
pub const VIEW_WARN_BYTES: usize = 50_000_000;
/// Seeds of the streamlines from one pad or via in the viewer (spread by current).
pub const STREAMLINES: usize = 64;

const VIEWER_HTML: &str = include_str!("viewer.html");
const VIEWER_JS: &str = include_str!("viewer.js");

/// One point of a hotspot list.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub layer: String,
    pub at: Pt,
    pub density: f64,
    pub net: String,
    /// Necks: median density of the net (A/mm²).
    pub median: f64,
}

/// One via above its current limit.
#[derive(Clone, Debug, PartialEq)]
pub struct ViaLoad {
    pub index: usize,
    pub at: Pt,
    pub drill_mm: f64,
    pub current_a: f64,
    pub limit_a: f64,
    pub net: String,
}

/// Field analysis on top of a `dc` solution.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub ref_net: Option<String>,
    /// Voltage that shows as 0 mV, V.
    pub ref_voltage: f64,
    /// Name of what gave the reference: `net <n>` or `sink <n>`.
    pub ref_from: String,
    /// Per layer: carries current.
    pub layer_current: Vec<bool>,
    pub top: Vec<Spot>,
    pub vias: Vec<ViaLoad>,
    pub necks: Vec<Spot>,
    pub necks_total: usize,
    pub warnings: Vec<String>,
}

fn field_error(code: &'static str, message: String) -> LayoutError {
    LayoutError::input(code, message)
}

/// Reference voltage: lowest solved voltage of `ref_net`, else the first sink (R2).
fn reference(s: &Solution, ref_net: Option<&str>) -> Result<(f64, String), LayoutError> {
    let Some(net) = ref_net else {
        let sink = s.ports.iter().find(|p| !p.source).expect("dc has a sink");
        return Ok((sink.voltage_v, format!("sink {}", sink.name)));
    };
    let Some(id) = s.nets.iter().position(|n| n == net) else {
        return Err(field_error(
            "E0940",
            format!("reference net '{net}' not found"),
        ));
    };
    let low = (0..s.voltage.len())
        .filter(|&c| s.cell_net[c] == id as u32 && !s.voltage[c].is_nan())
        .map(|c| s.voltage[c])
        .min_by(f64::total_cmp);
    match low {
        Some(v) => Ok((v, format!("net {net}"))),
        None => Err(field_error(
            "E0941",
            format!("reference net '{net}' carries no current (no path to a sink)"),
        )),
    }
}

/// Free solved copper cell with its density.
fn free(s: &Solution, c: usize) -> Option<f64> {
    let d = s.density[c];
    (s.cell_group[c] == NONE && !d.is_nan() && !s.voltage[c].is_nan()).then_some(d)
}

fn net_name(s: &Solution, c: usize) -> String {
    s.nets
        .get(s.cell_net[c] as usize)
        .cloned()
        .unwrap_or_default()
}

/// Median of the free cells of every net that carry current (density > 0).
fn medians(s: &Solution) -> Vec<f64> {
    let mut per: Vec<Vec<f64>> = vec![Vec::new(); s.nets.len()];
    for c in 0..s.density.len() {
        if let Some(d) = free(s, c) {
            if d > 0.0 {
                per[s.cell_net[c] as usize].push(d);
            }
        }
    }
    per.into_iter()
        .map(|mut v| {
            if v.is_empty() {
                return f64::NAN;
            }
            v.sort_by(f64::total_cmp);
            let n = v.len();
            if n % 2 == 1 {
                v[n / 2]
            } else {
                (v[n / 2 - 1] + v[n / 2]) / 2.0
            }
        })
        .collect()
}

/// Analyse the field of `s` (R2, R5).
pub fn analyse(board: &Board, s: &Solution, cfg: &FieldConfig) -> Result<Field, LayoutError> {
    let g = &s.grid;
    let (ref_voltage, ref_from) = reference(s, cfg.ref_net.as_deref())?;
    let spot = |c: usize, median: f64| {
        let (l, ix, iy) = g.split(c);
        Spot {
            layer: g.layers[l].clone(),
            at: g.centre(ix, iy),
            density: s.density[c],
            net: net_name(s, c),
            median,
        }
    };

    // Layers with current.
    let mut layer_current = vec![false; g.layers.len()];
    for c in 0..s.density.len() {
        if free(s, c).is_some_and(|d| d > 0.0) {
            layer_current[g.split(c).0] = true;
        }
    }
    let warnings: Vec<String> = g
        .layers
        .iter()
        .zip(&layer_current)
        .filter(|(_, has)| !**has)
        .map(|(l, _)| format!("no current on {l}"))
        .collect();

    // Top densities, at least TOP_SPACING_MM apart on one layer.
    let mut order: Vec<usize> = (0..s.density.len())
        .filter(|&c| free(s, c).is_some_and(|d| d > 0.0))
        .collect();
    order.sort_by(|&a, &b| s.density[b].total_cmp(&s.density[a]).then(a.cmp(&b)));
    let spacing = TOP_SPACING_MM.max(2.0 * g.h);
    let mut top: Vec<Spot> = Vec::new();
    for &c in &order {
        if top.len() == TOP {
            break;
        }
        let p = spot(c, f64::NAN);
        if top
            .iter()
            .all(|t| t.layer != p.layer || crate::geom::dist(t.at, p.at) >= spacing)
        {
            top.push(p);
        }
    }

    // Vias above their limit.
    let mut vias = Vec::new();
    for (vi, &most) in s.via_current.iter().enumerate() {
        let v = &board.vias[vi];
        let limit = cfg.via_limit_a * v.drill / VIA_LIMIT_DRILL_MM;
        if most > limit {
            vias.push(ViaLoad {
                index: vi,
                at: v.pos,
                drill_mm: v.drill,
                current_a: most,
                limit_a: limit,
                net: v.net.clone().unwrap_or_default(),
            });
        }
    }
    vias.sort_by(|a, b| {
        b.current_a
            .total_cmp(&a.current_a)
            .then(a.index.cmp(&b.index))
    });

    // Necks: connected cells above neck_factor x median of their net.
    let med = medians(s);
    let above = |c: usize| {
        free(s, c).is_some_and(|d| {
            let m = med[s.cell_net[c] as usize];
            !m.is_nan() && d > cfg.neck_factor * m
        })
    };
    let mut seen = vec![false; s.density.len()];
    let mut necks: Vec<Spot> = Vec::new();
    for c0 in 0..s.density.len() {
        if seen[c0] || !above(c0) {
            continue;
        }
        let mut best = c0;
        let mut stack = vec![c0];
        seen[c0] = true;
        while let Some(c) = stack.pop() {
            if s.density[c] > s.density[best] || (s.density[c] == s.density[best] && c < best) {
                best = c;
            }
            let (l, ix, iy) = g.split(c);
            let mut next = Vec::with_capacity(4);
            if ix > 0 {
                next.push(g.index(l, ix - 1, iy));
            }
            if ix + 1 < g.nx {
                next.push(g.index(l, ix + 1, iy));
            }
            if iy > 0 {
                next.push(g.index(l, ix, iy - 1));
            }
            if iy + 1 < g.ny {
                next.push(g.index(l, ix, iy + 1));
            }
            for d in next {
                if !seen[d] && above(d) && s.cell_net[d] == s.cell_net[c] {
                    seen[d] = true;
                    stack.push(d);
                }
            }
        }
        necks.push(spot(best, med[s.cell_net[best] as usize]));
    }
    necks.sort_by(|a, b| {
        b.density
            .total_cmp(&a.density)
            .then(a.layer.cmp(&b.layer))
            .then(a.at.0.total_cmp(&b.at.0))
            .then(a.at.1.total_cmp(&b.at.1))
    });
    let necks_total = necks.len();
    necks.truncate(TOP);

    Ok(Field {
        ref_net: cfg.ref_net.clone(),
        ref_voltage,
        ref_from,
        layer_current,
        top,
        vias,
        necks,
        necks_total,
        warnings,
    })
}

/// Values of `field` with a direction for `--compare`.
pub fn direction(key: &str) -> Direction {
    match key {
        "density_a_mm2" | "current_a" | "necks_total" => Direction::Lower,
        _ => Direction::None,
    }
}

fn spot_json(p: &Spot, neck: bool) -> J {
    let mut items = vec![
        ("layer", J::str(&p.layer)),
        ("x_mm", J::Num(p.at.0)),
        ("y_mm", J::Num(p.at.1)),
        ("density_a_mm2", J::Num(p.density)),
        ("net", J::str(&p.net)),
    ];
    if neck {
        items.push(("net_median_a_mm2", J::Num(p.median)));
    }
    J::Obj(items.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// JSON results of `field` (units: A, mV, A/mm², mm).
pub fn results(s: &Solution, f: &Field) -> ToolOutput {
    // Pads or areas with current, largest first.
    let currents = |area: bool| {
        let mut list: Vec<&dc::Group> = s
            .groups
            .iter()
            .filter(|g| {
                g.area == area && g.via.is_none() && g.cells > 0 && g.current_a.abs() > 1e-9
            })
            .collect();
        list.sort_by(|a, b| dc::by_abs_current(a.current_a, &a.name, b.current_a, &b.name));
        let item = |g: &&dc::Group| {
            J::obj([
                ("name", J::str(&g.name)),
                ("current_a", J::Num(g.current_a)),
            ])
        };
        J::Arr(list.iter().map(item).collect())
    };
    let results = J::obj([
        (
            "reference",
            J::obj([
                ("from", J::str(&f.ref_from)),
                ("voltage_mv", J::Num(f.ref_voltage * 1e3)),
            ]),
        ),
        (
            "layers",
            J::Arr(
                s.grid
                    .layers
                    .iter()
                    .zip(&f.layer_current)
                    .map(|(l, has)| J::obj([("name", J::str(l)), ("current", J::Bool(*has))]))
                    .collect(),
            ),
        ),
        ("pads", currents(false)),
        ("areas", currents(true)),
        (
            "hotspots",
            J::obj([
                (
                    "density",
                    J::Arr(f.top.iter().map(|p| spot_json(p, false)).collect()),
                ),
                (
                    "vias",
                    J::Arr(
                        f.vias
                            .iter()
                            .map(|v| {
                                J::obj([
                                    ("via", J::count(v.index)),
                                    ("x_mm", J::Num(v.at.0)),
                                    ("y_mm", J::Num(v.at.1)),
                                    ("drill_mm", J::Num(v.drill_mm)),
                                    ("current_a", J::Num(v.current_a)),
                                    ("limit_a", J::Num(v.limit_a)),
                                    ("net", J::str(&v.net)),
                                ])
                            })
                            .collect(),
                    ),
                ),
                (
                    "necks",
                    J::Arr(f.necks.iter().map(|p| spot_json(p, true)).collect()),
                ),
                ("necks_total", J::count(f.necks_total)),
            ]),
        ),
        ("max_current_density_a_mm2", J::Num(s.max_density.0)),
    ]);
    let mut warnings = s.warnings.clone();
    warnings.extend(f.warnings.iter().cloned());
    ToolOutput {
        results,
        findings: Vec::new(),
        warnings,
    }
}

/// Run the tool: solve with `dc`, analyse, with `--freq` also the HF part (LoHuWiKa#047), write
/// `--view` and `--png-dir`. All results exist before a file is written.
pub fn run(
    board: &Board,
    cfg: &Config,
    ref_net: Option<&str>,
    view: Option<&Path>,
    png_dir: Option<&Path>,
    freq: Option<&str>,
) -> Result<ToolOutput, LayoutError> {
    let list = freq.map(emc::frequencies).transpose()?;
    if list.is_some() {
        emc::check_height(cfg.field.nearfield_mm)?;
    }
    let s = dc::solve(board, &cfg.dc, None)?;
    let mut fc = cfg.field.clone();
    if let Some(n) = ref_net {
        fc.ref_net = Some(n.to_owned());
    }
    let f = analyse(board, &s, &fc)?;
    let hf = list.map(|l| emc::analyse(board, cfg, &l)).transpose()?;
    let mut out = results(&s, &f);
    if let Some(e) = &hf {
        if let J::Obj(m) = &mut out.results {
            m.insert("hf".to_owned(), emc::results(e));
        }
        out.warnings.extend(e.hf.warnings.iter().cloned());
    }
    if let Some(p) = view {
        let html = page(board, &s, &f, hf.as_ref(), None);
        out.warnings.extend(size_warning(html.len()));
        write_file(p, html.as_bytes())?;
    }
    if let Some(dir) = png_dir {
        std::fs::create_dir_all(dir)
            .map_err(|e| field_error("E0942", format!("cannot write '{}': {e}", dir.display())))?;
        for (l, name) in s.grid.layers.iter().enumerate() {
            write_file(&dir.join(format!("{name}.png")), &layer_png(&s, &f, l))?;
        }
    }
    Ok(out)
}

/// R8: warning for a view above [`VIEW_WARN_BYTES`]; no hard stop.
pub fn size_warning(bytes: usize) -> Option<String> {
    (bytes > VIEW_WARN_BYTES).then(|| {
        format!(
            "view has {} MB, more than {} MB; raise grid_mm for a smaller file",
            bytes / 1_000_000,
            VIEW_WARN_BYTES / 1_000_000
        )
    })
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), LayoutError> {
    dc::write_coded(path, bytes, "E0942")
}

/// Blue (low), white, red (high) for 0 to 1.
pub fn potential_colour(x: f64) -> [u8; 3] {
    let x = x.clamp(0.0, 1.0);
    let (r, g, b) = if x < 0.5 {
        let t = x * 2.0;
        (40.0 + 215.0 * t, 90.0 + 165.0 * t, 220.0 + 35.0 * t)
    } else {
        let t = (x - 0.5) * 2.0;
        (255.0, 255.0 - 175.0 * t, 255.0 - 205.0 * t)
    };
    [r.round() as u8, g.round() as u8, b.round() as u8]
}

/// Voltage range of solved cells relative to the reference, mV.
fn range_mv(s: &Solution, f: &Field) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for v in s.voltage.iter().filter(|v| !v.is_nan()) {
        let mv = (v - f.ref_voltage) * 1e3;
        lo = lo.min(mv);
        hi = hi.max(mv);
    }
    if lo > hi {
        (0.0, 0.0)
    } else {
        (lo, hi)
    }
}

/// `--png-dir <dir>`: one image per layer (R6). Pixels per cell so that the long side is
/// about 1600 px (1 to 8). Grey: no copper; dark grey: pads, vias, areas; blue to red:
/// potential; black arrows: current density every 16 px, length by |J| / largest |J|.
pub fn layer_png(s: &Solution, f: &Field, l: usize) -> Vec<u8> {
    let g = &s.grid;
    let k = (1600 / g.nx.max(g.ny)).clamp(1, 8);
    let (w, h) = (g.nx * k, g.ny * k);
    let mut rgb = vec![0u8; w * h * 3];
    let (lo, hi) = range_mv(s, f);
    for iy in 0..g.ny {
        for ix in 0..g.nx {
            let c = g.index(l, ix, iy);
            let px = if s.cell_net[c] == NONE {
                [200, 200, 200]
            } else if s.voltage[c].is_nan() {
                [150, 150, 150]
            } else if s.cell_group[c] != NONE {
                [70, 70, 70]
            } else {
                let mv = (s.voltage[c] - f.ref_voltage) * 1e3;
                potential_colour(if hi > lo { (mv - lo) / (hi - lo) } else { 0.5 })
            };
            for dy in 0..k {
                for dx in 0..k {
                    let p = ((iy * k + dy) * w + ix * k + dx) * 3;
                    rgb[p..p + 3].copy_from_slice(&px);
                }
            }
        }
    }
    let max = s.max_density.0;
    let step = (16 / k).max(1);
    if max > 0.0 {
        for iy in (step / 2..g.ny).step_by(step) {
            for ix in (step / 2..g.nx).step_by(step) {
                let c = g.index(l, ix, iy);
                let d = s.density[c];
                if s.cell_group[c] != NONE || d.is_nan() || d <= 0.0 || s.voltage[c].is_nan() {
                    continue;
                }
                let len = (step * k) as f64 * 0.9 * (d / max).sqrt();
                let (ux, uy) = (s.jx[c] / d, s.jy[c] / d);
                let x0 = (ix * k) as f64 + k as f64 / 2.0;
                let y0 = (iy * k) as f64 + k as f64 / 2.0;
                arrow(&mut rgb, w, h, (x0, y0), (ux, uy), len);
            }
        }
    }
    png::encode_rgb(w, h, &rgb)
}

/// Draw an arrow from `p` along unit vector `u` (pixel axes) with length `len` px.
fn arrow(rgb: &mut [u8], w: usize, h: usize, p: (f64, f64), u: (f64, f64), len: f64) {
    let tip = (p.0 + u.0 * len, p.1 + u.1 * len);
    let head = (len * 0.35).max(1.5);
    // Head: two strokes back from the tip, 30° off the shaft (cos, sin of 30°).
    let (c, s) = (0.866_025_403_784_438_6, 0.5);
    let back = (-u.0, -u.1);
    let left = (back.0 * c - back.1 * s, back.0 * s + back.1 * c);
    let right = (back.0 * c + back.1 * s, -back.0 * s + back.1 * c);
    line(rgb, w, h, p, tip);
    line(
        rgb,
        w,
        h,
        tip,
        (tip.0 + left.0 * head, tip.1 + left.1 * head),
    );
    line(
        rgb,
        w,
        h,
        tip,
        (tip.0 + right.0 * head, tip.1 + right.1 * head),
    );
}

fn line(rgb: &mut [u8], w: usize, h: usize, a: (f64, f64), b: (f64, f64)) {
    let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil() as usize).max(1);
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let x = (a.0 + (b.0 - a.0) * t).floor();
        let y = (a.1 + (b.1 - a.1) * t).floor();
        if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h {
            let p = ((y as usize) * w + x as usize) * 3;
            rgb[p..p + 3].copy_from_slice(&[0, 0, 0]);
        }
    }
}

/// Little-endian f32 values as base64.
pub(crate) fn b64_f32(v: impl Iterator<Item = f64>) -> String {
    let mut bytes = Vec::new();
    for x in v {
        bytes.extend_from_slice(&(x as f32).to_le_bytes());
    }
    base64(&bytes)
}

fn b64_i32(v: impl Iterator<Item = i32>) -> String {
    let mut bytes = Vec::new();
    for x in v {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    base64(&bytes)
}

/// Standard base64 with padding.
pub fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for ch in bytes.chunks(3) {
        let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(A[(n >> 18) as usize & 63] as char);
        out.push(A[(n >> 12) as usize & 63] as char);
        out.push(if ch.len() > 1 {
            A[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if ch.len() > 2 {
            A[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn num(x: f64) -> J {
    J::Num(x)
}

/// Data of the viewer as one JSON object.
fn viewer_data(
    board: &Board,
    s: &Solution,
    f: &Field,
    hf: Option<&emc::Emc>,
    thermal: Option<J>,
) -> J {
    let g = &s.grid;
    let rel_mv = |v: f64| {
        if v.is_nan() {
            f64::NAN
        } else {
            (v - f.ref_voltage) * 1e3
        }
    };
    let id = |x: u32| if x == NONE { -1 } else { x as i32 };
    // Tracks as straight pieces (arcs split at most half a cell long).
    let mut tracks = Vec::new();
    for t in &board.tracks {
        let Some(l) = g.layer(&t.layer) else { continue };
        let pts = raster::track_pieces(t.start, t.mid, t.end, g.h / 2.0);
        for w in pts.windows(2) {
            tracks.push(J::Arr(vec![
                J::count(l),
                num(w[0].0),
                num(w[0].1),
                num(w[1].0),
                num(w[1].1),
                num(t.width),
            ]));
        }
    }
    let zones = board
        .zones
        .iter()
        .filter(|z| !z.rule_area)
        .flat_map(|z| {
            raster::resolve_layers(g, &z.layers).into_iter().map(|l| {
                J::obj([
                    ("layer", J::count(l)),
                    ("net", J::str(z.net.as_deref().unwrap_or(""))),
                    (
                        "points",
                        J::Arr(
                            z.outline
                                .iter()
                                .flat_map(|p| [num(p.0), num(p.1)])
                                .collect(),
                        ),
                    ),
                ])
            })
        })
        .collect();
    let vias = board
        .vias
        .iter()
        .map(|v| {
            J::obj([
                ("x", num(v.pos.0)),
                ("y", num(v.pos.1)),
                ("drill", num(v.drill)),
                ("size", num(v.size)),
            ])
        })
        .collect();
    let groups = s
        .groups
        .iter()
        .map(|gr| {
            J::obj([
                ("name", J::str(&gr.name)),
                ("via", gr.via.map_or(J::Null, J::count)),
                ("layer", gr.layer.map_or(J::Null, J::count)),
                ("current_a", J::Num(gr.current_a)),
            ])
        })
        .collect();
    let (lo, hi) = range_mv(s, f);
    let outline = board.outline.map_or(J::Null, |o| {
        J::Arr(vec![num(o.min.0), num(o.min.1), num(o.max.0), num(o.max.1)])
    });
    let mut data = J::obj([
        ("format", J::str("lohuwika-field-view")),
        ("version", J::Int(1)),
        ("origin", J::Arr(vec![num(g.origin.0), num(g.origin.1)])),
        ("h", num(g.h)),
        ("nx", J::count(g.nx)),
        ("ny", J::count(g.ny)),
        (
            "layers",
            J::Arr(g.layers.iter().map(|l| J::str(l)).collect()),
        ),
        (
            "layer_current",
            J::Arr(f.layer_current.iter().map(|b| J::Bool(*b)).collect()),
        ),
        (
            "thickness_mm",
            J::Arr(g.thickness_mm.iter().map(|t| num(*t)).collect()),
        ),
        ("ref", J::str(&f.ref_from)),
        ("v_min_mv", num(lo)),
        ("v_max_mv", num(hi)),
        ("j_max", num(s.max_density.0)),
        ("streamlines", J::count(STREAMLINES)),
        ("v", J::Str(b64_f32(s.voltage.iter().map(|v| rel_mv(*v))))),
        ("jx", J::Str(b64_f32(s.jx.iter().copied()))),
        ("jy", J::Str(b64_f32(s.jy.iter().copied()))),
        ("net", J::Str(b64_i32(s.cell_net.iter().map(|x| id(*x))))),
        (
            "group",
            J::Str(b64_i32(s.cell_group.iter().map(|x| id(*x)))),
        ),
        ("nets", J::Arr(s.nets.iter().map(|n| J::str(n)).collect())),
        ("groups", J::Arr(groups)),
        ("vias", J::Arr(vias)),
        ("tracks", J::Arr(tracks)),
        ("zones", J::Arr(zones)),
        ("outline", outline),
        ("thermal", thermal.unwrap_or(J::Null)),
    ]);
    if let (Some(e), J::Obj(m)) = (hf, &mut data) {
        m.insert("hf".to_owned(), emc::viewer_data(e));
    }
    data
}

/// The self-contained HTML viewer (R1). No network: a content security policy forbids
/// every request; script, style and data are inline. `thermal`: temperatures over time of the tool
/// `thermal` (LoHuWiKa#037).
pub fn viewer(board: &Board, s: &Solution, f: &Field, thermal: Option<J>) -> String {
    page(board, s, f, None, thermal)
}

/// [`viewer`] with the HF part of `--freq` (LoHuWiKa#047): frequency selector, DC toggle, near field.
pub fn page(
    board: &Board,
    s: &Solution,
    f: &Field,
    hf: Option<&emc::Emc>,
    thermal: Option<J>,
) -> String {
    let data = viewer_data(board, s, f, hf, thermal).to_text();
    // `</` cannot end the script element early inside JSON strings.
    let data = data.replace("</", "<\\/");
    VIEWER_HTML
        .replace("/*LOHUWIKA_SCRIPT*/", VIEWER_JS)
        .replace("/*LOHUWIKA_DATA*/", data.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc_4648_examples() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn size_warning_above_50_mb_only() {
        assert_eq!(size_warning(VIEW_WARN_BYTES), None);
        assert_eq!(
            size_warning(73_400_000).as_deref(),
            Some("view has 73 MB, more than 50 MB; raise grid_mm for a smaller file")
        );
    }

    #[test]
    fn potential_colour_runs_blue_white_red() {
        assert_eq!(potential_colour(0.0), [40, 90, 220]);
        assert_eq!(potential_colour(0.5), [255, 255, 255]);
        assert_eq!(potential_colour(1.0), [255, 80, 50]);
        assert_eq!(potential_colour(-1.0), potential_colour(0.0));
    }
}
