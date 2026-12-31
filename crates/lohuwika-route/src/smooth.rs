// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! 45 degree smoothing (R4) and conversion of grid paths to tracks and vias.
//!
//! A run of a path on one layer is pulled taut: from each corner, the farthest later corner
//! that a two-piece octilinear line (diagonal then straight, or straight then diagonal)
//! reaches through free cells replaces the cells in between. End points of every path
//! (branch points of the tree, targets, vias) stay where they are.

use std::collections::BTreeSet;

use lohuwika_layout::geom::Pt;

use crate::grid::allowed;
use crate::model::{Item, Kind};
use crate::router::{via_cells, Occupancy, Path, RoutedNet, Setup};
use crate::shape::Shape;

/// Cells `(j, i)` of a two-piece octilinear line from `a` to `b`, both ends included.
fn octi(a: (i32, i32), b: (i32, i32), diag_first: bool) -> Vec<(i32, i32)> {
    let (dj, di) = (b.0 - a.0, b.1 - a.1);
    let (sj, si) = (dj.signum(), di.signum());
    let d = dj.abs().min(di.abs());
    let straight = dj.abs().max(di.abs()) - d;
    let (stj, sti) = if dj.abs() > di.abs() {
        (sj, 0)
    } else {
        (0, si)
    };
    let mut v = vec![a];
    let mut p = a;
    let mut go = |n: i32, step: (i32, i32), v: &mut Vec<(i32, i32)>| {
        for _ in 0..n {
            p = (p.0 + step.0, p.1 + step.1);
            v.push(p);
        }
    };
    if diag_first {
        go(d, (sj, si), &mut v);
        go(straight, (stj, sti), &mut v);
    } else {
        go(straight, (stj, sti), &mut v);
        go(d, (sj, si), &mut v);
    }
    v
}

/// Indices of direction changes in a run of cells (first and last included).
fn corners(cells: &[(i32, i32)]) -> Vec<usize> {
    let mut v = vec![0];
    for k in 1..cells.len().saturating_sub(1) {
        let d1 = (cells[k].0 - cells[k - 1].0, cells[k].1 - cells[k - 1].1);
        let d2 = (cells[k + 1].0 - cells[k].0, cells[k + 1].1 - cells[k].1);
        if d1 != d2 {
            v.push(k);
        }
    }
    if cells.len() > 1 {
        v.push(cells.len() - 1);
    }
    v
}

/// Smooth all routes in net order. `occ` holds all routes and is kept up to date.
pub fn smooth(s: &Setup, routes: &mut [RoutedNet], occ: &mut Occupancy) {
    let n = s.cells();
    let nx = s.grid.nx;
    for k in 0..routes.len() {
        if routes[k].paths.is_empty() {
            continue;
        }
        let ns = &s.nets[k];
        let net = ns.net;
        occ.stamp(s, k, &routes[k], false);
        let fixed: BTreeSet<u32> = routes[k]
            .paths
            .iter()
            .flat_map(|p| [p.states[0], *p.states.last().unwrap_or(&p.states[0])])
            .collect();
        let smap = &s.maps.track[ns.tp];
        let free = |lr: usize, c: (i32, i32)| -> bool {
            if c.0 < 0 || c.1 < 0 || c.0 as usize >= s.grid.ny || c.1 as usize >= nx {
                return false;
            }
            let x = lr * n + c.0 as usize * nx + c.1 as usize;
            allowed(smap[x], net) && occ.track[ns.tp][x] == 0
        };
        let mut new_paths = Vec::new();
        for path in &routes[k].paths {
            let mut out: Vec<u32> = Vec::new();
            let mut start = 0;
            let st = &path.states;
            while start < st.len() {
                let lr = st[start] as usize / n;
                let mut end = start;
                while end + 1 < st.len() && st[end + 1] as usize / n == lr {
                    end += 1;
                }
                let cells: Vec<(i32, i32)> = st[start..=end]
                    .iter()
                    .map(|&x| {
                        let c = x as usize % n;
                        ((c / nx) as i32, (c % nx) as i32)
                    })
                    .collect();
                let must: Vec<bool> = st[start..=end].iter().map(|x| fixed.contains(x)).collect();
                let cs = corners(&cells);
                let mut res: Vec<(i32, i32)> = vec![cells[0]];
                let mut a = 0;
                while a + 1 < cs.len() {
                    let mut next = a + 1;
                    let mut piece = cells[cs[a]..=cs[a + 1]].to_vec();
                    for b in (a + 2..cs.len()).rev() {
                        if must[cs[a] + 1..cs[b]].iter().any(|m| *m) {
                            continue;
                        }
                        let found = [true, false].iter().find_map(|&df| {
                            let line = octi(cells[cs[a]], cells[cs[b]], df);
                            line.iter().all(|&c| free(lr, c)).then_some(line)
                        });
                        if let Some(line) = found {
                            next = b;
                            piece = line;
                            break;
                        }
                    }
                    res.extend_from_slice(&piece[1..]);
                    a = next;
                }
                out.extend(
                    res.iter()
                        .map(|&(j, i)| (lr * n + j as usize * nx + i as usize) as u32),
                );
                start = end + 1;
            }
            new_paths.push(Path {
                states: out,
                zone_end: path.zone_end,
            });
        }
        routes[k].paths = new_paths;
        occ.stamp(s, k, &routes[k], true);
    }
}

/// A track to write.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackOut {
    pub a: Pt,
    pub b: Pt,
    pub width: f64,
    pub layer: usize,
    pub net: usize,
}

/// A through via to write.
#[derive(Clone, Debug, PartialEq)]
pub struct ViaOut {
    pub at: Pt,
    pub size: f64,
    pub drill: f64,
    pub net: usize,
}

impl TrackOut {
    pub fn shape(&self) -> Shape {
        Shape::Capsule {
            a: self.a,
            b: self.b,
            r: self.width / 2.0,
        }
    }

    /// The track as copper of the board.
    pub fn item(&self) -> Item {
        let shape = self.shape();
        Item {
            net: Some(self.net),
            layers: 1 << self.layer,
            core: shape.clone(),
            shape,
            clearance: 0.0,
            kind: Kind::Track,
            label: String::new(),
        }
    }
}

impl ViaOut {
    pub fn shape(&self) -> Shape {
        Shape::disc(self.at, self.size / 2.0)
    }
}

/// Tracks (collinear cells merged) and vias of the routes, in net and path order.
pub fn geometry(
    s: &Setup,
    routes: &[RoutedNet],
    widths: &[(f64, f64, f64)],
) -> (Vec<TrackOut>, Vec<ViaOut>) {
    let n = s.cells();
    let mut tracks = Vec::new();
    let mut vias = Vec::new();
    for (k, r) in routes.iter().enumerate() {
        let ns = &s.nets[k];
        let (w, vd, vdr) = widths[k];
        let mut seen_vias = BTreeSet::new();
        for path in &r.paths {
            let st = &path.states;
            let mut start = 0;
            while start < st.len() {
                let lr = st[start] as usize / n;
                let mut end = start;
                while end + 1 < st.len() && st[end + 1] as usize / n == lr {
                    end += 1;
                }
                let cells: Vec<usize> = st[start..=end].iter().map(|&x| x as usize % n).collect();
                let pts: Vec<(i32, i32)> = cells
                    .iter()
                    .map(|&c| ((c / s.grid.nx) as i32, (c % s.grid.nx) as i32))
                    .collect();
                let cs = corners(&pts);
                for w2 in cs.windows(2) {
                    let (a, b) = (cells[w2[0]], cells[w2[1]]);
                    if a != b {
                        tracks.push(TrackOut {
                            a: s.grid.centre(a),
                            b: s.grid.centre(b),
                            width: w,
                            layer: s.route_layers[lr],
                            net: ns.net,
                        });
                    }
                }
                start = end + 1;
            }
            for c in via_cells(path, n) {
                if seen_vias.insert(c) {
                    vias.push(ViaOut {
                        at: s.grid.centre(c),
                        size: vd,
                        drill: vdr,
                        net: ns.net,
                    });
                }
            }
        }
    }
    (tracks, vias)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn octilinear_lines() {
        let l = octi((0, 0), (2, 5), true);
        assert_eq!(l, vec![(0, 0), (1, 1), (2, 2), (2, 3), (2, 4), (2, 5)]);
        let l = octi((0, 0), (2, 5), false);
        assert_eq!(l, vec![(0, 0), (0, 1), (0, 2), (0, 3), (1, 4), (2, 5)]);
        assert_eq!(octi((3, 3), (3, 3), true), vec![(3, 3)]);
    }

    #[test]
    fn corners_of_a_staircase() {
        let cells = [(0, 0), (0, 1), (1, 2), (1, 3), (1, 4)];
        assert_eq!(corners(&cells), vec![0, 1, 2, 4]);
        assert_eq!(corners(&[(0, 0)]), vec![0]);
    }

    #[test]
    fn a_line_up_and_left_ends_at_its_target() {
        // 1 diagonal and 2 vertical steps towards smaller j and i.
        let l = octi((3, 1), (0, 0), true);
        assert_eq!(l, vec![(3, 1), (2, 0), (1, 0), (0, 0)]);
    }

    #[test]
    fn a_straight_run_has_no_inner_corner() {
        assert_eq!(corners(&[(0, 0), (0, 1), (0, 2), (0, 3)]), vec![0, 3]);
    }
}
