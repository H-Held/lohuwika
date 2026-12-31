// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Plate model of a board (LoHuWiKa#103 R2): structured grid of rectangular 4-node elements over
//! the board, shear-deformable (Mindlin-Reissner) bending with MITC4 assumed transverse shear
//! (no shear locking for thin boards), plus a plane-stress membrane part for the in-plane rigid
//! body modes. A flat symmetric plate does not couple bending and membrane, so both are solved
//! apart and merged. Consistent mass with rotary inertia; part masses lumped on nodes.
//! Units inside: m, kg, Pa. Grid coordinates in board mm.

use super::eigen::{self, Band, EigenError};

/// Shear correction factor of a homogeneous plate.
pub const SHEAR_FACTOR: f64 = 5.0 / 6.0;
/// Shift of the eigen solver: `-(2 pi 1 Hz)^2`. Below every rigid body mode (0 Hz).
pub const SHIFT: f64 = -39.478_417_604_357_43;

/// Isotropic plate material and thickness (SI units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Young's modulus in Pa.
    pub e: f64,
    pub nu: f64,
    /// Density in kg/m^3.
    pub rho: f64,
    /// Thickness in m.
    pub h: f64,
}

impl Material {
    /// Bending stiffness `D = E h^3 / (12 (1 - nu^2))`.
    pub fn d(&self) -> f64 {
        self.e * self.h * self.h * self.h / (12.0 * (1.0 - self.nu * self.nu))
    }
}

/// Structured grid: `nx x ny` cells of `dx x dy` mm from `(x0, y0)`; `active` per cell
/// (`j * nx + i`).
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub x0: f64,
    pub y0: f64,
    pub dx: f64,
    pub dy: f64,
    pub nx: usize,
    pub ny: usize,
    pub active: Vec<bool>,
}

impl Grid {
    /// Grid over `[x0, x0 + w] x [y0, y0 + hgt]` with cells of at most `size` mm; the box is
    /// split exactly, so rectangles keep their size. A cell is active when `inside` holds at
    /// its centre.
    pub fn new(
        (x0, y0): (f64, f64),
        (w, hgt): (f64, f64),
        size: f64,
        inside: &dyn Fn(f64, f64) -> bool,
    ) -> Grid {
        let nx = ((w / size) - 1e-9).ceil().max(1.0) as usize;
        let ny = ((hgt / size) - 1e-9).ceil().max(1.0) as usize;
        let (dx, dy) = (w / nx as f64, hgt / ny as f64);
        let mut active = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            for i in 0..nx {
                let (cx, cy) = (x0 + (i as f64 + 0.5) * dx, y0 + (j as f64 + 0.5) * dy);
                active.push(inside(cx, cy));
            }
        }
        Grid {
            x0,
            y0,
            dx,
            dy,
            nx,
            ny,
            active,
        }
    }

    pub fn cell(&self, i: usize, j: usize) -> bool {
        i < self.nx && j < self.ny && self.active[j * self.nx + i]
    }

    pub fn cells(&self) -> usize {
        self.active.iter().filter(|a| **a).count()
    }

    /// Board position of grid corner `(i, j)` in mm.
    pub fn corner(&self, i: usize, j: usize) -> (f64, f64) {
        (self.x0 + i as f64 * self.dx, self.y0 + j as f64 * self.dy)
    }
}

/// Held components of a node, as bits: deflection `W`, rotations `BX`, `BY` (`u = z beta_x`,
/// `v = z beta_y`), in-plane motion `U`, `V`.
pub mod hold {
    pub const W: u8 = 1;
    pub const BX: u8 = 2;
    pub const BY: u8 = 4;
    pub const U: u8 = 8;
    pub const V: u8 = 16;
    /// Point or ring support: deflection and in-plane motion held, rotations free.
    pub const PINNED: u8 = W | U | V;
    /// Everything held.
    pub const FIXED: u8 = W | BX | BY | U | V;
}

/// Bits of the bending components `w, beta_x, beta_y` and membrane components `u, v`.
const BENDING_BITS: [u8; 3] = [hold::W, hold::BX, hold::BY];
const MEMBRANE_BITS: [u8; 2] = [hold::U, hold::V];

/// Nodes of a grid: corners of active cells, numbered with the shorter grid direction
/// fastest (small band width).
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    pub grid: Grid,
    /// Grid corner `(i, j)` per node.
    pub nodes: Vec<(usize, usize)>,
    /// Node per grid corner `j * (nx + 1) + i`.
    pub node_at: Vec<Option<usize>>,
    /// Held components per node ([`hold`] bits).
    pub fix: Vec<u8>,
    /// Lumped part mass per node in kg.
    pub mass: Vec<f64>,
}

impl Plate {
    pub fn new(grid: Grid) -> Plate {
        let (nx, ny) = (grid.nx, grid.ny);
        let used = |i: usize, j: usize| {
            (i > 0 && j > 0 && grid.cell(i - 1, j - 1))
                || (i < nx && j > 0 && grid.cell(i, j - 1))
                || (i > 0 && j < ny && grid.cell(i - 1, j))
                || (i < nx && j < ny && grid.cell(i, j))
        };
        let mut node_at = vec![None; (nx + 1) * (ny + 1)];
        let mut nodes = Vec::new();
        let mut visit = |i: usize, j: usize| {
            if used(i, j) {
                node_at[j * (nx + 1) + i] = Some(nodes.len());
                nodes.push((i, j));
            }
        };
        if nx >= ny {
            for i in 0..=nx {
                for j in 0..=ny {
                    visit(i, j);
                }
            }
        } else {
            for j in 0..=ny {
                for i in 0..=nx {
                    visit(i, j);
                }
            }
        }
        let n = nodes.len();
        Plate {
            grid,
            nodes,
            node_at,
            fix: vec![0; n],
            mass: vec![0.0; n],
        }
    }

    pub fn node(&self, i: usize, j: usize) -> Option<usize> {
        if i > self.grid.nx || j > self.grid.ny {
            return None;
        }
        self.node_at[j * (self.grid.nx + 1) + i]
    }

    /// Board position of a node in mm.
    pub fn pos(&self, node: usize) -> (f64, f64) {
        let (i, j) = self.nodes[node];
        self.grid.corner(i, j)
    }

    /// Nodes on the free edge of the mesh (a corner with fewer than 4 active cells around).
    pub fn boundary(&self) -> Vec<usize> {
        let g = &self.grid;
        (0..self.nodes.len())
            .filter(|&n| {
                let (i, j) = self.nodes[n];
                let around = [
                    i > 0 && j > 0 && g.cell(i - 1, j - 1),
                    j > 0 && g.cell(i, j - 1),
                    i > 0 && g.cell(i - 1, j),
                    g.cell(i, j),
                ];
                around.iter().filter(|a| **a).count() < 4
            })
            .collect()
    }

    /// Nodes of the four corners of every active cell, in element order
    /// `(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)`.
    fn elements(&self) -> Vec<[usize; 4]> {
        let g = &self.grid;
        let mut out = Vec::with_capacity(g.cells());
        for j in 0..g.ny {
            for i in 0..g.nx {
                if g.cell(i, j) {
                    let n = |a, b| self.node(a, b).expect("corner of an active cell");
                    out.push([n(i, j), n(i + 1, j), n(i + 1, j + 1), n(i, j + 1)]);
                }
            }
        }
        out
    }

    /// Plate area in m^2.
    pub fn area_m2(&self) -> f64 {
        self.grid.cells() as f64 * self.grid.dx * self.grid.dy * 1e-6
    }
}

/// Kind of a mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Bending: deflection out of the board plane.
    OutOfPlane,
    /// Membrane: motion in the board plane.
    InPlane,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::OutOfPlane => "out_of_plane",
            Kind::InPlane => "in_plane",
        }
    }
}

/// One eigenmode.
#[derive(Clone, Debug, PartialEq)]
pub struct Mode {
    /// Eigenvalue `omega^2` in 1/s^2.
    pub lambda: f64,
    pub kind: Kind,
    /// Displacement per node: `(w, 0)` out of plane, `(u, v)` in plane; held nodes 0.
    pub shape: Vec<(f64, f64)>,
    /// Effective mass out of the plane divided by `total_mass`.
    pub mass_share: f64,
}

impl Mode {
    /// Frequency in Hz; round-off below 0 gives 0.
    pub fn frequency_hz(&self) -> f64 {
        self.lambda.max(0.0).sqrt() / std::f64::consts::TAU
    }

    /// Size of the displacement at a node.
    pub fn amplitude(&self, node: usize) -> f64 {
        let (a, b) = self.shape[node];
        (a * a + b * b).sqrt()
    }
}

const GAUSS: f64 = 0.577_350_269_189_625_8;
const CORNERS: [(f64, f64); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

fn gauss_points() -> [(f64, f64); 4] {
    [
        (-GAUSS, -GAUSS),
        (GAUSS, -GAUSS),
        (GAUSS, GAUSS),
        (-GAUSS, GAUSS),
    ]
}

/// Shape functions and their x, y derivatives at `(xi, eta)` of a `dx x dy` (m) element.
fn shape(xi: f64, eta: f64, dx: f64, dy: f64) -> ([f64; 4], [f64; 4], [f64; 4]) {
    let mut n = [0.0; 4];
    let mut nx = [0.0; 4];
    let mut ny = [0.0; 4];
    for (k, (a, b)) in CORNERS.iter().enumerate() {
        n[k] = 0.25 * (1.0 + a * xi) * (1.0 + b * eta);
        nx[k] = 0.25 * a * (1.0 + b * eta) * 2.0 / dx;
        ny[k] = 0.25 * b * (1.0 + a * xi) * 2.0 / dy;
    }
    (n, nx, ny)
}

/// `sum_g B^T D B w_g` with `B` rows of length `cols`.
fn add_btdb<const C: usize>(ke: &mut [[f64; C]; C], b: &[[f64; C]], d: &[Vec<f64>], w: f64) {
    let r = b.len();
    for p in 0..C {
        for q in 0..C {
            let mut s = 0.0;
            for i in 0..r {
                if b[i][p] == 0.0 {
                    continue;
                }
                for j in 0..r {
                    s += b[i][p] * d[i][j] * b[j][q];
                }
            }
            ke[p][q] += s * w;
        }
    }
}

/// Bending element (DOF per node `w, beta_x, beta_y`): stiffness and consistent mass.
fn bending_element(mat: &Material, dx: f64, dy: f64) -> ([[f64; 12]; 12], [[f64; 12]; 12]) {
    let d = mat.d();
    let nu = mat.nu;
    let db = vec![
        vec![d, d * nu, 0.0],
        vec![d * nu, d, 0.0],
        vec![0.0, 0.0, d * (1.0 - nu) / 2.0],
    ];
    let g = mat.e / (2.0 * (1.0 + nu));
    let ks = SHEAR_FACTOR * g * mat.h;
    let ds = vec![vec![ks, 0.0], vec![0.0, ks]];
    let det = dx * dy / 4.0;
    let mut k = [[0.0; 12]; 12];
    let mut m = [[0.0; 12]; 12];
    let rho_h = mat.rho * mat.h;
    let rot = mat.rho * mat.h * mat.h * mat.h / 12.0;
    // MITC4 tying strains: gamma_xz at edge mid points A (0, -1), C (0, 1); gamma_yz at
    // B (1, 0), D (-1, 0).
    let mut ga = [0.0; 12];
    ga[0] = -1.0 / dx;
    ga[3] = 1.0 / dx;
    ga[1] = 0.5;
    ga[4] = 0.5;
    let mut gc = [0.0; 12];
    gc[9] = -1.0 / dx;
    gc[6] = 1.0 / dx;
    gc[7] = 0.5;
    gc[10] = 0.5;
    let mut gb = [0.0; 12];
    gb[3] = -1.0 / dy;
    gb[6] = 1.0 / dy;
    gb[5] = 0.5;
    gb[8] = 0.5;
    let mut gd = [0.0; 12];
    gd[0] = -1.0 / dy;
    gd[9] = 1.0 / dy;
    gd[2] = 0.5;
    gd[11] = 0.5;
    for (xi, eta) in gauss_points() {
        let (n, nx, ny) = shape(xi, eta, dx, dy);
        let mut bb = [[0.0; 12]; 3];
        for c in 0..4 {
            bb[0][3 * c + 1] = nx[c];
            bb[1][3 * c + 2] = ny[c];
            bb[2][3 * c + 1] = ny[c];
            bb[2][3 * c + 2] = nx[c];
        }
        add_btdb(&mut k, &bb, &db, det);
        let mut bs = [[0.0; 12]; 2];
        for p in 0..12 {
            bs[0][p] = 0.5 * (1.0 - eta) * ga[p] + 0.5 * (1.0 + eta) * gc[p];
            bs[1][p] = 0.5 * (1.0 + xi) * gb[p] + 0.5 * (1.0 - xi) * gd[p];
        }
        add_btdb(&mut k, &bs, &ds, det);
        for a in 0..4 {
            for b in 0..4 {
                let nn = n[a] * n[b] * det;
                m[3 * a][3 * b] += rho_h * nn;
                m[3 * a + 1][3 * b + 1] += rot * nn;
                m[3 * a + 2][3 * b + 2] += rot * nn;
            }
        }
    }
    (k, m)
}

/// Membrane element (DOF per node `u, v`): plane stress stiffness and consistent mass.
fn membrane_element(mat: &Material, dx: f64, dy: f64) -> ([[f64; 8]; 8], [[f64; 8]; 8]) {
    let c = mat.e * mat.h / (1.0 - mat.nu * mat.nu);
    let dm = vec![
        vec![c, c * mat.nu, 0.0],
        vec![c * mat.nu, c, 0.0],
        vec![0.0, 0.0, c * (1.0 - mat.nu) / 2.0],
    ];
    let det = dx * dy / 4.0;
    let rho_h = mat.rho * mat.h;
    let mut k = [[0.0; 8]; 8];
    let mut m = [[0.0; 8]; 8];
    for (xi, eta) in gauss_points() {
        let (n, nx, ny) = shape(xi, eta, dx, dy);
        let mut bm = [[0.0; 8]; 3];
        for a in 0..4 {
            bm[0][2 * a] = nx[a];
            bm[1][2 * a + 1] = ny[a];
            bm[2][2 * a] = ny[a];
            bm[2][2 * a + 1] = nx[a];
        }
        add_btdb(&mut k, &bm, &dm, det);
        for a in 0..4 {
            for b in 0..4 {
                let nn = rho_h * n[a] * n[b] * det;
                m[2 * a][2 * b] += nn;
                m[2 * a + 1][2 * b + 1] += nn;
            }
        }
    }
    (k, m)
}

/// Assembled problem of one part (bending or membrane).
struct Part {
    k: Band,
    m: Band,
    /// Free DOF per node and component.
    dof: Vec<Option<usize>>,
    comps: usize,
}

fn assemble<const C: usize>(
    plate: &Plate,
    comps: usize,
    bits: &[u8],
    ke: &[[f64; C]; C],
    me: &[[f64; C]; C],
    lumped: &dyn Fn(usize) -> bool,
) -> Part {
    let mut dof = vec![None; plate.nodes.len() * comps];
    let mut n = 0;
    for (node, fix) in plate.fix.iter().enumerate() {
        for (c, bit) in bits.iter().enumerate() {
            if fix & bit == 0 {
                dof[node * comps + c] = Some(n);
                n += 1;
            }
        }
    }
    let elements = plate.elements();
    let mut b = 0;
    for e in &elements {
        let ids: Vec<usize> = e
            .iter()
            .flat_map(|&nd| (0..comps).map(move |c| nd * comps + c))
            .filter_map(|g| dof[g])
            .collect();
        if let (Some(lo), Some(hi)) = (ids.iter().min(), ids.iter().max()) {
            b = b.max(hi - lo);
        }
    }
    let mut k = Band::new(n, b);
    let mut m = Band::new(n, b);
    for e in &elements {
        let ids: Vec<Option<usize>> = e
            .iter()
            .flat_map(|&nd| (0..comps).map(move |c| nd * comps + c))
            .map(|g| dof[g])
            .collect();
        for p in 0..C {
            let Some(gp) = ids[p] else { continue };
            for q in 0..=p {
                let Some(gq) = ids[q] else { continue };
                k.add(gp, gq, ke[p][q]);
                m.add(gp, gq, me[p][q]);
            }
        }
    }
    for (node, &mass) in plate.mass.iter().enumerate() {
        if mass == 0.0 {
            continue;
        }
        for c in 0..comps {
            if lumped(c) {
                if let Some(g) = dof[node * comps + c] {
                    m.add(g, g, mass);
                }
            }
        }
    }
    Part { k, m, dof, comps }
}

/// Total mass in kg: plate plus part masses on nodes.
pub fn total_mass(plate: &Plate, mat: &Material) -> f64 {
    plate.area_m2() * mat.rho * mat.h + plate.mass.iter().sum::<f64>()
}

/// The `p` lowest modes, bending and membrane merged by frequency.
pub fn solve(plate: &Plate, mat: &Material, p: usize) -> Result<Vec<Mode>, EigenError> {
    let (dx, dy) = (plate.grid.dx * 1e-3, plate.grid.dy * 1e-3);
    let total = total_mass(plate, mat);
    let mut modes = Vec::new();

    let (kb, mb) = bending_element(mat, dx, dy);
    let bend = assemble(plate, 3, &BENDING_BITS, &kb, &mb, &|c| c == 0);
    for (lambda, x) in eigen::lowest(&bend.k, &bend.m, p, SHIFT)? {
        let shape: Vec<(f64, f64)> = (0..plate.nodes.len())
            .map(|nd| (bend.dof[nd * bend.comps].map_or(0.0, |g| x[g]), 0.0))
            .collect();
        // Participation out of plane: x^T M r with r = 1 on every free w.
        let mut mx = vec![0.0; x.len()];
        bend.m.mul(&x, &mut mx);
        let gamma: f64 = (0..plate.nodes.len())
            .filter_map(|nd| bend.dof[nd * bend.comps])
            .map(|g| mx[g])
            .sum();
        modes.push(Mode {
            lambda,
            kind: Kind::OutOfPlane,
            shape,
            mass_share: gamma * gamma / total,
        });
    }

    let (km, mm) = membrane_element(mat, dx, dy);
    let memb = assemble(plate, 2, &MEMBRANE_BITS, &km, &mm, &|_| true);
    for (lambda, x) in eigen::lowest(&memb.k, &memb.m, p, SHIFT)? {
        let shape = (0..plate.nodes.len())
            .map(|nd| {
                let at = |c: usize| memb.dof[nd * 2 + c].map_or(0.0, |g| x[g]);
                (at(0), at(1))
            })
            .collect();
        modes.push(Mode {
            lambda,
            kind: Kind::InPlane,
            shape,
            mass_share: 0.0,
        });
    }
    modes.sort_by(|a, b| a.lambda.total_cmp(&b.lambda));
    modes.truncate(p);
    Ok(modes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fr4() -> Material {
        Material {
            e: 22e9,
            nu: 0.15,
            rho: 1900.0,
            h: 1.6e-3,
        }
    }

    #[test]
    fn element_matrices_are_symmetric_and_rigid_modes_have_no_energy() {
        let (k, m) = bending_element(&fr4(), 2e-3, 3e-3);
        for p in 0..12 {
            for q in 0..12 {
                assert!((k[p][q] - k[q][p]).abs() <= 1e-9 * k[p][p].abs());
                assert!((m[p][q] - m[q][p]).abs() <= 1e-18);
            }
        }
        // Rigid tilt: w = x, beta_x = -1 (corner x = +-1 mm).
        let mut x = [0.0; 12];
        for (c, (a, _)) in CORNERS.iter().enumerate() {
            x[3 * c] = a * 1e-3;
            x[3 * c + 1] = -1.0;
        }
        let e: f64 = (0..12)
            .flat_map(|p| (0..12).map(move |q| (p, q)))
            .map(|(p, q)| x[p] * k[p][q] * x[q])
            .sum();
        assert!(e.abs() < 1e-6 * k[0][0], "{e}");
    }

    #[test]
    fn grid_splits_box_exactly() {
        let g = Grid::new((0.0, 0.0), (100.0, 80.0), 2.5, &|_, _| true);
        assert_eq!((g.nx, g.ny), (40, 32));
        assert!((g.dx - 2.5).abs() < 1e-12 && (g.dy - 2.5).abs() < 1e-12);
        let p = Plate::new(g);
        assert_eq!(p.nodes.len(), 41 * 33);
        assert_eq!(p.boundary().len(), 2 * 40 + 2 * 32);
    }

    #[test]
    fn a_missing_cell_takes_no_node_of_its_own_and_adds_boundary() {
        // 3 x 3 cells without the middle one: all 16 nodes stay, all on an edge.
        let g = Grid::new((0.0, 0.0), (3.0, 3.0), 1.0, &|x, y| (x, y) != (1.5, 1.5));
        let p = Plate::new(g);
        assert_eq!(
            (p.grid.cells(), p.nodes.len(), p.boundary().len()),
            (8, 16, 16)
        );
        // Without a corner cell its outer corner has no node.
        let g = Grid::new((0.0, 0.0), (2.0, 2.0), 1.0, &|x, y| (x, y) != (0.5, 0.5));
        let p = Plate::new(g);
        assert_eq!(p.node(0, 0), None);
        assert_eq!(p.node(3, 0), None);
        assert_eq!(p.nodes.len(), 8);
        assert_eq!(p.area_m2(), 3e-6);
    }

    #[test]
    fn an_eigenvalue_gives_its_frequency_and_a_negative_one_zero() {
        let mode = |lambda: f64| Mode {
            lambda,
            kind: Kind::OutOfPlane,
            shape: vec![(3.0, 4.0)],
            mass_share: 0.0,
        };
        let tau = std::f64::consts::TAU;
        assert!((mode(tau * tau * 100.0).frequency_hz() - 10.0).abs() < 1e-12);
        assert_eq!(mode(-1e-6).frequency_hz(), 0.0);
        assert_eq!(mode(0.0).amplitude(0), 5.0);
    }

    #[test]
    fn the_stiffness_of_a_plate_follows_the_cube_of_its_thickness() {
        // D = E h³ / (12 (1 - nu²)) = 12e9 * 1e-9 / (12 * 0.75) = 4/3.
        let m = Material {
            e: 12e9,
            nu: 0.5,
            rho: 1.0,
            h: 1e-3,
        };
        assert!((m.d() - 4.0 / 3.0).abs() < 1e-12);
    }
}
