// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! PathFinder (negotiated congestion) after Henry's prototype (ticket folder, `reference/`):
//! A* per net on the grid, all nets of a batch in parallel against the same occupancy; an
//! occupied cell costs `(1 + history) * (1 + present * occupancy)`; conflicts raise the
//! history until no net overlaps another.
//!
//! Deterministic for any thread count (R7): batches have a fixed size, every net of a batch
//! routes against the occupancy without the batch, results are committed in batch order.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtOrd};

use crate::grid::{self, allowed, Grid, Probe, StaticMaps};
use crate::model::{Kind, Problem};
use crate::shape;

/// Nets per batch. Fixed, so the result does not depend on `--threads` (R7).
pub const BATCH: usize = 16;
/// History added to a conflict cell per pass (prototype value).
const HIST_STEP: f32 = 0.6;
/// History spread to the cells within 3 cells of a conflict, in total (prototype value).
const HIST_SPREAD: f32 = 0.4 * 8.0;
/// Present-occupancy factor of pass 1, growth per pass, limit (prototype values).
pub const PRES_START: f32 = 0.5;
const PRES_GROWTH: f32 = 1.3;
const PRES_MAX: f32 = 30.0;
/// Every 4th pass routes all nets again, not only the conflicting ones (prototype).
const FULL_PASS_EVERY: usize = 4;
/// Cost of a via in mm of track.
pub const VIA_COST_MM: f64 = 1.5;

const NONE: u32 = u32::MAX;

/// One connection of a net: route-layer states `lr * cells + cell` from a branch point of the
/// tree to a target; `zone_end`: ends with a via into the net's plane zone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    pub states: Vec<u32>,
    pub zone_end: bool,
}

/// Route of one net: its connections and the groups it could not reach.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoutedNet {
    pub paths: Vec<Path>,
    pub unreachable: Vec<String>,
}

/// A set of target cells of a net (pads joined by existing copper).
#[derive(Clone, Debug)]
pub struct Group {
    pub states: Vec<u32>,
    pub label: String,
    /// Cell box `(i0, i1, j0, j1)`.
    pub bbox: (usize, usize, usize, usize),
}

/// Stamp offsets `(dj, di)` around track cells and around via cells.
pub type Stamp = (Vec<(i32, i32)>, Vec<(i32, i32)>);

/// Per routed net: groups, probes, stamp discs.
pub struct NetSetup {
    pub net: usize,
    pub name: String,
    pub tp: usize,
    pub vp: usize,
    pub groups: Vec<Group>,
    /// Groups without a usable cell.
    pub dead: Vec<String>,
    /// Cells where a via reaches the net's plane zone.
    pub zone: Option<Vec<bool>>,
    /// Stamp offsets per track probe: (track cells, via cells).
    pub tstamp: Vec<Stamp>,
    /// Stamp offsets per via probe: (track cells, via cells).
    pub vstamp: Vec<Stamp>,
    /// Hole distance between two own vias, in cells squared (same-net hole to hole).
    pub via_gap2: f64,
    /// Place in `[route] order` (LoHuWiKa#108). Such a net is routed once, before the nets
    /// without one, and keeps its route; the other nets go around it.
    pub priority: Option<usize>,
}

/// Immutable routing data.
pub struct Setup {
    pub grid: Grid,
    pub route_layers: Vec<usize>,
    pub track_probes: Vec<Probe>,
    pub via_probes: Vec<Probe>,
    pub maps: StaticMaps,
    pub nets: Vec<NetSetup>,
    pub via_cost: f32,
}

impl Setup {
    pub fn cells(&self) -> usize {
        self.grid.cells()
    }

    pub fn nr(&self) -> usize {
        self.route_layers.len()
    }

    /// Bytes held by the grid maps (static owners, occupancy, history), for the memory
    /// report (R8).
    pub fn grid_bytes(&self, threads: usize) -> usize {
        let n = self.cells();
        let nr = self.nr();
        let stat = (self.track_probes.len() * nr * n + self.via_probes.len() * n) * 2;
        let occ = stat;
        let hist = nr * n * 4;
        let search = threads.max(1) * (nr * n + 1) * (4 + 4 + 2);
        stat + occ + hist + search
    }
}

fn dedup_probe(list: &mut Vec<Probe>, p: Probe) -> usize {
    if let Some(k) = list.iter().position(|q| *q == p) {
        return k;
    }
    list.push(p);
    list.len() - 1
}

/// Union-find root.
fn root(parent: &mut [usize], mut k: usize) -> usize {
    while parent[k] != k {
        parent[k] = parent[parent[k]];
        k = parent[k];
    }
    k
}

/// Build the routing setup for the nets in `selected` (problem net indices).
pub fn setup(p: &Problem, g: f64, selected: &[usize]) -> Setup {
    let grid = Grid::new(p.bbox, g);
    let n = grid.cells();
    let route_layers: Vec<usize> = (0..p.layers.len()).filter(|&l| p.layers[l].route).collect();
    let mut track_probes = Vec::new();
    let mut via_probes = Vec::new();
    let mut probe_of = Vec::new();
    for &k in selected {
        let r = &p.nets[k].rule;
        let tp = dedup_probe(
            &mut track_probes,
            Probe {
                half: r.track_width / 2.0,
                clearance: r.clearance,
                via: false,
                drill: 0.0,
            },
        );
        let vp = dedup_probe(
            &mut via_probes,
            Probe {
                half: r.via_diameter / 2.0,
                clearance: r.clearance,
                via: true,
                drill: r.via_drill / 2.0,
            },
        );
        probe_of.push((tp, vp));
    }
    let maps = grid::build_static(p, &grid, &route_layers, &track_probes, &via_probes);
    let h2h = p.rules.hole_to_hole;
    let mut nets = Vec::new();
    for (si, &k) in selected.iter().enumerate() {
        let (tp, vp) = probe_of[si];
        let net = &p.nets[k];
        let r = &net.rule;
        let half_t = r.track_width / 2.0;
        let half_v = r.via_diameter / 2.0;
        let stamp = |pr: &Probe| {
            let clr = pr.clearance.max(r.clearance);
            let ht = pr.half + clr + half_t;
            let mut hv = pr.half + clr + half_v;
            if pr.via {
                hv = hv.max(pr.drill + h2h + r.via_drill / 2.0);
            }
            (
                grid.disc(ht + grid::margin(g, ht)),
                grid.disc(hv + grid::margin(g, hv)),
            )
        };
        let tstamp = track_probes.iter().map(stamp).collect();
        let vstamp = via_probes.iter().map(stamp).collect();
        // Plane zones of this net.
        let zones: Vec<_> = p.zones.iter().filter(|z| z.net == k).collect();
        let zone = if zones.is_empty() {
            None
        } else {
            let mut m = vec![false; n];
            let inset = half_v + r.clearance;
            let inset = inset + grid::margin(g, inset);
            for z in &zones {
                let zc = grid::zone_cells(&grid, &z.pts, inset);
                for c in 0..n {
                    if zc[c] && allowed(maps.via[vp][c], k) {
                        m[c] = true;
                    }
                }
            }
            Some(m)
        };
        // Groups: items joined by contact on a common layer.
        let items = &net.items;
        let mut parent: Vec<usize> = (0..items.len()).collect();
        for a in 0..items.len() {
            for b in a + 1..items.len() {
                let (x, y) = (&p.items[items[a]], &p.items[items[b]]);
                if x.layers & y.layers != 0 && x.shape.dist_to(&y.shape) <= 1e-6 {
                    let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                    if ra != rb {
                        parent[ra.max(rb)] = ra.min(rb);
                    }
                }
            }
        }
        let mut groups = Vec::new();
        let mut dead = Vec::new();
        for gi in 0..items.len() {
            if root(&mut parent, gi) != gi {
                continue;
            }
            let members: Vec<usize> = (0..items.len())
                .filter(|&m| root(&mut parent, m) == gi)
                .map(|m| items[m])
                .collect();
            // Connected to the plane already (through-hole pad or via inside the zone).
            let on_zone = zones.iter().any(|z| {
                members.iter().any(|&m| {
                    let it = &p.items[m];
                    let (lo, hi) = it.shape.bbox();
                    let c = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
                    it.layers & (1 << z.layer) != 0 && shape::inside(c, &z.pts)
                })
            });
            let mut labels: Vec<&str> = members
                .iter()
                .filter(|&&m| p.items[m].kind == Kind::Pad)
                .map(|&m| p.items[m].label.as_str())
                .collect();
            labels.sort_unstable();
            labels.dedup();
            let label = if labels.is_empty() {
                format!("{} copper", net.name)
            } else {
                labels.join("+")
            };
            if on_zone {
                continue;
            }
            let mut states = Vec::new();
            for &m in &members {
                let it = &p.items[m];
                for (lr, &l) in route_layers.iter().enumerate() {
                    if it.layers & (1 << l) == 0 {
                        continue;
                    }
                    grid.cover(&it.core, 0.0, |c| {
                        if allowed(maps.track[tp][lr * n + c], k) {
                            states.push((lr * n + c) as u32);
                        }
                    });
                }
            }
            states.sort_unstable();
            states.dedup();
            if states.is_empty() {
                dead.push(label);
                continue;
            }
            let mut bb = (usize::MAX, 0, usize::MAX, 0);
            for &s in &states {
                let c = s as usize % n;
                let (j, i) = (c / grid.nx, c % grid.nx);
                bb = (bb.0.min(i), bb.1.max(i), bb.2.min(j), bb.3.max(j));
            }
            groups.push(Group {
                states,
                label,
                bbox: bb,
            });
        }
        // One piece of copper: the net is whole (LoHuWiKa#108).
        if groups.is_empty() && dead.len() == 1 && zones.is_empty() {
            dead.clear();
        }
        let gap = r.via_drill + h2h;
        let gap = (gap + grid::margin(g, gap)) / g;
        nets.push(NetSetup {
            net: k,
            name: net.name.clone(),
            tp,
            vp,
            groups,
            dead,
            zone,
            tstamp,
            vstamp,
            via_gap2: gap * gap,
            priority: None,
        });
    }
    let via_cost = (VIA_COST_MM / g) as f32;
    Setup {
        grid,
        route_layers,
        track_probes,
        via_probes,
        maps,
        nets,
        via_cost,
    }
}

/// Shared occupancy: how many routed nets come too close to a cell, per probe.
#[derive(Clone)]
pub struct Occupancy {
    pub track: Vec<Vec<u16>>,
    pub via: Vec<Vec<u16>>,
    mark: Vec<bool>,
    mark2: Vec<bool>,
    list: Vec<u32>,
}

/// Squared distance of two cells, in cells.
fn cells_apart2(a: usize, b: usize, nx: usize) -> f64 {
    let dj = (a / nx) as f64 - (b / nx) as f64;
    let di = (a % nx) as f64 - (b % nx) as f64;
    dj * dj + di * di
}

/// Via cells of a path: cells where the layer changes, and the end cell of a zone via.
pub fn via_cells(path: &Path, n: usize) -> Vec<usize> {
    let mut v = Vec::new();
    for w in path.states.windows(2) {
        if w[0] as usize % n == w[1] as usize % n && w[0] != w[1] {
            v.push(w[0] as usize % n);
        }
    }
    if path.zone_end {
        if let Some(&s) = path.states.last() {
            v.push(s as usize % n);
        }
    }
    v
}

impl Occupancy {
    pub fn new(s: &Setup) -> Occupancy {
        let n = s.cells();
        let nr = s.nr();
        Occupancy {
            track: vec![vec![0; nr * n]; s.track_probes.len()],
            via: vec![vec![0; n]; s.via_probes.len()],
            mark: vec![false; nr * n],
            mark2: vec![false; n],
            list: Vec::new(),
        }
    }

    /// Add (`up`) or remove the stamp of net `k`.
    pub fn stamp(&mut self, s: &Setup, k: usize, route: &RoutedNet, up: bool) {
        let n = s.cells();
        let nr = s.nr();
        let (nx, ny) = (s.grid.nx as i32, s.grid.ny as i32);
        let ns = &s.nets[k];
        let vias: Vec<usize> = route.paths.iter().flat_map(|p| via_cells(p, n)).collect();
        let at = |c: usize, d: (i32, i32)| -> Option<usize> {
            let (j, i) = ((c / s.grid.nx) as i32 + d.0, (c % s.grid.nx) as i32 + d.1);
            (j >= 0 && i >= 0 && j < ny && i < nx).then(|| (j * nx + i) as usize)
        };
        for p in 0..s.track_probes.len() {
            let (dt, dv) = &ns.tstamp[p];
            self.list.clear();
            for path in &route.paths {
                for &st in &path.states {
                    let (lr, c) = (st as usize / n, st as usize % n);
                    for &d in dt {
                        if let Some(t) = at(c, d) {
                            let x = lr * n + t;
                            if !self.mark[x] {
                                self.mark[x] = true;
                                self.list.push(x as u32);
                            }
                        }
                    }
                }
            }
            for &c in &vias {
                for &d in dv {
                    if let Some(t) = at(c, d) {
                        for lr in 0..nr {
                            let x = lr * n + t;
                            if !self.mark[x] {
                                self.mark[x] = true;
                                self.list.push(x as u32);
                            }
                        }
                    }
                }
            }
            let occ = &mut self.track[p];
            for &x in &self.list {
                let x = x as usize;
                self.mark[x] = false;
                occ[x] = if up { occ[x] + 1 } else { occ[x] - 1 };
            }
        }
        for q in 0..s.via_probes.len() {
            let (dt, dv) = &ns.vstamp[q];
            self.list.clear();
            for path in &route.paths {
                for &st in &path.states {
                    let c = st as usize % n;
                    for &d in dt {
                        if let Some(t) = at(c, d) {
                            if !self.mark2[t] {
                                self.mark2[t] = true;
                                self.list.push(t as u32);
                            }
                        }
                    }
                }
            }
            for &c in &vias {
                for &d in dv {
                    if let Some(t) = at(c, d) {
                        if !self.mark2[t] {
                            self.mark2[t] = true;
                            self.list.push(t as u32);
                        }
                    }
                }
            }
            let occ = &mut self.via[q];
            for &x in &self.list {
                let x = x as usize;
                self.mark2[x] = false;
                occ[x] = if up { occ[x] + 1 } else { occ[x] - 1 };
            }
        }
    }

    /// Conflict states of net `k` (route-layer states; via conflicts on every route layer),
    /// sorted. Includes own vias closer than the hole distance.
    pub fn conflicts(&self, s: &Setup, k: usize, route: &RoutedNet) -> Vec<u32> {
        let n = s.cells();
        let nr = s.nr();
        let ns = &s.nets[k];
        let mut out = Vec::new();
        for path in &route.paths {
            for &st in &path.states {
                if self.track[ns.tp][st as usize] >= 2 {
                    out.push(st);
                }
            }
        }
        let vias: Vec<usize> = route.paths.iter().flat_map(|p| via_cells(p, n)).collect();
        let mut bad: Vec<usize> = vias
            .iter()
            .copied()
            .filter(|&c| self.via[ns.vp][c] >= 2)
            .collect();
        let nx = s.grid.nx;
        for a in 0..vias.len() {
            for b in a + 1..vias.len() {
                let (ca, cb) = (vias[a], vias[b]);
                if ca == cb {
                    continue;
                }
                if cells_apart2(ca, cb, nx) < ns.via_gap2 {
                    bad.push(ca);
                    bad.push(cb);
                }
            }
        }
        for c in bad {
            for lr in 0..nr {
                out.push((lr * n + c) as u32);
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

#[derive(Copy, Clone, PartialEq)]
struct Node {
    f: f32,
    d: f32,
    s: u32,
}

impl Eq for Node {}

impl Ord for Node {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.total_cmp(&self.f).then_with(|| o.s.cmp(&self.s))
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Search buffers of one worker.
pub struct Buf {
    dist: Vec<f32>,
    prev: Vec<u32>,
    target: Vec<u16>,
    touched: Vec<u32>,
    heap: BinaryHeap<Node>,
}

impl Buf {
    pub fn new(s: &Setup) -> Buf {
        let m = s.nr() * s.cells() + 1;
        Buf {
            dist: vec![f32::INFINITY; m],
            prev: vec![NONE; m],
            target: vec![0; m],
            touched: Vec::new(),
            heap: BinaryHeap::new(),
        }
    }

    fn reset(&mut self) {
        for &t in &self.touched {
            self.dist[t as usize] = f32::INFINITY;
            self.prev[t as usize] = NONE;
        }
        self.touched.clear();
        self.heap.clear();
    }
}

/// Read-only view for routing one net.
struct Ctx<'a> {
    s: &'a Setup,
    occ: &'a Occupancy,
    hist: &'a [f32],
    pres: f32,
}

const STEPS: [(i32, i32, f32); 8] = [
    (-1, -1, std::f32::consts::SQRT_2),
    (-1, 0, 1.0),
    (-1, 1, std::f32::consts::SQRT_2),
    (0, -1, 1.0),
    (0, 1, 1.0),
    (1, -1, std::f32::consts::SQRT_2),
    (1, 0, 1.0),
    (1, 1, std::f32::consts::SQRT_2),
];

/// Octile distance in cells from `(j, i)` to a box.
fn octile(j: usize, i: usize, b: (usize, usize, usize, usize)) -> f32 {
    let dx = (b.0.saturating_sub(i) + i.saturating_sub(b.1)) as f32;
    let dy = (b.2.saturating_sub(j) + j.saturating_sub(b.3)) as f32;
    dx.max(dy) + (std::f32::consts::SQRT_2 - 1.0) * dx.min(dy)
}

impl Ctx<'_> {
    /// A* from `sources` to states with `buf.target != 0` (or the zone). Returns the path and
    /// whether it ends with a zone via. `own`: cells of the vias that the net already has.
    fn search(
        &self,
        k: usize,
        buf: &mut Buf,
        sources: &[u32],
        zone: bool,
        boxes: &[(usize, usize, usize, usize)],
        own: &[usize],
    ) -> Option<(Vec<u32>, bool)> {
        let s = self.s;
        let ns = &s.nets[k];
        let net = ns.net;
        let n = s.cells();
        let nr = s.nr();
        let nx = s.grid.nx;
        let ny = s.grid.ny;
        let goal = (nr * n) as u32;
        let smap = &s.maps.track[ns.tp];
        let vmap = &s.maps.via[ns.vp];
        let occ = &self.occ.track[ns.tp];
        let occv = &self.occ.via[ns.vp];
        let zone_cells = if zone { ns.zone.as_deref() } else { None };
        // The holes of two vias keep their distance also in one net (LoHuWiKa#382).
        let too_close = |c: usize| {
            own.iter()
                .any(|&v| v != c && cells_apart2(c, v, nx) < ns.via_gap2)
        };
        let h = |c: usize| -> f32 {
            if zone_cells.is_some() {
                return 0.0;
            }
            let (j, i) = (c / nx, c % nx);
            boxes
                .iter()
                .map(|b| octile(j, i, *b))
                .fold(f32::INFINITY, f32::min)
        };
        for &st in sources {
            let x = st as usize;
            if buf.dist[x] == 0.0 {
                continue;
            }
            buf.dist[x] = 0.0;
            buf.touched.push(st);
            buf.heap.push(Node {
                f: h(x % n),
                d: 0.0,
                s: st,
            });
        }
        let mut found = None;
        while let Some(Node { d, s: st, .. }) = buf.heap.pop() {
            let x = st as usize;
            if d > buf.dist[x] {
                continue;
            }
            if st == goal {
                found = Some((buf.prev[x], true));
                break;
            }
            if buf.target[x] != 0 {
                found = Some((st, false));
                break;
            }
            let (lr, c) = (x / n, x % n);
            let (j, i) = ((c / nx) as i32, (c % nx) as i32);
            let relax = |t: usize, nd: f32, from: u32, hc: f32, buf: &mut Buf| {
                if nd < buf.dist[t] {
                    if buf.dist[t].is_infinite() {
                        buf.touched.push(t as u32);
                    }
                    buf.dist[t] = nd;
                    buf.prev[t] = from;
                    buf.heap.push(Node {
                        f: nd + hc,
                        d: nd,
                        s: t as u32,
                    });
                }
            };
            for &(dj, di, len) in &STEPS {
                let (jj, ii) = (j + dj, i + di);
                if jj < 0 || ii < 0 || jj as usize >= ny || ii as usize >= nx {
                    continue;
                }
                let tc = jj as usize * nx + ii as usize;
                let t = lr * n + tc;
                if !allowed(smap[t], net) {
                    continue;
                }
                let cost = len * (1.0 + self.hist[t]) * (1.0 + self.pres * f32::from(occ[t]));
                // `h` folds over all open groups: only for a step that improves `t`.
                if d + cost < buf.dist[t] {
                    relax(t, d + cost, st, h(tc), buf);
                }
            }
            if (nr > 1 || zone_cells.is_some()) && allowed(vmap[c], net) && !too_close(c) {
                let hv = (0..nr).map(|l| self.hist[l * n + c]).fold(0.0f32, f32::max);
                let cost = s.via_cost * (1.0 + hv) * (1.0 + self.pres * f32::from(occv[c]));
                let mut hc = None;
                for l2 in 0..nr {
                    let t = l2 * n + c;
                    if l2 == lr || !allowed(smap[t], net) || d + cost >= buf.dist[t] {
                        continue;
                    }
                    let hc = *hc.get_or_insert_with(|| h(c));
                    relax(t, d + cost, st, hc, buf);
                }
                if zone_cells.is_some_and(|z| z[c]) {
                    relax(goal as usize, d + cost, st, 0.0, buf);
                }
            }
        }
        let (end, zone_end) = found?;
        let mut p = vec![end];
        while buf.prev[*p.last()? as usize] != NONE {
            let v = buf.prev[*p.last()? as usize];
            p.push(v);
        }
        p.reverse();
        Some((p, zone_end))
    }

    /// Route net `k` as a tree.
    fn route(&self, k: usize, buf: &mut Buf) -> RoutedNet {
        let ns = &self.s.nets[k];
        let mut out = RoutedNet {
            paths: Vec::new(),
            unreachable: ns.dead.clone(),
        };
        let n = self.s.cells();
        let mut own: Vec<usize> = Vec::new();
        if ns.zone.is_some() {
            // Each group to the plane or to the tree.
            let mut tree: Vec<u32> = Vec::new();
            for g in &ns.groups {
                for &t in &tree {
                    buf.target[t as usize] = 1;
                }
                let r = self.search(k, buf, &g.states, true, &[], &own);
                for &t in &tree {
                    buf.target[t as usize] = 0;
                }
                buf.reset();
                match r {
                    Some((p, zone_end)) => {
                        tree.extend_from_slice(&p);
                        tree.extend_from_slice(&g.states);
                        let path = Path {
                            states: p,
                            zone_end,
                        };
                        own.extend(via_cells(&path, n));
                        out.paths.push(path);
                    }
                    None => out.unreachable.push(g.label.clone()),
                }
            }
            return out;
        }
        if ns.groups.is_empty() {
            return out;
        }
        let mut tree: Vec<u32> = ns.groups[0].states.clone();
        let mut open: Vec<usize> = (1..ns.groups.len()).collect();
        while !open.is_empty() {
            for &g in &open {
                for &t in &ns.groups[g].states {
                    buf.target[t as usize] = (g + 1) as u16;
                }
            }
            let boxes: Vec<_> = open.iter().map(|&g| ns.groups[g].bbox).collect();
            let r = self.search(k, buf, &tree, false, &boxes, &own);
            let reached = r
                .as_ref()
                .and_then(|(p, _)| p.last())
                .map(|&e| buf.target[e as usize] as usize - 1);
            for &g in &open {
                for &t in &ns.groups[g].states {
                    buf.target[t as usize] = 0;
                }
            }
            buf.reset();
            match (r, reached) {
                (Some((p, _)), Some(g)) => {
                    tree.extend_from_slice(&p);
                    tree.extend_from_slice(&ns.groups[g].states);
                    let path = Path {
                        states: p,
                        zone_end: false,
                    };
                    own.extend(via_cells(&path, n));
                    out.paths.push(path);
                    open.retain(|&x| x != g);
                }
                _ => {
                    for &g in &open {
                        out.unreachable.push(ns.groups[g].label.clone());
                    }
                    break;
                }
            }
        }
        out
    }
}

/// Best state so far: (conflicting nets, conflict cells) and the routes.
#[derive(Clone, Debug, PartialEq)]
pub struct Best {
    pub key: (usize, usize),
    pub pass: usize,
    pub routes: Vec<RoutedNet>,
}

/// Loop state of the negotiation; saved after every pass (R5).
#[derive(Clone, Debug, PartialEq)]
pub struct Negotiation {
    /// Completed passes.
    pub pass: usize,
    pub pres: f32,
    pub hist: Vec<f32>,
    pub routes: Vec<RoutedNet>,
    pub to_route: Vec<usize>,
    pub best: Option<Best>,
    /// No conflict left.
    pub done: bool,
}

impl Negotiation {
    pub fn new(s: &Setup) -> Negotiation {
        Negotiation {
            pass: 0,
            pres: PRES_START,
            hist: vec![0.0; s.nr() * s.cells()],
            routes: vec![RoutedNet::default(); s.nets.len()],
            to_route: (0..s.nets.len()).collect(),
            best: None,
            done: s.nets.is_empty(),
        }
    }
}

/// Numbers of one pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassStats {
    pub pass: usize,
    pub conflict_nets: usize,
    pub conflict_cells: usize,
    /// Nets with a conflict or an unreachable group.
    pub open: usize,
}

/// How the negotiation ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// No conflicts.
    Clean,
    /// `max_passes` reached with conflicts left.
    MaxPasses,
    /// Stop flag set (Ctrl+C); the state of the last full pass stays saved.
    Interrupted,
}

/// Test hook (LoHuWiKa#107 C16): commit the results of a batch in reverse order. Only for the
/// determinism test that must detect a changed commit order.
pub static SHUFFLE_COMMITS: AtomicBool = AtomicBool::new(false);

/// Test hook (LoHuWiKa#126): the next worker that routes a net panics. Reset by the panic.
pub static PANIC_WORKER: AtomicBool = AtomicBool::new(false);

/// Run passes until no conflict, `max_passes`, or `stop`. A worker panic goes on to the
/// caller (LoHuWiKa#126: it was hidden and the worker's nets counted as routed). `on_pass`
/// gets the numbers and the state after each pass (save point).
pub fn negotiate(
    s: &Setup,
    neg: &mut Negotiation,
    max_passes: usize,
    threads: usize,
    stop: &AtomicBool,
    on_pass: &mut dyn FnMut(&PassStats, &Negotiation) -> Result<(), crate::RouteError>,
) -> Result<End, crate::RouteError> {
    let n = s.cells();
    let mut occ = Occupancy::new(s);
    for (k, r) in neg.routes.iter().enumerate() {
        occ.stamp(s, k, r, true);
    }
    let threads = threads.max(1);
    let mut bufs: Vec<Buf> = Vec::new();
    let spread = s.grid.disc(3.0 * s.grid.g + 1e-9);
    while !neg.done && neg.pass < max_passes {
        let pass = neg.pass;
        let place = |k: &usize| s.nets[*k].priority;
        let (mut first, mut order): (Vec<usize>, Vec<usize>) =
            neg.to_route.iter().partition(|k| place(k).is_some());
        first.sort_by_key(place);
        let rot = (pass * 7) % order.len().max(1);
        order.rotate_left(rot);
        for batch in first.chunks(1).chain(order.chunks(BATCH)) {
            if stop.load(AtOrd::SeqCst) {
                return Ok(End::Interrupted);
            }
            for &k in batch {
                let old = std::mem::take(&mut neg.routes[k]);
                occ.stamp(s, k, &old, false);
            }
            let workers = threads.min(batch.len());
            while bufs.len() < workers {
                bufs.push(Buf::new(s));
            }
            let pres = if place(&batch[0]).is_some() {
                PRES_MAX
            } else {
                neg.pres
            };
            let ctx = Ctx {
                s,
                occ: &occ,
                hist: &neg.hist,
                pres,
            };
            let next = AtomicUsize::new(0);
            let mut results: Vec<(usize, RoutedNet)> = std::thread::scope(|sc| {
                let handles: Vec<_> = bufs[..workers]
                    .iter_mut()
                    .map(|buf| {
                        let (ctx, next) = (&ctx, &next);
                        sc.spawn(move || {
                            let mut got = Vec::new();
                            loop {
                                let idx = next.fetch_add(1, AtOrd::SeqCst);
                                let Some(&k) = batch.get(idx) else { break };
                                if PANIC_WORKER.swap(false, AtOrd::SeqCst) {
                                    panic!("test hook: worker panic");
                                }
                                got.push((idx, ctx.route(k, buf)));
                            }
                            got
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .flat_map(|h| h.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
                    .collect()
            });
            results.sort_by_key(|(idx, _)| *idx);
            if SHUFFLE_COMMITS.load(AtOrd::SeqCst) {
                results.reverse();
            }
            // Conflicts of each result against the occupancy without the batch.
            let alone: Vec<usize> = results
                .iter()
                .enumerate()
                .map(|(pos, (idx, r))| {
                    // The first result is never routed again (`pos > 0` below).
                    if pos == 0 {
                        return 0;
                    }
                    let k = batch[*idx];
                    occ.stamp(s, k, r, true);
                    let c = occ.conflicts(s, k, r).len();
                    occ.stamp(s, k, r, false);
                    c
                })
                .collect();
            // Commit in order. A net that collides with a net committed before it in this
            // batch (more conflicts than alone) is routed again, now seeing that net.
            // Without this, two colliding nets of one batch never see each other.
            for (pos, (idx, r)) in results.into_iter().enumerate() {
                let k = batch[idx];
                occ.stamp(s, k, &r, true);
                let r = if pos > 0 && occ.conflicts(s, k, &r).len() > alone[pos] {
                    occ.stamp(s, k, &r, false);
                    let ctx = Ctx {
                        s,
                        occ: &occ,
                        hist: &neg.hist,
                        pres: neg.pres,
                    };
                    let again = ctx.route(k, &mut bufs[0]);
                    occ.stamp(s, k, &again, true);
                    again
                } else {
                    r
                };
                neg.routes[k] = r;
            }
        }
        // Conflicts and history.
        let mut conflict_nets = Vec::new();
        let mut cells = 0usize;
        let mut open = 0usize;
        let mut all_conf: Vec<u32> = Vec::new();
        for (k, route) in neg.routes.iter().enumerate() {
            let cf = occ.conflicts(s, k, route);
            if !cf.is_empty() {
                conflict_nets.push(k);
                cells += cf.len();
            }
            if !cf.is_empty() || !route.unreachable.is_empty() {
                open += 1;
            }
            all_conf.extend(cf);
        }
        let (nx, ny) = (s.grid.nx as i32, s.grid.ny as i32);
        let share = HIST_SPREAD / spread.len() as f32;
        for &st in &all_conf {
            let x = st as usize;
            neg.hist[x] += HIST_STEP;
            let (lr, c) = (x / n, x % n);
            let (j, i) = ((c / s.grid.nx) as i32, (c % s.grid.nx) as i32);
            for &(dj, di) in &spread {
                let (jj, ii) = (j + dj, i + di);
                if jj >= 0 && ii >= 0 && jj < ny && ii < nx {
                    neg.hist[lr * n + (jj * nx + ii) as usize] += share;
                }
            }
        }
        neg.pass += 1;
        let key = (conflict_nets.len(), cells);
        if neg.best.as_ref().map_or(true, |b| key < b.key) {
            neg.best = Some(Best {
                key,
                pass: neg.pass,
                routes: neg.routes.clone(),
            });
        }
        neg.done = conflict_nets.is_empty();
        neg.to_route = if neg.pass % FULL_PASS_EVERY == 0 {
            (0..s.nets.len()).collect()
        } else {
            conflict_nets.clone()
        };
        let stuck = stuck(s, &neg.routes, &conflict_nets);
        neg.to_route
            .retain(|k| place(k).is_none() || stuck.contains(k));
        neg.pres = (neg.pres * PRES_GROWTH).min(PRES_MAX);
        let stats = PassStats {
            pass: neg.pass,
            conflict_nets: conflict_nets.len(),
            conflict_cells: cells,
            open,
        };
        on_pass(&stats, neg)?;
    }
    Ok(if neg.done { End::Clean } else { End::MaxPasses })
}

/// Nets of `[route] order` with a conflict that the other nets cannot solve: with themselves or
/// with each other.
fn stuck(s: &Setup, routes: &[RoutedNet], conflict_nets: &[usize]) -> Vec<usize> {
    let ordered = |k: &usize| s.nets[*k].priority.is_some();
    if !conflict_nets.iter().any(ordered) {
        return Vec::new();
    }
    let mut occ = Occupancy::new(s);
    let all: Vec<usize> = (0..routes.len()).filter(ordered).collect();
    for &k in &all {
        occ.stamp(s, k, &routes[k], true);
    }
    (all.into_iter())
        .filter(|&k| !occ.conflicts(s, k, &routes[k]).is_empty())
        .collect()
}

/// Take the best routes and remove nets until no conflict is left: the net with the most
/// conflict cells first (lowest index on ties), nets of `[route] order` last. Returns the routes
/// and the removed nets.
pub fn resolve(s: &Setup, neg: &Negotiation) -> (Vec<RoutedNet>, Vec<usize>, Occupancy) {
    let mut routes = match &neg.best {
        Some(b) if !neg.done => b.routes.clone(),
        _ => neg.routes.clone(),
    };
    let mut occ = Occupancy::new(s);
    for (k, r) in routes.iter().enumerate() {
        occ.stamp(s, k, r, true);
    }
    let mut removed = Vec::new();
    loop {
        let worst = (0..routes.len())
            .map(|k| (occ.conflicts(s, k, &routes[k]).len(), k))
            .filter(|(c, _)| *c > 0)
            .max_by(|a, b| {
                let place = |k: usize| s.nets[k].priority.unwrap_or(usize::MAX);
                let by_place = place(a.1).cmp(&place(b.1));
                by_place.then(a.0.cmp(&b.0)).then(b.1.cmp(&a.1))
            });
        let Some((_, k)) = worst else { break };
        let old = std::mem::take(&mut routes[k]);
        occ.stamp(s, k, &old, false);
        removed.push(k);
    }
    removed.sort_unstable();
    (routes, removed, occ)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two signal layers, one net with a pad, grid 0.1 mm.
    fn one_net() -> Setup {
        let text = "(kicad_pcb (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal)) \
                    (footprint \"p\" (at 1 1) (pad \"1\" smd rect (at 0 0) (size 1 1) \
                    (layers \"F.Cu\") (net \"A\"))))";
        let root = lohuwika_layout::sexpr::parse(text).expect("parse");
        let p = crate::model::build(&root, crate::rules::Rules::default(), &[]).expect("build");
        setup(&p, 0.1, &[0])
    }

    fn path(states: Vec<u32>, zone_end: bool) -> Path {
        Path { states, zone_end }
    }

    #[test]
    fn vias_are_the_layer_changes_and_a_zone_end() {
        // 100 cells per layer: state 106 is cell 6 on the second layer.
        let p = path(vec![5, 6, 106, 107], false);
        assert_eq!(via_cells(&p, 100), [6]);
        let p = path(vec![5, 6, 106, 107], true);
        assert_eq!(via_cells(&p, 100), [6, 7]);
        // A repeated state is no layer change.
        assert!(via_cells(&path(vec![5, 5, 6], false), 100).is_empty());
    }

    #[test]
    fn octile_distance_to_a_box() {
        // Box i 2..=4, j 1..=3.
        let b = (2, 4, 1, 3);
        assert_eq!(octile(2, 3, b), 0.0);
        // 4 right and 3 below: 3 diagonal steps and 1 straight.
        let want = 3.0 * std::f32::consts::SQRT_2 + 1.0;
        assert!((octile(6, 8, b) - want).abs() < 1e-5);
    }

    #[test]
    fn the_heap_gives_the_smallest_cost_first_then_the_lowest_state() {
        let mut h = BinaryHeap::new();
        for (f, s) in [(2.0, 1), (1.0, 9), (1.0, 4), (3.0, 0)] {
            h.push(Node { f, d: 0.0, s });
        }
        let got: Vec<u32> = std::iter::from_fn(|| h.pop().map(|n| n.s)).collect();
        assert_eq!(got, [4, 9, 1, 0]);
    }

    #[test]
    fn own_vias_closer_than_the_hole_distance_conflict() {
        let s = one_net();
        let n = s.cells() as u32;
        // Hole distance 0.3 + 0.25 = 0.55 mm = 5.5 cells plus margin: 5 apart is too
        // close, 6 apart is fine.
        for (apart, conflicts) in [(5u32, true), (6, false)] {
            let route = RoutedNet {
                paths: vec![
                    path(vec![0, n], false),
                    path(vec![apart, n + apart], false),
                ],
                unreachable: Vec::new(),
            };
            let got = Occupancy::new(&s).conflicts(&s, 0, &route);
            let want = if conflicts {
                vec![0, apart, n, n + apart]
            } else {
                Vec::new()
            };
            assert_eq!(got, want, "{apart} cells");
        }
    }

    #[test]
    fn removing_a_stamp_leaves_no_occupancy() {
        let s = one_net();
        let n = s.cells() as u32;
        let c = (s.grid.nx * 5 + 5) as u32;
        let route = RoutedNet {
            paths: vec![path(vec![c, n + c], false)],
            unreachable: Vec::new(),
        };
        let mut occ = Occupancy::new(&s);
        occ.stamp(&s, 0, &route, true);
        assert_eq!(occ.track[0][c as usize], 1);
        assert_eq!(occ.via[0][c as usize], 1);
        occ.stamp(&s, 0, &route, false);
        assert!(occ.track.iter().chain(&occ.via).flatten().all(|&v| v == 0));
    }
}
