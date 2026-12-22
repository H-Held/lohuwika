// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `dc --ipc-check` (LoHuWiKa#068): width of every track against IPC-2221 with the current
//! that [`super::solve`] found in it.

use super::raster::{self, NONE};
use super::{sigma, Solution};
use crate::board::{Board, Track};
use crate::geom::{self, Pt};
use crate::ipc2221::{area_mm2, K_INNER, K_OUTER};
use crate::json::{fmt4, J};
use crate::ToolOutput;

/// Default temperature rise in K.
pub const DEFAULT_DELTA_T: f64 = 10.0;

/// One checked track segment.
#[derive(Clone, Debug, PartialEq)]
pub struct Checked {
    pub net: String,
    pub layer: String,
    /// Place of the cut: the segment centre, or the next place without pad, via and area.
    pub at: Pt,
    /// Amount of the current through the cut.
    pub current_a: f64,
    pub required_mm: f64,
    pub actual_mm: f64,
}

impl Checked {
    pub fn ok(&self) -> bool {
        self.actual_mm >= self.required_mm
    }
}

/// Points of `pts` at the length `at` from its start, and the direction there.
fn point_at(pts: &[Pt], at: f64) -> Option<(Pt, Pt)> {
    let mut left = at;
    for s in pts.windows(2) {
        let d = geom::dist(s[0], s[1]);
        if d > 0.0 && left <= d {
            let u = ((s[1].0 - s[0].0) / d, (s[1].1 - s[0].1) / d);
            return Some(((s[0].0 + left * u.0, s[0].1 + left * u.1), u));
        }
        left -= d;
    }
    None
}

/// Current across the track at `m`, direction `u`: sum over the cell faces between the cells
/// before and after the cut, so the cut loses no current at any angle. `None` when a pad, via
/// land or area covers a part of it (ideal conductors, no flow known) or nothing is solved.
fn current(
    s: &Solution,
    layer: usize,
    net: u32,
    m: Pt,
    u: Pt,
    width: f64,
    t_c: f64,
) -> Option<f64> {
    let g = &s.grid;
    // Half a cell diagonal: the cells under the centre line belong to the track too.
    let half = (width / 2.0).max(g.h * std::f64::consts::FRAC_1_SQRT_2);
    let r = half + 2.0 * g.h;
    let (x0, x1, y0, y1) = g.range((m.0 - r, m.1 - r), (m.0 + r, m.1 + r))?;
    // Side of the cut for a cell of the track, `None` for others.
    let side = |ix: usize, iy: usize| -> Option<bool> {
        let c = g.centre(ix, iy);
        let (dx, dy) = (c.0 - m.0, c.1 - m.1);
        let across = (dy * u.0 - dx * u.1).abs();
        let inside = across <= half && s.cell_net[g.index(layer, ix, iy)] == net;
        inside.then_some(dx * u.0 + dy * u.1 >= 0.0)
    };
    let sheet = sigma(t_c) * g.thickness_mm[layer] * 1e-3;
    let mut sum = 0.0;
    let mut faces = 0;
    for iy in y0..=y1 {
        for ix in x0..=x1 {
            let Some(a) = side(ix, iy) else { continue };
            let c = g.index(layer, ix, iy);
            let right = (ix < x1).then_some((ix + 1, iy));
            let down = (iy < y1).then_some((ix, iy + 1));
            for (jx, jy) in [right, down].into_iter().flatten() {
                let d = g.index(layer, jx, jy);
                if side(jx, jy).map_or(true, |b| b == a) {
                    continue;
                }
                if s.cell_group[c] != NONE || s.cell_group[d] != NONE {
                    return None;
                }
                let f = sheet * (s.voltage[c] - s.voltage[d]);
                if f.is_nan() {
                    return None;
                }
                sum += if a { -f } else { f };
                faces += 1;
            }
        }
    }
    (faces > 0).then_some(sum.abs())
}

/// Every track segment on solved copper, worst (required to actual width) first, and the
/// number of segments that pads, vias and areas cover completely. The copper has one
/// temperature `t_c`, as in [`super::run`].
pub fn check(board: &Board, s: &Solution, delta_t: f64, t_c: f64) -> (Vec<Checked>, usize) {
    let g = &s.grid;
    let solved = |net: u32| {
        let known = |c: usize| s.cell_net[c] == net && !s.voltage[c].is_nan();
        (0..g.cells()).any(known)
    };
    let nets: Vec<bool> = (0..s.nets.len()).map(|n| solved(n as u32)).collect();
    let mut out = Vec::new();
    let mut covered = 0;
    let one = |t: &Track| -> Option<Option<Checked>> {
        let layer = g.layer(&t.layer)?;
        let name = t.net.as_deref()?;
        let net = s.nets.iter().position(|n| n == name).filter(|n| nets[*n])?;
        let pts = raster::track_pieces(t.start, t.mid, t.end, g.h / 2.0);
        let length: f64 = pts.windows(2).map(|p| geom::dist(p[0], p[1])).sum();
        if length <= 0.0 {
            return None;
        }
        // From the centre outwards, one cell at a time.
        let steps = (length / 2.0 / g.h).floor() as usize;
        let places = std::iter::once(0.0)
            .chain((1..=steps).flat_map(|k| [k as f64 * g.h, -(k as f64) * g.h]));
        let found = places
            .filter_map(|d| point_at(&pts, length / 2.0 + d))
            .find_map(|(m, u)| current(s, layer, net as u32, m, u, t.width, t_c).map(|i| (m, i)));
        let Some((at, current_a)) = found else {
            return Some(None);
        };
        let outer = layer == 0 || layer + 1 == g.layers.len();
        let k = if outer { K_OUTER } else { K_INNER };
        Some(Some(Checked {
            net: name.to_owned(),
            layer: t.layer.clone(),
            at,
            current_a,
            required_mm: area_mm2(k, delta_t, current_a) / g.thickness_mm[layer],
            actual_mm: t.width,
        }))
    };
    for t in &board.tracks {
        match one(t) {
            Some(Some(c)) => out.push(c),
            Some(None) => covered += 1,
            None => {}
        }
    }
    let ratio = |c: &Checked| c.required_mm / c.actual_mm;
    out.sort_by(|a, b| {
        ratio(b)
            .total_cmp(&ratio(a))
            .then(a.net.cmp(&b.net))
            .then(a.layer.cmp(&b.layer))
            .then(a.at.0.total_cmp(&b.at.0))
            .then(a.at.1.total_cmp(&b.at.1))
    });
    (out, covered)
}

/// Add the check to the answer of `dc`: `results.ipc_check`, findings, warnings.
pub fn add(out: &mut ToolOutput, board: &Board, s: &Solution, delta_t: f64, t_c: f64) {
    let (list, covered) = check(board, s, delta_t, t_c);
    if board.copper_layers().any(|l| l.thickness_mm.is_none()) {
        out.warnings
            .push("no copper thickness in stack-up: 35 µm assumed".to_owned());
    }
    if covered > 0 {
        out.warnings.push(format!(
            "{covered} tracks lie completely in pads, vias or areas; not checked"
        ));
    }
    for c in list.iter().filter(|c| !c.ok()) {
        let message = format!(
            "track {} {} at ({}, {}): {} A needs {} mm (IPC-2221, ΔT {delta_t} K), has {} mm",
            c.net,
            c.layer,
            fmt4(c.at.0),
            fmt4(c.at.1),
            fmt4(c.current_a),
            fmt4(c.required_mm),
            fmt4(c.actual_mm)
        );
        out.findings.push(J::obj([
            ("kind", J::str("ipc2221_width")),
            ("item", J::Str(format!("{} {}", c.net, c.layer))),
            ("message", J::Str(message)),
        ]));
    }
    let entry = |c: &Checked| {
        J::obj([
            ("net", J::str(&c.net)),
            ("layer", J::str(&c.layer)),
            ("x_mm", J::Num(c.at.0)),
            ("y_mm", J::Num(c.at.1)),
            ("current_a", J::Num(c.current_a)),
            ("required_mm", J::Num(c.required_mm)),
            ("actual_mm", J::Num(c.actual_mm)),
            ("ok", J::Bool(c.ok())),
        ])
    };
    if let J::Obj(m) = &mut out.results {
        m.insert(
            "ipc_check".to_owned(),
            J::Arr(list.iter().map(entry).collect()),
        );
    }
}
