// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `field --freq` (LoHuWiKa#047): high-frequency current from the PEEC model of LoHuWiKa#049, the
//! magnetic near field above the board ([`crate::nearfield`]) and EMC hotspots per frequency:
//! return path interruptions, slot crossings, layer changes without a return via, near-field
//! maxima. Format: `docs/api/layout.md`, tool `field`.

use crate::board::Board;
use crate::config::Config;
use crate::dc::raster::{Grid, NONE};
use crate::geom::{self, Pt};
use crate::json::J;
use crate::nearfield;
use crate::peec::dense::C;
use crate::peec::{self, Dir, Hf, Network, Solved};
use crate::LayoutError;

/// Frequencies of `--freq default` (R1, assumed in the ticket).
pub const DEFAULT_FREQ_HZ: [f64; 4] = [1e3, 1e6, 1e7, 1e8];
/// "Under the trace": copper within this distance of the centre line, mm (R4).
pub const UNDER_MM: f64 = 2.0;
/// A sample of a track is a return path interruption when less than this share of the track
/// current flows back within [`UNDER_MM`] under it `(assumed)`.
pub const RETURN_SHARE: f64 = 0.5;
/// A track sample or via barrel carries signal current from this share of the largest port
/// current on `(assumed)`.
pub const SIGNAL_SHARE: f64 = 0.1;
/// A layer change needs a via of another net within this distance (centre to centre), mm (R4).
pub const RETURN_VIA_MM: f64 = 1.0;

fn no_frequency() -> LayoutError {
    LayoutError::input("E0944", "no frequency given".to_owned())
}

/// Frequencies of `field --freq` (R1): `default` for [`DEFAULT_FREQ_HZ`], otherwise the syntax of
/// `hf` ([`peec::frequencies`], errors E0951, E0952). An empty list is E0944.
///
/// ```
/// use lohuwika_layout::field::emc::frequencies;
/// assert_eq!(frequencies("default").unwrap(), [1e3, 1e6, 1e7, 1e8]);
/// assert_eq!(frequencies("1e7").unwrap(), [1e7]);
/// assert_eq!(frequencies(" , ").unwrap_err().to_string(), "error E0944: no frequency given");
/// ```
pub fn frequencies(text: &str) -> Result<Vec<f64>, LayoutError> {
    let t = text.trim();
    if t.split(',').all(|s| s.trim().is_empty()) {
        return Err(no_frequency());
    }
    if t == "default" {
        return Ok(DEFAULT_FREQ_HZ.to_vec());
    }
    peec::frequencies(t)
}

/// E0943 for a near-field plane at or below the copper (`[field] nearfield_mm`).
pub(crate) fn check_height(mm: f64) -> Result<f64, LayoutError> {
    if mm.is_finite() && mm > 0.0 {
        Ok(mm)
    } else {
        Err(LayoutError::input(
            "E0943",
            "near-field height must be > 0 mm above the copper".to_owned(),
        ))
    }
}

/// Short name of a frequency for the viewer: `DC`, `1 kHz`, `2.5 MHz`.
pub fn label(f: Option<f64>) -> String {
    let Some(f) = f else {
        return "DC".to_owned();
    };
    let (scale, unit) = if f >= 1e9 {
        (1e9, "GHz")
    } else if f >= 1e6 {
        (1e6, "MHz")
    } else if f >= 1e3 {
        (1e3, "kHz")
    } else {
        (1.0, "Hz")
    };
    let s = format!("{:.3}", f / scale);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} {unit}")
}

/// One solution in the view: DC on the PEEC grid or one frequency.
pub struct View {
    /// `None`: DC.
    pub freq: Option<f64>,
    /// Per cell: |J| = sqrt(|Jx|² + |Jy|²) in A/mm² along the direction of the current at its
    /// phase, and that phase in degrees (−90 to 90). Zero in pads, via lands and areas.
    pub jx: Vec<f64>,
    pub jy: Vec<f64>,
    pub phase: Vec<f64>,
    /// |H| in A/m per cell centre of one layer (row by row).
    pub h: Vec<f64>,
    pub j_max: (f64, String, Pt),
    pub h_max: (f64, Pt),
    pub hotspots: Vec<J>,
}

/// Result of the HF part of `field`.
pub struct Emc {
    pub(crate) hf: Hf,
    pub height_mm: f64,
    /// `views[0]` is DC, then one per frequency in the order of `--freq`.
    pub views: Vec<View>,
}

/// Solve and analyse the frequencies `list` (R1, R3, R4).
pub(crate) fn analyse(board: &Board, cfg: &Config, list: &[f64]) -> Result<Emc, LayoutError> {
    let height = check_height(cfg.field.nearfield_mm)?;
    let hf = peec::solve(board, cfg, list)?;
    let all: Vec<(Option<f64>, &Solved)> = std::iter::once((None, &hf.dc))
        .chain(hf.list.iter().zip(&hf.solved).map(|(f, s)| (Some(*f), s)))
        .collect();
    let currents: Vec<&[C]> = all.iter().map(|(_, s)| s.current.as_slice()).collect();
    let maps = nearfield::maps(&hf.net, &currents, height);
    let mut views = Vec::with_capacity(all.len());
    for ((freq, s), h) in all.into_iter().zip(maps) {
        views.push(view(board, &hf.net, freq, s, h));
    }
    Ok(Emc {
        hf,
        height_mm: height,
        views,
    })
}

fn view(board: &Board, net: &Network, freq: Option<f64>, s: &Solved, h: Vec<f64>) -> View {
    let g = &net.grid;
    let density = peec::cell_density(net, &s.current);
    let n = g.cells();
    let (mut jx, mut jy, mut phase) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let mut j_max = (0.0, String::new(), (0.0, 0.0));
    for c in 0..n {
        if !free(net, c) {
            continue;
        }
        let (x, y) = density[c];
        let (v, ph) = polarised(x, y);
        let mag = (x.norm_sqr() + y.norm_sqr()).sqrt();
        let len = (v.0 * v.0 + v.1 * v.1).sqrt();
        if len > 0.0 {
            jx[c] = v.0 / len * mag;
            jy[c] = v.1 / len * mag;
        }
        phase[c] = ph;
        if mag > j_max.0 {
            let (l, ix, iy) = g.split(c);
            j_max = (mag, g.layers[l].clone(), g.centre(ix, iy));
        }
    }
    let mut h_max = (0.0, (0.0, 0.0));
    for (k, v) in h.iter().enumerate() {
        if *v > h_max.0 {
            h_max = (*v, g.centre(k % g.nx, k / g.nx));
        }
    }
    let hotspots = hotspots(board, net, s, &density, &h);
    View {
        freq,
        jx,
        jy,
        phase,
        h,
        j_max,
        h_max,
        hotspots,
    }
}

/// Solved copper cell outside pads, via lands and areas.
fn free(net: &Network, c: usize) -> bool {
    let n = net.cell_node[c];
    n != usize::MAX && net.solved[n] && !net.cell_group[c]
}

/// Direction and phase of a complex vector `(x, y)`: the phase `φ` in (−90°, 90°] at which the
/// real vector `Re(J·e^(−jφ))` is longest, and that vector. `φ = arg(x² + y²) / 2`.
fn polarised(x: C, y: C) -> ((f64, f64), f64) {
    let s = x * x + y * y;
    let phi = if s == C::ZERO {
        0.0
    } else {
        geom::atan2(s.im, s.re) / 2.0
    };
    let (c, sn) = (lohuwika_math::cos(phi), lohuwika_math::sin(phi));
    let v = (x.re * c + x.im * sn, y.re * c + y.im * sn);
    (v, phi * 180.0 / std::f64::consts::PI)
}

/// Largest current of a port at this frequency, A.
fn reference_current(s: &Solved) -> f64 {
    s.ports.iter().map(|p| p.2.abs()).fold(0.0, f64::max)
}

/// Cells of one layer in the slice of width `h` across the track at `p` (direction `t`) whose
/// centre is at most `reach` mm beside the centre line; with their offset across.
fn slice(g: &Grid, p: Pt, t: Pt, reach: f64) -> Vec<(usize, usize, f64)> {
    let r = reach + g.h;
    let (x0, y0) = g.cell_of((p.0 - r, p.1 - r));
    let (x1, y1) = g.cell_of((p.0 + r, p.1 + r));
    let mut out = Vec::new();
    for iy in y0..=y1 {
        for ix in x0..=x1 {
            let q = g.centre(ix, iy);
            let d = (q.0 - p.0, q.1 - p.1);
            let along = d.0 * t.0 + d.1 * t.1;
            let across = -d.0 * t.1 + d.1 * t.0;
            if along >= -g.h / 2.0 && along < g.h / 2.0 && across.abs() <= reach {
                out.push((ix, iy, across));
            }
        }
    }
    out
}

/// Points every `step` mm along the polyline `pts`, at least `margin` from both ends: position and
/// unit direction.
fn samples(pts: &[Pt], step: f64, margin: f64) -> Vec<(Pt, Pt)> {
    let total: f64 = pts.windows(2).map(|w| geom::dist(w[0], w[1])).sum();
    let mut out = Vec::new();
    if total < 2.0 * margin {
        return out;
    }
    let mut s = margin;
    let (mut k, mut start) = (0, 0.0);
    while s <= total - margin + 1e-9 {
        while k + 2 < pts.len() && start + geom::dist(pts[k], pts[k + 1]) < s {
            start += geom::dist(pts[k], pts[k + 1]);
            k += 1;
        }
        let (a, b) = (pts[k], pts[k + 1]);
        let len = geom::dist(a, b);
        if len > 0.0 {
            let t = ((b.0 - a.0) / len, (b.1 - a.1) / len);
            let u = (s - start).clamp(0.0, len);
            out.push(((a.0 + t.0 * u, a.1 + t.1 * u), t));
        }
        s += step;
    }
    out
}

fn net_name(net: &Network, c: usize) -> &str {
    net.nets
        .get(net.cell_net[c] as usize)
        .map_or("", String::as_str)
}

/// Runs of consecutive `true` entries: (first, last).
fn runs(flags: &[bool]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < flags.len() {
        if flags[k] {
            let a = k;
            while k + 1 < flags.len() && flags[k + 1] {
                k += 1;
            }
            out.push((a, k));
        }
        k += 1;
    }
    out
}

fn at(x: Pt) -> [(&'static str, J); 2] {
    [("x_mm", J::Num(x.0)), ("y_mm", J::Num(x.1))]
}

fn object(items: Vec<(&str, J)>) -> J {
    J::Obj(items.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// Hotspots of one solution (R4), in the order: return path, slot crossing, layer change,
/// near field.
fn hotspots(board: &Board, net: &Network, s: &Solved, density: &[(C, C)], h: &[f64]) -> Vec<J> {
    let g = &net.grid;
    let i_ref = reference_current(s);
    let mut returns = Vec::new();
    let mut slots = Vec::new();
    let mut changes = Vec::new();
    if i_ref > 0.0 {
        for t in &board.tracks {
            let Some(lt) = g.layer(&t.layer) else {
                continue;
            };
            let name = t.net.as_deref().unwrap_or("");
            let pts = crate::dc::raster::track_pieces(t.start, t.mid, t.end, g.h / 2.0);
            let smp = samples(&pts, g.h, UNDER_MM);
            if smp.is_empty() {
                continue;
            }
            // Reference layer: the nearest other layer with copper under half the samples.
            let copper = |l: usize, p: Pt| {
                let (ix, iy) = g.cell_of(p);
                net.cell_net[g.index(l, ix, iy)] != NONE
            };
            let reference = (0..g.layers.len())
                .filter(|l| *l != lt)
                .filter(|l| 2 * smp.iter().filter(|(p, _)| copper(*l, *p)).count() >= smp.len())
                .min_by_key(|l| (l.abs_diff(lt), *l));
            let Some(lr) = reference else {
                continue;
            };
            let mut carry = Vec::with_capacity(smp.len());
            let mut under = Vec::with_capacity(smp.len());
            let mut share = Vec::with_capacity(smp.len());
            let mut current = Vec::with_capacity(smp.len());
            for (p, dir) in &smp {
                let along = |c: usize, l: usize| {
                    let (x, y) = density[c];
                    (x * dir.0 + y * dir.1) * (g.h * g.thickness_mm[l])
                };
                let mut i_t = C::ZERO;
                let mut i_r = C::ZERO;
                for l in 0..g.layers.len() {
                    let reach = if l == lt {
                        t.width / 2.0 + g.h / 2.0
                    } else {
                        UNDER_MM
                    };
                    for (ix, iy, across) in slice(g, *p, *dir, reach) {
                        let c = g.index(l, ix, iy);
                        if !free(net, c) {
                            continue;
                        }
                        if l == lt {
                            if across.abs() < reach && net_name(net, c) == name {
                                i_t += along(c, l);
                            }
                        } else {
                            i_r += along(c, l);
                        }
                    }
                }
                let it2 = i_t.norm_sqr();
                carry.push(i_t.abs() >= SIGNAL_SHARE * i_ref);
                under.push(copper(lr, *p));
                // Share of the track current that flows back under it (opposite direction).
                let back = i_r * C::new(i_t.re, -i_t.im);
                share.push(if it2 > 0.0 { -back.re / it2 } else { 0.0 });
                current.push(i_t.abs());
            }
            // Slot crossing: no copper under the track between copper before and after.
            let gaps: Vec<bool> = under.iter().map(|u| !u).collect();
            for (a, b) in runs(&gaps) {
                if a == 0 || b + 1 == smp.len() || !(a..=b).any(|k| carry[k]) {
                    continue;
                }
                let m = (a + b) / 2;
                let p = smp[m].0;
                let before = smp[a - 1].0;
                let (bx, by) = g.cell_of(before);
                let plane = net_name(net, g.index(lr, bx, by)).to_owned();
                let mut items = vec![
                    ("kind", J::str("slot crossing")),
                    ("layer", J::str(&t.layer)),
                    ("net", J::str(name)),
                    ("plane_layer", J::str(&g.layers[lr])),
                    ("plane_net", J::Str(plane)),
                    ("gap_mm", J::Num((b - a + 1) as f64 * g.h)),
                    ("track_current_ma", J::Num(current[m] * 1e3)),
                ];
                items.extend(at(p));
                slots.push(object(items));
            }
            // Return path interruption: copper under the track, but the current does not follow.
            let weak: Vec<bool> = (0..smp.len())
                .map(|k| carry[k] && under[k] && share[k] < RETURN_SHARE)
                .collect();
            for (a, b) in runs(&weak) {
                let m = (a..=b)
                    .min_by(|x, y| share[*x].total_cmp(&share[*y]).then(x.cmp(y)))
                    .unwrap_or(a);
                let mut items = vec![
                    ("kind", J::str("return path")),
                    ("layer", J::str(&t.layer)),
                    ("net", J::str(name)),
                    ("plane_layer", J::str(&g.layers[lr])),
                    ("return_share", J::Num(share[m])),
                    ("length_mm", J::Num((b - a + 1) as f64 * g.h)),
                    ("track_current_ma", J::Num(current[m] * 1e3)),
                ];
                items.extend(at(smp[m].0));
                returns.push(object(items));
            }
        }
        // Layer change: a via barrel with signal current and no via of another net nearby.
        for (vi, v) in board.vias.iter().enumerate() {
            let mut most = 0.0;
            let mut span: Option<(usize, usize)> = None;
            for (seg, i) in net.segments.iter().zip(&s.current) {
                if seg.dir != (Dir::Z { via: vi }) || i.abs() < SIGNAL_SHARE * i_ref {
                    continue;
                }
                most = f64::max(most, i.abs());
                span = Some(match span {
                    Some((a, b)) => (a.min(seg.layer), b.max(seg.layer + 1)),
                    None => (seg.layer, seg.layer + 1),
                });
            }
            let Some((from, to)) = span else {
                continue;
            };
            let own = v.net.as_deref().unwrap_or("");
            let nearest = board
                .vias
                .iter()
                .enumerate()
                .filter(|(k, o)| *k != vi && o.net.as_deref().unwrap_or("") != own)
                .filter(|(_, o)| {
                    let l = crate::dc::via_span(g, &o.layers);
                    l.contains(&from) && l.contains(&to)
                })
                .map(|(_, o)| geom::dist(o.pos, v.pos))
                .fold(f64::INFINITY, f64::min);
            if nearest <= RETURN_VIA_MM {
                continue;
            }
            let mut items = vec![
                ("kind", J::str("layer change")),
                ("via", J::count(vi)),
                ("net", J::str(own)),
                ("from_layer", J::str(&g.layers[from])),
                ("to_layer", J::str(&g.layers[to])),
                ("current_ma", J::Num(most * 1e3)),
                (
                    "nearest_return_via_mm",
                    J::opt_num(nearest.is_finite().then_some(nearest)),
                ),
            ];
            items.extend(at(v.pos));
            changes.push(object(items));
        }
    }
    let spacing = crate::field::TOP_SPACING_MM.max(2.0 * g.h);
    let near = nearfield::maxima(g, h, spacing).into_iter().map(|(p, v)| {
        let mut items = vec![("kind", J::str("near field")), ("h_a_m", J::Num(v))];
        items.extend(at(p));
        object(items)
    });
    returns
        .into_iter()
        .chain(slots)
        .chain(changes)
        .chain(near)
        .collect()
}

/// JSON of the HF part (key `hf` of the results; units mA, A/mm², A/m, degrees, mm).
pub(crate) fn results(e: &Emc) -> J {
    let net = &e.hf.net;
    let g = &net.grid;
    let frequencies = e.views[1..]
        .iter()
        .map(|v| {
            J::obj([
                ("freq_hz", J::opt_num(v.freq)),
                ("max_current_density_a_mm2", J::Num(v.j_max.0)),
                (
                    "max_current_density_at",
                    J::obj([
                        ("layer", J::str(&v.j_max.1)),
                        ("x_mm", J::Num(v.j_max.2 .0)),
                        ("y_mm", J::Num(v.j_max.2 .1)),
                    ]),
                ),
                ("max_h_a_m", J::Num(v.h_max.0)),
                (
                    "max_h_at",
                    J::obj([
                        ("x_mm", J::Num(v.h_max.1 .0)),
                        ("y_mm", J::Num(v.h_max.1 .1)),
                    ]),
                ),
                ("hotspots", J::Arr(v.hotspots.clone())),
            ])
        })
        .collect();
    J::obj([
        (
            "grid",
            J::obj([
                ("peec_grid_mm", J::Num(g.h)),
                ("nx", J::count(g.nx)),
                ("ny", J::count(g.ny)),
                ("segments", J::count(net.segments.len())),
                ("unknowns", J::count(net.count)),
                ("matrix_gb", J::Num(e.hf.bytes / 1e9)),
                ("inductance_condition", J::opt_num(e.hf.cond)),
            ]),
        ),
        ("nearfield_height_mm", J::Num(e.height_mm)),
        ("frequencies", J::Arr(frequencies)),
    ])
}

/// Data of the HF part of the viewer (key `hf` of the view data).
pub(crate) fn viewer_data(e: &Emc) -> J {
    let net = &e.hf.net;
    let g = &net.grid;
    let state: Vec<i32> = (0..g.cells())
        .map(|c| {
            let n = net.cell_node[c];
            if net.cell_net[c] == NONE {
                -1
            } else if n == usize::MAX || !net.solved[n] {
                0
            } else if net.cell_group[c] {
                2
            } else {
                1
            }
        })
        .collect();
    let f32s = |v: &[f64]| J::Str(super::b64_f32(v.iter().copied()));
    let views = e
        .views
        .iter()
        .map(|v| {
            J::obj([
                ("label", J::Str(label(v.freq))),
                ("freq_hz", J::opt_num(v.freq)),
                ("jx", f32s(&v.jx)),
                ("jy", f32s(&v.jy)),
                ("ph", f32s(&v.phase)),
                ("hmap", f32s(&v.h)),
                ("j_max", J::Num(v.j_max.0)),
                ("h_max", J::Num(v.h_max.0)),
                ("hotspots", J::Arr(v.hotspots.clone())),
            ])
        })
        .collect();
    J::obj([
        (
            "origin",
            J::Arr(vec![J::Num(g.origin.0), J::Num(g.origin.1)]),
        ),
        ("h", J::Num(g.h)),
        ("nx", J::count(g.nx)),
        ("ny", J::count(g.ny)),
        ("height_mm", J::Num(e.height_mm)),
        ("state", J::Str(super::b64_i32(state.into_iter()))),
        ("views", J::Arr(views)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_name_the_unit() {
        assert_eq!(label(None), "DC");
        assert_eq!(label(Some(1e3)), "1 kHz");
        assert_eq!(label(Some(2.5e6)), "2.5 MHz");
        assert_eq!(label(Some(1e8)), "100 MHz");
        assert_eq!(label(Some(0.001)), "0.001 Hz");
        assert_eq!(label(Some(3e9)), "3 GHz");
    }

    #[test]
    fn phase_of_a_linear_vector_and_its_direction() {
        // J = (1, 1) · e^(j 30°): phase 30°, direction 45°.
        let r = (30f64).to_radians();
        let e = C::new(lohuwika_math::cos(r), lohuwika_math::sin(r));
        let (v, ph) = polarised(e, e);
        assert!((ph - 30.0).abs() < 1e-9, "{ph}");
        assert!(
            (v.0 - 1.0).abs() < 1e-9 && (v.1 - 1.0).abs() < 1e-9,
            "{v:?}"
        );
        // Against the axis at 150°: same phase 150 - 180 = -30°, direction reversed.
        let r = (150f64).to_radians();
        let e = C::new(lohuwika_math::cos(r), lohuwika_math::sin(r));
        let (v, ph) = polarised(e, C::ZERO);
        assert!((ph + 30.0).abs() < 1e-9, "{ph}");
        assert!((v.0 + 1.0).abs() < 1e-9 && v.1.abs() < 1e-12, "{v:?}");
    }

    #[test]
    fn samples_keep_the_margin() {
        let s = samples(&[(0.0, 0.0), (10.0, 0.0)], 1.0, 2.0);
        let x: Vec<f64> = s.iter().map(|(p, _)| p.0).collect();
        assert_eq!(x, [2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
        assert!(samples(&[(0.0, 0.0), (3.0, 0.0)], 1.0, 2.0).is_empty());
    }

    #[test]
    fn runs_of_flags() {
        assert_eq!(
            runs(&[true, true, false, true, false, false, true]),
            [(0, 1), (3, 3), (6, 6)]
        );
        assert!(runs(&[false, false]).is_empty());
    }
}
