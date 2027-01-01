// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `peec` (LoHuWiKa#080): the PEEC network of `hf` reduced to a small passive model.
//!
//! The network is the one of `hf` ([`super::network`]): segments with resistance and partial
//! inductance, `[[dc_element]]` resistors. In MNA form with the node voltages `φ` (one reference
//! node per copper part with a port) and the segment currents `I`:
//!
//! ```text
//! (G + sC) x = B u,  y = Bᵀ x,  x = [φ; I]
//! G = [Gn  A; -Aᵀ  R],  C = [Cn 0; 0 L],  B = [P; 0]
//! ```
//!
//! `u` are the port currents, `y` the port voltages, `Gn` the conductances of the parts, `Cn`
//! the node capacitances (none yet: `hf` builds no capacitance), `P` the ports (+1 at the plus,
//! -1 at the minus terminal). `G + Gᵀ ⪰ 0` and `C ⪰ 0`.
//!
//! Reduction: block Arnoldi (PRIMA) at the real expansion points `s = 0` and
//! `s = 2π·fmax·10⁻ᵏ`, `k = 0..6`, one block per point in turn, with deflation. The segment part
//! of every Krylov vector goes into the orthonormal basis `VI` (`order` vectors). The node part
//! is the basis `W` of the port columns and the parts: `A I` of every Krylov vector lies in that
//! space, so `V = diag(W, VI)` keeps the moments of the Krylov vectors (split congruence as
//! SPRIM). `Vᵀ G V`, `Vᵀ C V`, `Vᵀ B` keeps the structure: the reduced model is passive for
//! every `V`, keeps `Z(0)` and the inductive rise of `Z` at high frequency. Format and codes:
//! `docs/api/layout.md`, tool `peec`.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use lohuwika_math::krylov::{symmetric_eigen, Basis};

use super::dense::{Ldlt, Lu, C};
use super::{check_size, guard, inductances, matrix_bytes, network, packed_len};
use crate::board::Board;
use crate::config::{Config, DcPlace, DcPort};
use crate::dc::raster::pad_names;
use crate::json::J;
use crate::{Direction, LayoutError, ToolOutput, EXIT_USAGE};

/// Default of `--fmax` in Hz (R3).
pub const DEFAULT_FMAX: f64 = 1e9;
/// Allowed values of `--fmax` in Hz `(assumed)`: far beyond every board, and the grids stay finite.
pub const FMAX_RANGE: std::ops::RangeInclusive<f64> = 1e-3..=1e15;
/// Expansion points below `fmax`: one per decade down to `fmax · 10⁻⁶`.
pub const SHIFT_DECADES: i32 = 6;
/// Error grid (R3): 0 Hz and this many points per decade from `fmax · 10⁻⁶` to `fmax`.
pub const ERROR_PER_DECADE: u32 = 5;
/// Passivity grid (R2): 0 Hz and this many points per decade from `fmax · 10⁻⁶` to `10 · fmax`.
pub const PASSIVITY_PER_DECADE: u32 = 50;
/// The smallest eigenvalue of `Re(Z)` may be this much below 0, relative to the largest `|Z|`
/// entry at that frequency (rounding).
pub const PASSIVITY_TOLERANCE: f64 = 1e-9;
/// Capacitance of every dynamic state of the subcircuit in F: states then hold values near the
/// port currents in A, well above the tolerances of `lohuwika run`.
pub const STATE_FARAD: f64 = 1e-9;

fn usage(message: String) -> LayoutError {
    LayoutError {
        code: "E0706",
        message,
        exit: EXIT_USAGE,
    }
}

fn failed(order: usize, reason: &str) -> LayoutError {
    LayoutError::input(
        "E1142",
        format!("reduction failed at order {order}: {reason}"),
    )
}

/// One port: voltage `plus - minus`, current into `plus` and out of `minus`.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    /// The entry of `--ports`, `<plus>:<minus>`.
    pub name: String,
    pub plus: String,
    pub minus: String,
}

/// Ports of `--ports`: `<plus>:<minus>,...`; a terminal is a pad `REF.PAD` or the name of a
/// `[[dc_source]]` or `[[dc_sink]]`. E1141 for a name that is neither (checked first), E1143 for
/// an entry without `:`, a port given twice or both ends the same.
pub fn ports(text: &str, board: &Board, cfg: &Config) -> Result<Vec<Port>, LayoutError> {
    let pads = pad_names(board);
    let known = |n: &str| {
        pads.contains_key(n)
            || cfg
                .dc
                .sources
                .iter()
                .chain(&cfg.dc.sinks)
                .any(|p| p.name == n)
    };
    let entries: Vec<&str> = text
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if entries.is_empty() {
        return Err(usage("--ports needs <plus>:<minus>,...".to_owned()));
    }
    for e in &entries {
        for name in e.split(':').map(str::trim) {
            if !known(name) {
                return Err(LayoutError::input(
                    "E1141",
                    format!("port '{name}' not found on board"),
                ));
            }
        }
    }
    let mut out: Vec<Port> = Vec::new();
    for e in entries {
        let pair = e.split(':').map(str::trim).collect::<Vec<_>>();
        let [plus, minus] = pair[..] else {
            return Err(LayoutError::input(
                "E1143",
                format!("port '{e}' needs the form <plus>:<minus>"),
            ));
        };
        if plus == minus {
            return Err(LayoutError::input(
                "E1143",
                format!("port '{e}' has the same terminal at both ends"),
            ));
        }
        if out.iter().any(|p| p.plus == plus && p.minus == minus) {
            return Err(LayoutError::input(
                "E1143",
                format!("port '{e}' is given twice"),
            ));
        }
        out.push(Port {
            name: e.to_owned(),
            plus: plus.to_owned(),
            minus: minus.to_owned(),
        });
    }
    Ok(out)
}

/// The unreduced network with its ports (R4 compares with it).
#[derive(Clone, Debug)]
pub struct Full {
    /// Segments: start node, end node, resistance in Ω. Node `usize::MAX`: a reference node.
    pub segments: Vec<(usize, usize, f64)>,
    /// Partial inductances in H, packed lower triangle in the order of `segments`.
    pub inductance: Vec<f64>,
    /// `[[dc_element]]`: nodes and conductance in S.
    pub elements: Vec<(usize, usize, f64)>,
    /// Unknown node voltages.
    pub nodes: usize,
    /// Plus and minus node of every port (`usize::MAX`: reference).
    pub port_nodes: Vec<(usize, usize)>,
    pub ports: Vec<Port>,
    /// Terminals in order of first use in `--ports`.
    pub terminals: Vec<String>,
    /// Segment size of the grid in mm.
    pub grid_mm: f64,
    /// What the ports leave out of the model.
    pub warnings: Vec<String>,
}

const NO: usize = usize::MAX;

impl Full {
    /// States of the network: one current per segment (`n` of E1140).
    pub fn size(&self) -> usize {
        self.segments.len()
    }

    fn factor(&self, s: C) -> Option<Shifted> {
        let nb = self.segments.len();
        let nn = self.nodes;
        let mut z = Vec::with_capacity(self.inductance.len());
        for (i, seg) in self.segments.iter().enumerate() {
            let ri = i * (i + 1) / 2;
            for j in 0..=i {
                let l = self.inductance[ri + j];
                let r = if i == j { seg.2 } else { 0.0 };
                z.push(C::new(r + s.re * l, s.im * l));
            }
        }
        let m = Ldlt::new(nb, z)?;
        let mut y = vec![C::ZERO; nn * nn];
        for &(a, b, g) in &self.elements {
            for (p, q, v) in [(a, a, g), (b, b, g), (a, b, -g), (b, a, -g)] {
                if p != NO && q != NO {
                    y[p * nn + q] += C::real(v);
                }
            }
        }
        let mut touching: Vec<Vec<(usize, f64)>> = vec![Vec::new(); nn];
        for (k, &(a, b, _)) in self.segments.iter().enumerate() {
            if a != NO {
                touching[a].push((k, 1.0));
            }
            if b != NO {
                touching[b].push((k, -1.0));
            }
        }
        let mut x = vec![C::ZERO; nb];
        for (col, list) in touching.iter().enumerate() {
            if list.is_empty() {
                continue;
            }
            x.iter_mut().for_each(|v| *v = C::ZERO);
            let mut first = nb;
            for &(k, sign) in list {
                x[k] = C::real(sign);
                first = first.min(k);
            }
            m.solve(&mut x, first);
            let ax = self.a_times(&x);
            for (r, v) in ax.into_iter().enumerate() {
                y[r * nn + col] += v;
            }
        }
        let y = if nn > 0 { Some(Lu::new(nn, y)?) } else { None };
        Some(Shifted { m, y })
    }

    /// `A x`: per node the currents that start there minus those that end there.
    fn a_times(&self, x: &[C]) -> Vec<C> {
        let mut out = vec![C::ZERO; self.nodes];
        for (&(a, b, _), v) in self.segments.iter().zip(x) {
            if a != NO {
                out[a] += *v;
            }
            if b != NO {
                out[b] -= *v;
            }
        }
        out
    }

    /// `Aᵀ φ`: per segment the voltage of its start minus that of its end.
    fn at_times(&self, phi: &[C]) -> Vec<C> {
        let at = |n: usize| if n == NO { C::ZERO } else { phi[n] };
        self.segments
            .iter()
            .map(|&(a, b, _)| at(a) - at(b))
            .collect()
    }

    /// Solve `(G + sC) x = [b1; b2]` with the factors of `s`.
    fn solve(&self, f: &Shifted, b1: &[C], b2: &[C]) -> (Vec<C>, Vec<C>) {
        let mut t = b2.to_vec();
        f.m.solve(&mut t, 0);
        let at = self.a_times(&t);
        let r: Vec<C> = b1.iter().zip(&at).map(|(x, y)| *x - *y).collect();
        let phi = match &f.y {
            Some(y) => y.solve(&r),
            None => Vec::new(),
        };
        let mut i: Vec<C> = b2
            .iter()
            .zip(self.at_times(&phi))
            .map(|(x, y)| *x + y)
            .collect();
        f.m.solve(&mut i, 0);
        (phi, i)
    }

    /// Column `k` of `B` (node part).
    fn port_column(&self, k: usize) -> Vec<f64> {
        let mut b = vec![0.0; self.nodes];
        let (p, m) = self.port_nodes[k];
        if p != NO {
            b[p] += 1.0;
        }
        if m != NO {
            b[m] -= 1.0;
        }
        b
    }

    fn port_voltage(&self, phi: &[C], k: usize) -> C {
        let (p, m) = self.port_nodes[k];
        let at = |n: usize| if n == NO { C::ZERO } else { phi[n] };
        at(p) - at(m)
    }

    /// Port impedance matrix at `f` Hz (row-major, ports × ports) in Ω. `None`: singular.
    pub fn impedance(&self, f: f64) -> Option<Vec<C>> {
        let w = 2.0 * std::f64::consts::PI * f;
        let fac = self.factor(C::new(0.0, w))?;
        let np = self.ports.len();
        let mut z = vec![C::ZERO; np * np];
        let zero = vec![C::ZERO; self.segments.len()];
        for k in 0..np {
            let b: Vec<C> = self.port_column(k).into_iter().map(C::real).collect();
            let (phi, _) = self.solve(&fac, &b, &zero);
            for j in 0..np {
                z[j * np + k] = self.port_voltage(&phi, j);
            }
        }
        Some(z)
    }

    fn l_times(&self, x: &[f64]) -> Vec<f64> {
        let n = self.segments.len();
        let mut out = vec![0.0; n];
        let mut k = 0;
        for i in 0..n {
            for j in 0..=i {
                let l = self.inductance[k];
                out[i] += l * x[j];
                if i != j {
                    out[j] += l * x[i];
                }
                k += 1;
            }
        }
        out
    }

    fn gn_times(&self, x: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.nodes];
        for &(a, b, g) in &self.elements {
            let va = if a == NO { 0.0 } else { x[a] };
            let vb = if b == NO { 0.0 } else { x[b] };
            if a != NO {
                out[a] += g * (va - vb);
            }
            if b != NO {
                out[b] -= g * (va - vb);
            }
        }
        out
    }

    /// Reduce to `order` current states and the node voltages of `W` (R1, R2). E1140 (exit 2)
    /// when `order` is not below [`Full::size`]; E1142 when `order` is below the number of ports,
    /// the Krylov space ends before `order` or a matrix is singular.
    pub fn reduce(&self, order: usize, fmax: f64) -> Result<StateSpace, LayoutError> {
        let n = self.size();
        if order >= n {
            return Err(LayoutError {
                code: "E1140",
                message: format!("--reduce {order} not below network size {n}"),
                exit: EXIT_USAGE,
            });
        }
        let w = 2.0 * std::f64::consts::PI * fmax;
        let mut shifts = vec![0.0];
        for k in 0..=SHIFT_DECADES {
            shifts.push(w * lohuwika_math::powi(10.0, -k));
        }
        // One factor per shift in use, all kept; deflation can add one.
        self.guard_factors(order.div_ceil(self.ports.len().max(1)).min(shifts.len()))?;
        let mut factors: Vec<Option<Shifted>> = shifts.iter().map(|_| None).collect();
        let w = self.node_basis();
        let kcl = Kcl::new(self, &w).ok_or_else(|| failed(0, "node matrix singular"))?;
        let vi = self.krylov(&shifts, &mut factors, &kcl, order)?;
        self.project(&w, vi.vectors(), order)
    }

    /// E0950 for the inductances and `count` factors (a packed complex matrix of the segments and
    /// a full one of the nodes each).
    fn guard_factors(&self, count: usize) -> Result<(), LayoutError> {
        let (nb, nn) = (self.segments.len(), self.nodes);
        let one = matrix_bytes(nb, nn);
        let inductance = 8.0 * packed_len(nb) as f64;
        guard(
            inductance + count.max(1) as f64 * (one - inductance),
            self.grid_mm,
        )
    }

    /// `W`: orthonormal basis of the port columns of `B` and of the parts `[[dc_element]]`
    /// (range of `Gn`). The node currents `A I` of every Krylov vector lie in this space, so the
    /// node voltages on `W` keep the moments (a node capacitance would add its range here).
    fn node_basis(&self) -> Basis {
        let mut w = Basis::new(self.nodes);
        for k in 0..self.ports.len() {
            w.add(self.port_column(k));
        }
        for &(a, b, _) in &self.elements {
            let mut v = vec![0.0; self.nodes];
            if a != NO {
                v[a] += 1.0;
            }
            if b != NO {
                v[b] -= 1.0;
            }
            w.add(v);
        }
        w
    }

    /// Basis `VI` of `target` segment current vectors: block Arnoldi at the points `shifts` in
    /// turn; the segment part of every Krylov vector.
    fn krylov(
        &self,
        shifts: &[f64],
        factors: &mut [Option<Shifted>],
        kcl: &Kcl,
        target: usize,
    ) -> Result<Basis, LayoutError> {
        let (nn, nb) = (self.nodes, self.segments.len());
        // Last accepted Krylov vectors per point; `None`: not started, empty: exhausted.
        let mut last: Vec<Option<Vec<Vec<f64>>>> = vec![None; shifts.len()];
        let mut krylov = Basis::new(nn + nb);
        let mut vi = Basis::new(nb);
        loop {
            let mut progress = false;
            for (k, s) in shifts.iter().enumerate() {
                if last[k].as_ref().is_some_and(Vec::is_empty) {
                    continue;
                }
                if factors[k].is_none() {
                    self.guard_factors(factors.iter().flatten().count() + 1)?;
                    let f = self
                        .factor(C::real(*s))
                        .ok_or_else(|| failed(vi.len(), "network matrix singular"))?;
                    factors[k] = Some(f);
                }
                let Some(fac) = factors[k].as_ref() else {
                    continue;
                };
                let rhs: Vec<(Vec<C>, Vec<C>)> = match &last[k] {
                    None => (0..self.ports.len())
                        .map(|p| {
                            let b = self.port_column(p).into_iter().map(C::real).collect();
                            (b, vec![C::ZERO; nb])
                        })
                        .collect(),
                    Some(vs) => vs
                        .iter()
                        .map(|v| {
                            let li = self.l_times(&v[nn..]);
                            (vec![C::ZERO; nn], li.into_iter().map(C::real).collect())
                        })
                        .collect(),
                };
                let mut accepted = Vec::new();
                for (b1, b2) in rhs {
                    let (phi, i) = self.solve(fac, &b1, &b2);
                    let x: Vec<f64> = phi.iter().chain(&i).map(|c| c.re).collect();
                    if !krylov.add(x) {
                        continue;
                    }
                    let q = krylov.vectors()[krylov.len() - 1].clone();
                    // Projected before and after the orthogonalisation: the cancellation in it
                    // makes the rounding of Kirchhoff's law large otherwise.
                    if vi.add(kcl.project(self, &q[nn..])) {
                        let v = kcl.project(self, &vi.pop().unwrap_or_default());
                        // A unit vector that loses its length here was rounding: the basis has
                        // every current that meets Kirchhoff's law already.
                        if v.iter().map(|x| x * x).sum::<f64>() < 0.25 || !vi.add(v) {
                            continue;
                        }
                    }
                    if vi.len() == target {
                        return Ok(vi);
                    }
                    accepted.push(q);
                    progress = true;
                }
                last[k] = Some(accepted);
            }
            if !progress {
                return Err(failed(
                    vi.len(),
                    "Krylov space exhausted (all new vectors deflated)",
                ));
            }
        }
    }

    /// Congruence `Vᵀ G V`, `Vᵀ C V`, `Vᵀ B` with `V = diag(Vφ, VI)`, then the realisation basis:
    /// `VIᵀ L VI` diagonal (eigenvectors) and every state scaled (still a congruence).
    fn project(
        &self,
        vphi: &Basis,
        vi: &[Vec<f64>],
        order: usize,
    ) -> Result<StateSpace, LayoutError> {
        let vphi = vphi.vectors();
        if order < self.ports.len() {
            return Err(failed(
                order,
                &format!("order below the number of ports ({})", self.ports.len()),
            ));
        }
        let ki = vi.len();
        let np = self.ports.len();
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
        // A VI: node currents of every I vector.
        let avi: Vec<Vec<f64>> = vi
            .iter()
            .map(|v| {
                let c: Vec<C> = v.iter().map(|x| C::real(*x)).collect();
                self.a_times(&c).into_iter().map(|c| c.re).collect()
            })
            .collect();
        let gpp: Vec<Vec<f64>> = vphi
            .iter()
            .map(|a| {
                let ga = self.gn_times(a);
                vphi.iter().map(|b| dot(&ga, b)).collect()
            })
            .collect();
        let gpi: Vec<Vec<f64>> = vphi
            .iter()
            .map(|a| avi.iter().map(|b| dot(a, b)).collect())
            .collect();
        let rvi: Vec<Vec<f64>> = vi
            .iter()
            .map(|v| v.iter().zip(&self.segments).map(|(x, s)| x * s.2).collect())
            .collect();
        let lvi: Vec<Vec<f64>> = vi.iter().map(|v| self.l_times(v)).collect();
        let mut gii = vec![0.0; ki * ki];
        let mut cii = vec![0.0; ki * ki];
        for i in 0..ki {
            for j in 0..ki {
                gii[i * ki + j] = dot(&vi[i], &rvi[j]);
                cii[i * ki + j] = dot(&vi[i], &lvi[j]);
            }
        }
        let bp: Vec<Vec<f64>> = vphi
            .iter()
            .map(|v| (0..np).map(|k| dot(v, &self.port_column(k))).collect())
            .collect();
        let kp = vphi.len();
        // Eigenvectors of VIᵀ L VI.
        let (lambda, q) = symmetric_eigen(&cii, ki)
            .ok_or_else(|| failed(order, "no eigen decomposition of the reduced inductance"))?;
        let qcol = |m: usize, j: usize| q[m * ki + j];
        // Transformed blocks: GφI Q, Qᵀ GII Q.
        let mut gpi_q = vec![vec![0.0; ki]; kp];
        for (out, row) in gpi_q.iter_mut().zip(&gpi) {
            for (j, x) in out.iter_mut().enumerate() {
                *x = (0..ki).map(|m| row[m] * qcol(m, j)).sum();
            }
        }
        let mut gii_q = vec![0.0; ki * ki];
        for i in 0..ki {
            for j in 0..ki {
                let mut s = 0.0;
                for m in 0..ki {
                    for r in 0..ki {
                        s += qcol(m, i) * gii[m * ki + r] * qcol(r, j);
                    }
                }
                gii_q[i * ki + j] = s;
            }
        }
        // Scales: φ states so that the largest port coupling is 1, I states to STATE_FARAD.
        let top = lambda.iter().fold(0.0f64, |m, v| m.max(*v));
        let mut d = Vec::with_capacity(kp + ki);
        for row in &bp {
            let m = row.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            d.push(if m > 0.0 { 1.0 / m } else { 1.0 });
        }
        let mut dyn_c = Vec::with_capacity(ki);
        for l in &lambda {
            if *l > 1e-14 * top {
                d.push((STATE_FARAD / l).sqrt());
                dyn_c.push(*l);
            } else {
                d.push(1.0);
                dyn_c.push(0.0);
            }
        }
        let n = kp + ki;
        let mut g = vec![0.0; n * n];
        let mut c = vec![0.0; n * n];
        let mut b = vec![0.0; n * np];
        for i in 0..kp {
            for j in 0..kp {
                g[i * n + j] = d[i] * gpp[i][j] * d[j];
            }
            for j in 0..ki {
                let v = d[i] * gpi_q[i][j] * d[kp + j];
                g[i * n + kp + j] = v;
                g[(kp + j) * n + i] = -v;
            }
            for k in 0..np {
                b[i * np + k] = d[i] * bp[i][k];
            }
        }
        for i in 0..ki {
            for j in 0..ki {
                g[(kp + i) * n + kp + j] = d[kp + i] * gii_q[i * ki + j] * d[kp + j];
            }
            c[(kp + i) * n + kp + i] = d[kp + i] * d[kp + i] * dyn_c[i];
        }
        let model = StateSpace {
            n,
            ports: np,
            g,
            c,
            b,
        };
        if model.impedance(0.0).is_none() {
            return Err(failed(order, "reduced network matrix singular"));
        }
        Ok(model)
    }
}

/// Orthogonal projection of segment currents onto `{I : A I ∈ span W}`: Kirchhoff's current law
/// at every node outside `W`. The solves of the Krylov vectors meet it only up to rounding times
/// the condition of the node matrix; after the orthogonalisation that part would grow.
struct Kcl {
    w: Vec<Vec<f64>>,
    /// `Q A Aᵀ Q + W Wᵀ` with `Q = 1 - W Wᵀ`, SPD.
    k: Ldlt,
    nodes: usize,
}

impl Kcl {
    fn new(full: &Full, w: &Basis) -> Option<Self> {
        let nn = full.nodes;
        let mut l0 = vec![0.0; nn * nn];
        for &(a, b, _) in &full.segments {
            for (p, q, v) in [(a, a, 1.0), (b, b, 1.0), (a, b, -1.0), (b, a, -1.0)] {
                if p != NO && q != NO {
                    l0[p * nn + q] += v;
                }
            }
        }
        let w = w.vectors().to_vec();
        // L0 W and Wᵀ L0 W.
        let lw: Vec<Vec<f64>> = w
            .iter()
            .map(|v| {
                (0..nn)
                    .map(|i| (0..nn).map(|j| l0[i * nn + j] * v[j]).sum())
                    .collect()
            })
            .collect();
        let k = w.len();
        let mut wlw = vec![0.0; k * k];
        for a in 0..k {
            for b in 0..k {
                wlw[a * k + b] = w[a].iter().zip(&lw[b]).map(|(x, y)| x * y).sum();
            }
        }
        let mut packed = Vec::with_capacity(nn * (nn + 1) / 2);
        for i in 0..nn {
            for j in 0..=i {
                let mut v = l0[i * nn + j];
                for a in 0..k {
                    v -= w[a][i] * lw[a][j] + lw[a][i] * w[a][j];
                    v += w[a][i] * w[a][j];
                    for b in 0..k {
                        v += w[a][i] * wlw[a * k + b] * w[b][j];
                    }
                }
                packed.push(C::real(v));
            }
        }
        Some(Self {
            w,
            k: Ldlt::new(nn, packed)?,
            nodes: nn,
        })
    }

    fn project(&self, full: &Full, i: &[f64]) -> Vec<f64> {
        let c: Vec<C> = i.iter().map(|x| C::real(*x)).collect();
        let mut r: Vec<f64> = full.a_times(&c).into_iter().map(|c| c.re).collect();
        for v in &self.w {
            let d: f64 = v.iter().zip(&r).map(|(x, y)| x * y).sum();
            r.iter_mut().zip(v).for_each(|(x, y)| *x -= d * y);
        }
        let mut z: Vec<C> = r.into_iter().map(C::real).collect();
        if self.nodes > 0 {
            self.k.solve(&mut z, 0);
        }
        let at = full.at_times(&z);
        i.iter().zip(at).map(|(x, y)| x - y.re).collect()
    }
}

/// Factors of `G + sC` for one `s`: `R + sL` and the node matrix `Gn + A (R + sL)⁻¹ Aᵀ`.
struct Shifted {
    m: Ldlt,
    y: Option<Lu>,
}

/// A linear model `(G + sC) x = B u`, `y = Bᵀ x`: impedance `Z(s) = Bᵀ (G + sC)⁻¹ B`. Row-major
/// `G`, `C` (`n × n`) and `B` (`n × ports`).
#[derive(Clone, Debug, PartialEq)]
pub struct StateSpace {
    pub n: usize,
    pub ports: usize,
    pub g: Vec<f64>,
    pub c: Vec<f64>,
    pub b: Vec<f64>,
}

impl StateSpace {
    /// Impedance matrix at `f` Hz (row-major, ports × ports). `None`: singular or wrong sizes.
    ///
    /// ```
    /// use lohuwika_layout::peec::prima::StateSpace;
    /// // 2 Ω in series with 1 H: x = current, (2 + s) x = u... as G = [[0, 1], [-1, 2]].
    /// let m = StateSpace { n: 2, ports: 1, g: vec![0.0, 1.0, -1.0, 2.0],
    ///                      c: vec![0.0, 0.0, 0.0, 1.0], b: vec![1.0, 0.0] };
    /// let z = m.impedance(1.0 / (2.0 * std::f64::consts::PI)).unwrap();
    /// assert!((z[0].re - 2.0).abs() < 1e-12 && (z[0].im - 1.0).abs() < 1e-12);
    /// ```
    pub fn impedance(&self, f: f64) -> Option<Vec<C>> {
        let (n, np) = (self.n, self.ports);
        if self.g.len() != n * n || self.c.len() != n * n || self.b.len() != n * np {
            return None;
        }
        let w = 2.0 * std::f64::consts::PI * f;
        let a: Vec<C> = self
            .g
            .iter()
            .zip(&self.c)
            .map(|(g, c)| C::new(*g, w * c))
            .collect();
        let lu = Lu::new(n, a)?;
        let mut z = vec![C::ZERO; np * np];
        for k in 0..np {
            let rhs: Vec<C> = (0..n).map(|i| C::real(self.b[i * np + k])).collect();
            let x = lu.solve(&rhs);
            for j in 0..np {
                z[j * np + k] = (0..n).fold(C::ZERO, |s, i| s + x[i] * self.b[i * np + j]);
            }
        }
        if z.iter().any(|v| !(v.re.is_finite() && v.im.is_finite())) {
            return None;
        }
        Some(z)
    }
}

/// `0` and `per` points per decade from `lo` to `hi` (both included).
fn grid(lo: f64, hi: f64, per: u32) -> Vec<f64> {
    let decades = lohuwika_math::ln(hi / lo) / lohuwika_math::ln(10.0);
    let steps = (decades * f64::from(per) + 1e-9).floor() as u32;
    let mut out = vec![0.0];
    for k in 0..=steps {
        out.push(lo * lohuwika_math::powf(10.0, f64::from(k) / f64::from(per)));
    }
    out
}

/// Frequencies of the error (R3).
pub fn error_grid(fmax: f64) -> Vec<f64> {
    grid(
        fmax * lohuwika_math::powi(10.0, -SHIFT_DECADES),
        fmax,
        ERROR_PER_DECADE,
    )
}

/// Frequencies of the passivity check (R2).
pub fn passivity_grid(fmax: f64) -> Vec<f64> {
    grid(
        fmax * lohuwika_math::powi(10.0, -SHIFT_DECADES),
        10.0 * fmax,
        PASSIVITY_PER_DECADE,
    )
}

fn db(x: f64) -> f64 {
    20.0 * lohuwika_math::ln(x) / lohuwika_math::ln(10.0)
}

/// Error of `zr` against `z` in dB: largest `20 log10(1 + |Zr_ij - Z_ij| / sqrt(|Z_ii| |Z_jj|))`.
/// For a diagonal entry this bounds the difference of the magnitudes in dB.
pub fn error_db(z: &[C], zr: &[C], ports: usize) -> f64 {
    let mut worst = 0.0f64;
    for i in 0..ports {
        for j in 0..ports {
            let scale = (z[i * ports + i].abs() * z[j * ports + j].abs()).sqrt();
            let d = (zr[i * ports + j] - z[i * ports + j]).abs();
            let e = if d == 0.0 {
                0.0
            } else if scale > 0.0 {
                db(1.0 + d / scale)
            } else {
                f64::INFINITY
            };
            worst = worst.max(e);
        }
    }
    worst
}

/// Smallest eigenvalue of the Hermitian part of `z` (ports × ports).
pub fn min_re_eigenvalue(z: &[C], ports: usize) -> f64 {
    let n = 2 * ports;
    let mut m = vec![0.0; n * n];
    for i in 0..ports {
        for j in 0..ports {
            let (a, b) = (z[i * ports + j], z[j * ports + i]);
            let hr = 0.5 * (a.re + b.re);
            let hi = 0.5 * (a.im - b.im);
            m[i * n + j] = hr;
            m[(ports + i) * n + ports + j] = hr;
            m[(ports + i) * n + j] = hi;
            m[i * n + ports + j] = -hi;
        }
    }
    match symmetric_eigen(&m, n) {
        Some((w, _)) => w.first().copied().unwrap_or(0.0),
        None => f64::NAN,
    }
}

/// Result of the passivity check.
#[derive(Clone, Debug, PartialEq)]
pub struct Passivity {
    pub frequencies: usize,
    /// Smallest eigenvalue of `Re(Z)` in Ω over the grid and its frequency.
    pub min_eigenvalue: f64,
    pub at_hz: f64,
}

/// Passivity check (R2): `Re(Z)` (Hermitian part) positive semidefinite on
/// [`passivity_grid`]. E1144 names the first frequency where it fails.
///
/// ```
/// use lohuwika_layout::peec::prima::{check_passive, StateSpace};
/// // A -1 Ω resistor: rejected at 0 Hz.
/// let r = StateSpace { n: 1, ports: 1, g: vec![-1.0], c: vec![0.0], b: vec![1.0] };
/// let e = check_passive(&r, 1e9).unwrap_err();
/// assert_eq!(e.code, "E1144");
/// assert!(e.message.ends_with("at 0 Hz"));
/// ```
pub fn check_passive(model: &StateSpace, fmax: f64) -> Result<Passivity, LayoutError> {
    let list = passivity_grid(fmax);
    let mut best = (f64::INFINITY, 0.0);
    for f in &list {
        let z = model.impedance(*f).ok_or_else(|| {
            LayoutError::input("E1144", format!("model singular at {} Hz", fmt_hz(*f)))
        })?;
        let lam = min_re_eigenvalue(&z, model.ports);
        let top = z.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        if lam.is_nan() || lam < -PASSIVITY_TOLERANCE * top {
            return Err(LayoutError::input(
                "E1144",
                format!(
                    "model not passive: Re(Z) has eigenvalue {lam:.4e} ohm at {} Hz",
                    fmt_hz(*f)
                ),
            ));
        }
        if lam < best.0 {
            best = (lam, *f);
        }
    }
    Ok(Passivity {
        frequencies: list.len(),
        min_eigenvalue: best.0,
        at_hz: best.1,
    })
}

fn fmt_hz(f: f64) -> String {
    if f == 0.0 {
        "0".to_owned()
    } else {
        format!("{f:.6e}")
    }
}

/// The network of the board with the ports of `text` (R1). Errors E1141, E1143, E0950 and those
/// of `dc` pass through.
pub fn full_network(board: &Board, cfg: &Config, text: &str) -> Result<Full, LayoutError> {
    let mut list = ports(text, board, cfg)?;
    let mut terminals: Vec<String> = Vec::new();
    for p in &list {
        for t in [&p.plus, &p.minus] {
            if !terminals.contains(t) {
                terminals.push(t.clone());
            }
        }
    }
    let mut dc_cfg = cfg.dc.clone();
    dc_cfg.grid_mm = cfg.hf.peec_grid_mm;
    let h = dc_cfg.grid_mm;
    check_size(board, cfg)?;
    let place = |t: &str| {
        cfg.dc
            .sources
            .iter()
            .chain(&cfg.dc.sinks)
            .find(|p| p.name == t)
            .map_or_else(|| DcPlace::Pad(t.to_owned()), |p| p.place.clone())
    };
    // Every terminal as a sink: the copper parts with a terminal stay in the network.
    dc_cfg.sources.clear();
    dc_cfg.sinks = terminals
        .iter()
        .map(|t| DcPort {
            name: t.clone(),
            place: place(t),
            current: None,
            voltage: Some(0.0),
            resistance: None,
            line: 0,
        })
        .collect();
    let net = network(board, &dc_cfg)?;
    let term_node: BTreeMap<&str, usize> = net
        .ports
        .iter()
        .map(|p| (p.name.as_str(), p.node))
        .collect();
    // Two names of one node (a source and its pad) are one terminal: the first name.
    let first: BTreeMap<usize, String> = terminals
        .iter()
        .rev()
        .map(|t| (term_node[t.as_str()], t.clone()))
        .collect();
    terminals.retain(|t| first[&term_node[t.as_str()]] == *t);
    for p in &mut list {
        for t in [&mut p.plus, &mut p.minus] {
            let node = term_node[t.as_str()];
            t.clone_from(&first[&node]);
        }
    }
    // Compact numbers of the kept nodes, copper parts by union-find.
    let mut compact = vec![NO; net.nodes];
    let mut kept = 0;
    for n in 0..net.nodes {
        if net.solved[n] {
            compact[n] = kept;
            kept += 1;
        }
    }
    let elements: Vec<(usize, usize, f64)> = net
        .elements
        .iter()
        .filter(|e| net.solved[e.0])
        .map(|e| (compact[e.0], compact[e.1], e.2))
        .collect();
    let mut parent: Vec<usize> = (0..kept).collect();
    let pairs = net
        .segments
        .iter()
        .map(|s| (compact[s.a], compact[s.b]))
        .chain(elements.iter().map(|e| (e.0, e.1)));
    for (a, b) in pairs {
        let (a, b) = (
            crate::dc::root(&mut parent, a),
            crate::dc::root(&mut parent, b),
        );
        if a != b {
            parent[a.max(b)] = a.min(b);
        }
    }
    let node_of = |t: &str| compact[term_node[t]];
    let mut reference = vec![false; kept];
    let mut has_ref: BTreeMap<usize, usize> = BTreeMap::new();
    // Nodes joined by ports.
    let mut tied: Vec<usize> = (0..kept).collect();
    for p in &list {
        let (a, b) = (node_of(&p.plus), node_of(&p.minus));
        // The names as given, for the messages.
        let (plus, minus) = p.name.split_once(':').unwrap_or((&p.plus, &p.minus));
        let (plus, minus) = (plus.trim(), minus.trim());
        if a == b {
            return Err(LayoutError::input(
                "E1143",
                format!(
                    "port '{}': '{}' and '{}' are the same copper node",
                    p.name, plus, minus
                ),
            ));
        }
        let (ra, rb) = (
            crate::dc::root(&mut parent, a),
            crate::dc::root(&mut parent, b),
        );
        let (ta, tb) = (crate::dc::root(&mut tied, a), crate::dc::root(&mut tied, b));
        if ta == tb {
            return Err(LayoutError::input(
                "E1143",
                format!(
                    "port '{}' closes a loop with the ports before it: its voltage follows from \
                     them",
                    p.name
                ),
            ));
        }
        tied[ta.max(tb)] = ta.min(tb);
        if ra != rb {
            return Err(LayoutError::input(
                "E1143",
                format!(
                    "port '{}': '{}' and '{}' are not connected by copper",
                    p.name, plus, minus
                ),
            ));
        }
        if let std::collections::btree_map::Entry::Vacant(e) = has_ref.entry(rb) {
            e.insert(b);
            reference[b] = true;
        }
    }
    // Per piece of copper the first port; another port that no chain of ports joins with it.
    let mut first: BTreeMap<usize, (usize, &str)> = BTreeMap::new();
    let mut warnings = Vec::new();
    for p in &list {
        let b = node_of(&p.minus);
        let (piece, group) = (
            crate::dc::root(&mut parent, b),
            crate::dc::root(&mut tied, b),
        );
        let (group0, name0) = *first.entry(piece).or_insert((group, p.name.as_str()));
        if group != group0 {
            warnings.push(format!(
                "ports '{name0}' and '{}' are on the same copper without a common terminal: the \
                 model has no connection between them",
                p.name
            ));
        }
    }
    let mut unknown = vec![NO; kept];
    let mut nodes = 0;
    for (n, r) in reference.iter().enumerate() {
        if !r {
            unknown[n] = nodes;
            nodes += 1;
        }
    }
    let u = |n: usize| unknown[compact[n]];
    let segments: Vec<(usize, usize, f64)> = net
        .segments
        .iter()
        .map(|s| (u(s.a), u(s.b), s.ohm))
        .collect();
    guard(matrix_bytes(segments.len(), nodes), h)?;
    let inductance = inductances(&net);
    let port_nodes = list
        .iter()
        .map(|p| {
            (
                u(term_node[p.plus.as_str()]),
                u(term_node[p.minus.as_str()]),
            )
        })
        .collect();
    let elements = elements
        .into_iter()
        .map(|(a, b, g)| (unknown[a], unknown[b], g))
        .collect();
    Ok(Full {
        segments,
        inductance,
        elements,
        nodes,
        port_nodes,
        ports: list,
        terminals,
        grid_mm: h,
        warnings,
    })
}

/// SPICE name: letters, digits and `_`, other characters as `_`.
fn spice_name(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// Pin names of the subcircuit: `p_<terminal>`, unique.
pub fn pin_names(terminals: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in terminals {
        let base = format!("p_{}", spice_name(t));
        let mut name = base.clone();
        let mut k = 2;
        // SPICE names have no case.
        while out.iter().any(|o| o.eq_ignore_ascii_case(&name)) {
            name = format!("{base}_{k}");
            k += 1;
        }
        out.push(name);
    }
    out
}

/// Subcircuit of `model` (R2). States `s<i>`: a capacitor to ground for a dynamic state,
/// voltage-controlled current sources for `G` and `B`. Port `k`: node `u<k>` holds its current
/// (1 V = 1 A); `Gp<k>` draws that current from the plus pin into the minus pin, `Gv<k>` and
/// `Gy<k>_<i>` make `v(plus) - v(minus) = Σ B_ik v(s_i)` at node `u<k>`.
pub fn subcircuit(
    model: &StateSpace,
    name: &str,
    pins: &[String],
    ports: &[(usize, usize)],
    header: &[String],
) -> String {
    let (n, np) = (model.n, model.ports);
    let mut out = String::new();
    for h in header {
        out.push_str(&format!("* {h}\n"));
    }
    out.push_str(&format!(".subckt {name} {}\n", pins.join(" ")));
    for i in 0..n {
        let c = model.c[i * n + i];
        if c > 0.0 {
            out.push_str(&format!("Cs{} s{} 0 {c:e}\n", i + 1, i + 1));
        }
    }
    for i in 0..n {
        for j in 0..n {
            let g = model.g[i * n + j];
            if g != 0.0 {
                out.push_str(&format!(
                    "Gg{}_{} s{} 0 s{} 0 {g:e}\n",
                    i + 1,
                    j + 1,
                    i + 1,
                    j + 1
                ));
            }
        }
    }
    for (k, (p, m)) in ports.iter().enumerate() {
        let (pp, pm) = (&pins[*p], &pins[*m]);
        out.push_str(&format!("Gp{} {pp} {pm} u{} 0 1\n", k + 1, k + 1));
        out.push_str(&format!("Gv{} u{} 0 {pp} {pm} 1\n", k + 1, k + 1));
        for i in 0..n {
            let b = model.b[i * np + k];
            if b != 0.0 {
                out.push_str(&format!(
                    "Gb{}_{} 0 s{} u{} 0 {b:e}\n",
                    i + 1,
                    k + 1,
                    i + 1,
                    k + 1
                ));
                out.push_str(&format!(
                    "Gy{}_{} 0 u{} s{} 0 {b:e}\n",
                    k + 1,
                    i + 1,
                    k + 1,
                    i + 1
                ));
            }
        }
    }
    out.push_str(".ends\n");
    out
}

/// What `run` needs besides board and config.
#[derive(Clone, Debug, PartialEq)]
pub struct Request<'a> {
    /// `--reduce` as given.
    pub order: &'a str,
    /// `--ports` as given.
    pub ports: &'a str,
    /// `--fmax` as given; default [`DEFAULT_FMAX`].
    pub fmax: Option<&'a str>,
    /// `-o`: the subcircuit file.
    pub out: &'a Path,
    /// File name of the board, for the header.
    pub board_name: &'a str,
}

/// Values of `peec` with a direction for `--compare`: the error, lower is better.
pub fn direction(key: &str) -> Direction {
    match key {
        "max_error_db" | "error_db" => Direction::Lower,
        _ => Direction::None,
    }
}

/// Run the tool (R1 to R3): reduce, check passivity, measure the error, write the subcircuit.
pub fn run(board: &Board, cfg: &Config, req: &Request) -> Result<ToolOutput, LayoutError> {
    let start = Instant::now();
    let order = match req.order.trim().parse::<usize>() {
        Ok(k) if k >= 1 => k,
        _ => {
            return Err(usage(format!(
                "--reduce must be a whole number of states, at least 1, got '{}'",
                req.order
            )))
        }
    };
    let fmax = match req.fmax {
        None => DEFAULT_FMAX,
        Some(t) => match t.trim().parse::<f64>() {
            Ok(f) if FMAX_RANGE.contains(&f) => f,
            Ok(f) if f.is_finite() && f > 0.0 => {
                return Err(usage(format!(
                    "--fmax must be from 1e-3 Hz to 1e15 Hz, got '{t}'"
                )))
            }
            _ => {
                return Err(usage(format!(
                    "--fmax must be a frequency above 0 Hz, got '{t}'"
                )))
            }
        },
    };
    let full = full_network(board, cfg, req.ports)?;
    let model = full.reduce(order, fmax)?;
    let passive = check_passive(&model, fmax)?;
    let mut errors = Vec::new();
    let mut worst = (0.0f64, 0.0);
    for f in error_grid(fmax) {
        let z = full
            .impedance(f)
            .ok_or_else(|| failed(order, &format!("network singular at {} Hz", fmt_hz(f))))?;
        let zr = model
            .impedance(f)
            .ok_or_else(|| failed(order, &format!("model singular at {} Hz", fmt_hz(f))))?;
        let e = error_db(&z, &zr, full.ports.len());
        if e > worst.0 {
            worst = (e, f);
        }
        errors.push(J::obj([("freq_hz", J::Num(f)), ("error_db", J::Num(e))]));
    }
    let pins = pin_names(&full.terminals);
    let index = |t: &str| full.terminals.iter().position(|x| x == t).unwrap_or(0);
    let port_pins: Vec<(usize, usize)> = full
        .ports
        .iter()
        .map(|p| (index(&p.plus), index(&p.minus)))
        .collect();
    let stem = req
        .out
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = format!("peec_{}", spice_name(&stem));
    let header = vec![
        format!(
            "Reduced PEEC model of {} (LoHuWiKa#080, lohuwika layout peec)",
            req.board_name
        ),
        format!(
            "{order} current states (network: {} segments), {} node voltages; ports {}",
            full.size(),
            model.n - order,
            full.ports
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        format!(
            "Port impedance error up to {} Hz: {:.4} dB. Passive on {} frequencies.",
            fmt_hz(fmax),
            worst.0,
            passive.frequencies
        ),
        format!("Pins: {}", pins.join(" ")),
    ];
    let text = subcircuit(&model, &name, &pins, &port_pins, &header);
    let dynamic = (0..model.n)
        .filter(|i| model.c[i * model.n + i] > 0.0)
        .count();
    let port_json = full
        .ports
        .iter()
        .zip(&port_pins)
        .map(|(p, (a, b))| {
            J::obj([
                ("name", J::str(&p.name)),
                ("plus", J::str(&p.plus)),
                ("minus", J::str(&p.minus)),
                ("plus_pin", J::str(&pins[*a])),
                ("minus_pin", J::str(&pins[*b])),
            ])
        })
        .collect();
    std::fs::write(req.out, text).map_err(|e| {
        LayoutError::input(
            "E1145",
            format!("cannot write model '{}': {e}", req.out.display()),
        )
    })?;
    let seconds = start.elapsed().as_secs_f64();
    let results = J::obj([
        (
            "network",
            J::obj([
                ("peec_grid_mm", J::Num(full.grid_mm)),
                ("segments", J::count(full.segments.len())),
                ("nodes", J::count(full.nodes)),
            ]),
        ),
        (
            "reduced",
            J::obj([
                ("order", J::count(order)),
                ("node_voltages", J::count(model.n - order)),
                ("dynamic_states", J::count(dynamic)),
                ("subcircuit", J::str(&name)),
                ("pins", J::Arr(pins.iter().map(|p| J::str(p)).collect())),
                ("ports", J::Arr(port_json)),
            ]),
        ),
        ("fmax_hz", J::Num(fmax)),
        ("max_error_db", J::Num(worst.0)),
        ("max_error_at_hz", J::Num(worst.1)),
        ("errors", J::Arr(errors)),
        (
            "passivity",
            J::obj([
                ("passive", J::Bool(true)),
                ("frequencies", J::count(passive.frequencies)),
                ("min_eigenvalue_ohm", J::Num(passive.min_eigenvalue)),
                ("at_hz", J::Num(passive.at_hz)),
            ]),
        ),
        ("model", J::Str(file_name(req.out))),
        ("run_time_s", J::Num(seconds)),
    ]);
    Ok(ToolOutput {
        results,
        findings: Vec::new(),
        warnings: full.warnings,
    })
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}
