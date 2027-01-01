// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Magnetic near field above the board (LoHuWiKa#047 R3), as seen by a near-field probe.
//!
//! Quasi-static Biot-Savart over the straight segments of the PEEC model of LoHuWiKa#049: each
//! segment is a filament on its centre line with the current of the segment. The closed formula of
//! a finite straight conductor gives its field; the field of all segments is the sum of the
//! complex phasors. Format: `docs/api/layout.md`, tool `field`.

use crate::dc::raster::Grid;
use crate::geom::{self, Pt};
use crate::peec::dense::C;
use crate::peec::{Dir, Network};

/// Default height of the field plane above the top copper surface, mm (R3).
pub const HEIGHT_MM: f64 = 1.0;
/// Most near-field maxima per frequency (R4).
pub const TOP: usize = 10;
/// Local maxima below this share of the largest |H| of the plane are not listed `(assumed)`.
pub const MIN_SHARE: f64 = 0.01;

/// Field `H` in A/m at `p` of 1 A that flows along the straight segment from `a` to `b`.
/// Points in mm, any right-handed axes. Zero on the segment itself.
///
/// With `u = a − p`, `v = b − p`: `H = 1/(4π) · (|u| + |v|) / (|u||v| (|u||v| + u·v)) · u × v`.
///
/// ```
/// use lohuwika_layout::nearfield::segment_h;
/// // 20 mm along x, 1 mm below the point above its middle.
/// let h = segment_h([-10.0, 0.0, 1.0], [10.0, 0.0, 1.0], [0.0, 0.0, 0.0]);
/// let want = 1e3 / (4.0 * std::f64::consts::PI * 1.0) * 2.0 * 10.0 / 101f64.sqrt();
/// assert!((h[1].abs() - want).abs() < 1e-9 * want);
/// assert_eq!((h[0], h[2]), (0.0, 0.0));
/// ```
pub fn segment_h(a: [f64; 3], b: [f64; 3], p: [f64; 3]) -> [f64; 3] {
    let u = [a[0] - p[0], a[1] - p[1], a[2] - p[2]];
    let v = [b[0] - p[0], b[1] - p[1], b[2] - p[2]];
    let nu = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    let nv = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let dot = u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let den = nu * nv * (nu * nv + dot);
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    // On the segment (or a point at one end): no finite field, left out.
    let scale = (nu + nv) * (nu + nv);
    if den.is_nan() || den <= 1e-30 * scale * scale {
        return [0.0; 3];
    }
    // mm⁻¹ to m⁻¹.
    let k = 1e3 / (4.0 * std::f64::consts::PI) * (nu + nv) / den;
    [k * cross[0], k * cross[1], k * cross[2]]
}

/// Ends of a segment in mm: x, y of the board and z down into the board (right-handed).
fn ends(net: &Network, s: &crate::peec::Segment) -> ([f64; 3], [f64; 3]) {
    let g = &net.grid;
    let z = net.depth[s.layer] * 1e3;
    match s.dir {
        Dir::X => {
            let (a, b) = (g.centre(s.ix, s.iy), g.centre(s.ix + 1, s.iy));
            ([a.0, a.1, z], [b.0, b.1, z])
        }
        Dir::Y => {
            let (a, b) = (g.centre(s.ix, s.iy), g.centre(s.ix, s.iy + 1));
            ([a.0, a.1, z], [b.0, b.1, z])
        }
        Dir::Z { .. } => ([s.at.0, s.at.1, s.z.0 * 1e3], [s.at.0, s.at.1, s.z.1 * 1e3]),
    }
}

/// Depth of the field plane in mm (negative: above the board): `height` above the top surface
/// of the first copper layer, whose centre is at its depth.
pub(crate) fn plane_z(net: &Network, height: f64) -> f64 {
    net.depth[0] * 1e3 - net.thickness[0] * 1e3 / 2.0 - height
}

/// |H| in A/m at every cell centre of the grid at `height` mm above the copper, for every list
/// of segment currents in `currents` (one per frequency). `|H| = sqrt(|Hx|² + |Hy|² + |Hz|²)`
/// of the phasors (peak values, as the currents).
pub(crate) fn maps(net: &Network, currents: &[&[C]], height: f64) -> Vec<Vec<f64>> {
    let g = &net.grid;
    let z = plane_z(net, height);
    let segs: Vec<([f64; 3], [f64; 3], usize)> = net
        .segments
        .iter()
        .enumerate()
        .filter(|(k, _)| currents.iter().any(|c| c[*k] != C::ZERO))
        .map(|(k, s)| {
            let (a, b) = ends(net, s);
            (a, b, k)
        })
        .collect();
    let n = currents.len();
    let mut out = vec![vec![0.0; g.nx * g.ny]; n];
    let mut acc = vec![[C::ZERO; 3]; n];
    for iy in 0..g.ny {
        for ix in 0..g.nx {
            let c = g.centre(ix, iy);
            let p = [c.0, c.1, z];
            acc.iter_mut().for_each(|a| *a = [C::ZERO; 3]);
            for (a, b, k) in &segs {
                let h = segment_h(*a, *b, p);
                for (f, cur) in currents.iter().enumerate() {
                    let i = cur[*k];
                    for d in 0..3 {
                        acc[f][d] += i * h[d];
                    }
                }
            }
            for f in 0..n {
                let h = acc[f];
                out[f][iy * g.nx + ix] =
                    (h[0].norm_sqr() + h[1].norm_sqr() + h[2].norm_sqr()).sqrt();
            }
        }
    }
    out
}

/// Local maxima of a map (R4): points inside the border that are above all 8 neighbours (ties go
/// to the lower index), at least [`MIN_SHARE`] of the largest value, at least `spacing` mm apart;
/// largest first, at most [`TOP`].
pub(crate) fn maxima(g: &Grid, map: &[f64], spacing: f64) -> Vec<(Pt, f64)> {
    let top = map.iter().copied().fold(0.0, f64::max);
    if top.is_nan() || top <= 0.0 {
        return Vec::new();
    }
    let mut found = Vec::new();
    for iy in 1..g.ny.saturating_sub(1) {
        for ix in 1..g.nx.saturating_sub(1) {
            let k = iy * g.nx + ix;
            let v = map[k];
            if v < MIN_SHARE * top {
                continue;
            }
            let mut peak = true;
            for (dx, dy) in [
                (-1i64, -1i64),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ] {
                let q = ((iy as i64 + dy) as usize) * g.nx + (ix as i64 + dx) as usize;
                if map[q] > v || (map[q] == v && q < k) {
                    peak = false;
                    break;
                }
            }
            if peak {
                found.push((k, v));
            }
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut out: Vec<(Pt, f64)> = Vec::new();
    for (k, v) in found {
        if out.len() == TOP {
            break;
        }
        let p = g.centre(k % g.nx, k / g.nx);
        if out.iter().all(|(q, _)| geom::dist(*q, p) >= spacing) {
            out.push((p, v));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Field of a long wire from many short pieces equals the closed form of one piece.
    #[test]
    fn pieces_add_up_to_the_whole_segment() {
        let p = [0.3, 0.0, -1.0];
        let whole = segment_h([-10.0, 0.5, 0.0], [10.0, 0.5, 0.0], p);
        let mut sum = [0.0; 3];
        for k in 0..40 {
            let x0 = -10.0 + 0.5 * k as f64;
            let h = segment_h([x0, 0.5, 0.0], [x0 + 0.5, 0.5, 0.0], p);
            for d in 0..3 {
                sum[d] += h[d];
            }
        }
        for d in 0..3 {
            assert!((sum[d] - whole[d]).abs() <= 1e-12 * whole[1].abs().max(1.0));
        }
    }

    #[test]
    fn point_on_the_segment_gives_no_field() {
        assert_eq!(
            segment_h([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, 0.0, 0.0]),
            [0.0; 3]
        );
        // On the line beyond an end: no field either (cross product 0).
        assert_eq!(
            segment_h([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]),
            [0.0; 3]
        );
    }

    #[test]
    fn maxima_are_apart_and_inside() {
        let g = Grid {
            origin: (0.0, 0.0),
            h: 1.0,
            nx: 7,
            ny: 3,
            layers: vec!["F.Cu".to_owned()],
            thickness_mm: vec![0.035],
        };
        // Peaks at (1, 1) and (4, 1); the border value 9 is not a peak.
        let map = [
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 9.0, //
            0.0, 5.0, 1.0, 0.0, 4.0, 0.0, 0.0, //
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ];
        let m = maxima(&g, &map, 1.0);
        assert_eq!(m, vec![((1.5, 1.5), 5.0), ((4.5, 1.5), 4.0)]);
        assert_eq!(maxima(&g, &map, 3.5), vec![((1.5, 1.5), 5.0)]);
        assert!(maxima(&g, &[0.0; 21], 1.0).is_empty());
    }
}
