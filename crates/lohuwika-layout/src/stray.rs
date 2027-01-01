// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `stray` (LoHuWiKa#110): voltage that the stray field of the inductors induces in sensitive
//! tracks, and the bad spots around them. An estimate to compare placements, not a field solution.
//!
//! The voltage of a track is `|dI/dt| * |integral of A along the track|`, with the vector potential
//! `A` for 1 A in the inductor. Sources: a point dipole, straight wires (Neumann's formula), and
//! their images in a plane that conducts perfectly. All assumptions: `docs/api/layout.md`.

use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::path::Path;

use lohuwika_libformat::part::{InductorInfo, SpiralGeometry};
use lohuwika_math::{cos, ln, sin};

use crate::board::{Board, Footprint, Side, Track};
use crate::config::{Config, StrayInductor};
use crate::copper::in_polygon;
use crate::dc::raster::physical_layers;
use crate::geom::{self, Pt};
use crate::info::natural_cmp;
use crate::json::{fmt4, J};
use crate::loops::Simulation;
use crate::{Direction, LayoutError, ToolOutput};

/// Entries in `victims` (R4).
const WORST: usize = 10;
/// Line of the answer without victims.
pub const NO_VICTIMS: &str = "stray: no victim nets configured";
/// Permeability of vacuum over 4 pi, H/m.
const MU0_4PI: f64 = 1e-7;
const MU0: f64 = 4.0 * PI * MU0_4PI;
/// Relative permeability of a power ferrite at low frequency.
const FERRITE: f64 = 2000.0;
/// Cross-section of the centre leg as a part of the body seen along its axis.
const CENTRE_LEG: f64 = 0.2;
/// Field outside of a flat, highly permeable surface against the same current in air.
const CORE_IMAGE: f64 = 2.0;
/// Equivalent radius of a flat conductor for its own field (geometric mean distance), of its width.
const STRIP_RADIUS: f64 = 0.2235;
/// Largest opening in a plane that still counts as solid, mm.
const OPENING: f64 = 3.0;
/// Board thickness when the file has none, mm.
const THICKNESS: f64 = 1.6;
/// Pieces of an arc track.
const ARC_PIECES: usize = 16;
/// Sides of the polygon for a round turn.
const RING_SIDES: usize = 72;
/// Radius of a wire of unknown thickness, m. It only keeps the field finite on the wire itself.
const THIN_WIRE: f64 = 1e-6;

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn along(p: V3, d: V3, k: f64) -> V3 {
    [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + d[2] * k]
}

/// Source of the field for 1 A in the inductor. Metres; z away from the board.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    /// Magnetic moment in m² (A·m² per A) at a point.
    Dipole { moment: V3, at: V3 },
    /// Straight wire with a current in A per A, and its equivalent radius.
    Wire {
        current: f64,
        from: V3,
        to: V3,
        radius: f64,
    },
}

impl Source {
    /// The image in a perfect conductor at the height `z`: together with the source, no field
    /// goes through the plane.
    fn image(self, z: f64) -> Source {
        let flip = |p: V3| [p[0], p[1], 2.0 * z - p[2]];
        match self {
            Source::Dipole { moment: m, at } => Source::Dipole {
                moment: [m[0], m[1], -m[2]],
                at: flip(at),
            },
            Source::Wire {
                current,
                from,
                to,
                radius,
            } => Source::Wire {
                current: -current,
                from: flip(from),
                to: flip(to),
                radius,
            },
        }
    }

    /// Integral of the vector potential along the line `a` to `b`, Wb per A.
    fn coupling(&self, a: V3, b: V3) -> f64 {
        let d = sub(b, a);
        let length = dot(d, d).sqrt();
        if length == 0.0 {
            return 0.0;
        }
        let u = along([0.0; 3], d, 1.0 / length);
        match *self {
            // A = mu0 / 4pi * m x r / r³. On a line (m x r)·u is constant, the rest has a closed form.
            Source::Dipole { moment: m, at } => {
                let r = sub(a, at);
                let cross = [
                    m[1] * r[2] - m[2] * r[1],
                    m[2] * r[0] - m[0] * r[2],
                    m[0] * r[1] - m[1] * r[0],
                ];
                let (square, near) = (dot(r, r), dot(r, u));
                let off = square - near * near;
                // On a line through the dipole the field has no part along the line.
                if off <= 1e-18 {
                    return 0.0;
                }
                let part = |t: f64| (t + near) / (off * (square + 2.0 * near * t + t * t).sqrt());
                MU0_4PI * dot(cross, u) * (part(length) - part(0.0))
            }
            // Neumann: the inner integral has a closed form, the outer one is a midpoint sum.
            Source::Wire {
                current,
                from,
                to,
                radius,
            } => {
                let w = sub(to, from);
                let own = dot(w, w).sqrt();
                let parallel = dot(w, u);
                if own == 0.0 || parallel.abs() < 1e-12 * own {
                    return 0.0;
                }
                let inner = |t: f64| {
                    let p = along(a, u, t);
                    let to_end = |e: V3| {
                        let r = sub(p, e);
                        (dot(r, r) + radius * radius).sqrt()
                    };
                    let sum = to_end(from) + to_end(to);
                    ln((sum + own) / (sum - own))
                };
                // Steps of 0.1 mm, but not too few or too many.
                let n = (length / 1e-4).ceil().clamp(200.0, 5000.0) as usize;
                let step = length / n as f64;
                let sum: f64 = (0..n).map(|k| inner((k as f64 + 0.5) * step)).sum();
                MU0_4PI * current * parallel / own * sum * step
            }
        }
    }
}

/// Closed line of wires through `corners`.
fn closed(corners: &[V3], current: f64, radius: f64) -> impl Iterator<Item = Source> + '_ {
    corners.iter().enumerate().map(move |(k, p)| Source::Wire {
        current,
        from: *p,
        to: corners[(k + 1) % corners.len()],
        radius,
    })
}

/// Place of a part and its frame: mm on the board, metres for the sources.
struct Frame<'a> {
    part: &'a Footprint,
    centre: Pt,
    /// Size of the body in the part frame, x and y, mm.
    body: Pt,
    height: f64,
}

impl Frame<'_> {
    /// Point on the board for a place in the part frame, from the centre of the body.
    fn on_board(&self, local: Pt) -> Pt {
        geom::to_board(local, self.centre, self.part.rotation)
    }

    /// Right-handed coordinates in metres: y up on the board, z away from the side of the part.
    fn space(&self, at: Pt, z: f64) -> V3 {
        let y = match self.part.side {
            Side::Front => -at.1,
            Side::Back => at.1,
        };
        [at.0 * 1e-3, y * 1e-3, z * 1e-3]
    }

    /// Directions of the part axes x, y, z in [`Frame::space`], right-handed.
    fn axes(&self) -> [V3; 3] {
        let (x, y) = geom::rotate((1.0, 0.0), self.part.rotation);
        let x = self.space((x * 1e3, y * 1e3), 0.0);
        [x, [-x[1], x[0], 0.0], [0.0, 0.0, 1.0]]
    }

    /// Corners of a rectangle around the centre, on the board.
    fn corners(&self, (w, h): Pt) -> Vec<Pt> {
        let (w, h) = (w / 2.0, h / 2.0);
        [(-w, -h), (w, -h), (w, h), (-w, h)]
            .map(|p| self.on_board(p))
            .to_vec()
    }
}

/// `REF` of an inductor by its name: `L` and a number.
fn is_inductor(reference: &str) -> bool {
    let number = reference.strip_prefix('L').unwrap_or("");
    number.starts_with(|c: char| c.is_ascii_digit())
}

/// Size and place of the body: config, spiral geometry, else the box around the pads and half of
/// its smaller side as the height. `None`: no size.
fn frame<'a>(part: &'a Footprint, l: &StrayInductor, info: &InductorInfo) -> Option<Frame<'a>> {
    let mut frame = Frame {
        part,
        centre: part.pos,
        body: (0.0, 0.0),
        height: 0.0,
    };
    if let Some(s) = &info.spiral {
        // Flat copper around the origin of the footprint.
        let d = s.outer_diameter * 1e3;
        frame.body = (d, d);
        return Some(frame);
    }
    let local = |p: Pt| geom::rotate((p.0 - part.pos.0, p.1 - part.pos.1), -part.rotation);
    let mut points = part.pads.iter().flat_map(|p| p.corners()).map(local);
    if let Some(first) = points.next() {
        let mut b = geom::BBox::of(first);
        points.for_each(|p| b.add(p));
        frame.body = (b.width(), b.height());
        let middle = ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0);
        frame.centre = geom::to_board(middle, part.pos, part.rotation);
    }
    frame.body = l.body_mm.unwrap_or(frame.body);
    let smaller = frame.body.0.min(frame.body.1);
    frame.height = l.height_mm.unwrap_or(smaller / 2.0);
    (smaller > 0.0).then_some(frame)
}

/// The turns of a spiral as rings, evenly between the outer and the inner diameter.
fn rings(s: &SpiralGeometry, frame: &Frame<'_>) -> Vec<Source> {
    let sides = match s.shape.as_str() {
        "hexagonal" => 6,
        "octagonal" => 8,
        _ => 4,
    };
    let count = s.turns.ceil().clamp(1.0, 1000.0) as usize;
    let current = s.turns / count as f64;
    let outer = s.outer_diameter - s.trace_width;
    let inner = (s.inner_diameter + s.trace_width).min(outer);
    let half = PI / sides as f64;
    let mut out = Vec::new();
    for k in 0..count {
        let share = if count > 1 {
            k as f64 / (count - 1) as f64
        } else {
            0.5
        };
        let r = (outer + (inner - outer) * share) * 1e3 / 2.0 / cos(half);
        let corners: Vec<V3> = (0..sides)
            .map(|j| {
                let a = half * (2 * j + 1) as f64;
                frame.space(frame.on_board((r * cos(a), r * sin(a))), 0.0)
            })
            .collect();
        out.extend(closed(&corners, current, s.trace_width * STRIP_RADIUS));
    }
    out
}

/// Round turn around `at`, normal to the part axis `axis`, as a polygon of the same area.
fn round_turn(axes: [V3; 3], axis: usize, at: V3, radius: f64, current: f64) -> Vec<Source> {
    let step = 2.0 * PI / RING_SIDES as f64;
    let r = radius * (step / sin(step)).sqrt();
    let (e1, e2) = (axes[(axis + 1) % 3], axes[(axis + 2) % 3]);
    let corners: Vec<V3> = (0..RING_SIDES)
        .map(|k| {
            let a = step * k as f64;
            along(along(at, e1, r * cos(a)), e2, r * sin(a))
        })
        .collect();
    closed(&corners, current, THIN_WIRE).collect()
}

/// Field of the air gap: the ampere turns that drop outside of the core, as a current around the body.
///
/// Magnetic circuit of a core with two halves, a centre leg and a return over the outer legs. The
/// turns follow from the inductance at 0 A. The halves have the magnetic voltage `U` against each
/// other that drops in the return path: with the gap in the outer legs almost all of `N I`, with the
/// gap in the centre leg only the small part of the ferrite. Outside of a surface with a step `U`
/// the field is that of a current `U` along the step.
fn gap_field(info: &InductorInfo, frame: &Frame<'_>, axis: usize) -> Vec<Source> {
    let outer = match info.gap_position.as_deref() {
        Some("outer_leg") => true,
        Some("center_leg") => false,
        _ => return Vec::new(),
    };
    let gap = info.gap_width_mm.unwrap_or(0.0) * 1e-3;
    let Some(&(_, inductance)) = info.l_vs_current.first() else {
        return Vec::new();
    };
    if gap <= 0.0 {
        return Vec::new();
    }
    let size = [frame.body.0, frame.body.1, frame.height].map(|v| v * 1e-3);
    let (e1, e2) = ((axis + 1) % 3, (axis + 2) % 3);
    let leg = CENTRE_LEG * size[e1] * size[e2];
    let centre = size[axis] / FERRITE;
    let back = (size[axis] + size[e1].max(size[e2])) / FERRITE;
    let total = gap + centre + back;
    let turns = (inductance * total / (MU0 * leg)).sqrt();
    let outside = if outer { gap + back } else { back };
    let current = CORE_IMAGE * turns * outside / total;
    let axes = frame.axes();
    let middle = frame.space(frame.centre, frame.height / 2.0);
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(u, v)| {
        let p = along(middle, axes[e1], u * size[e1]);
        along(p, axes[e2], v * size[e2])
    });
    closed(&corners, current, gap * STRIP_RADIUS).collect()
}

/// Keys without which [`gap_field`] leaves out the field of an air gap that the part has. A width of 0
/// is no gap.
fn missing_gap_data(info: &InductorInfo) -> Vec<&'static str> {
    let place = info.gap_position.as_deref();
    let width = info.gap_width_mm;
    // Turns on the board have no core; `none` says that there is no gap.
    let gap = place.is_some() || width.is_some();
    if info.spiral.is_some() || !gap || place == Some("none") || width.is_some_and(|w| w <= 0.0) {
        return Vec::new();
    }
    let keys = [
        ("gap_position", place.is_none()),
        ("gap_width_mm", width.is_none()),
        ("l_vs_current", info.l_vs_current.is_empty()),
    ];
    keys.iter().filter(|k| k.1).map(|k| k.0).collect()
}

/// All sources of an inductor for 1 A.
fn sources(info: &InductorInfo, frame: &Frame<'_>) -> Vec<Source> {
    if let Some(s) = &info.spiral {
        return rings(s, frame);
    }
    let axis = match info.stray_axis.as_deref() {
        Some("x") => 0,
        Some("y") => 1,
        _ => 2,
    };
    let mut out = gap_field(info, frame, axis);
    let m = info.stray_dipole.unwrap_or(0.0);
    if m > 0.0 {
        let axes = frame.axes();
        let n = axes[axis];
        let at = frame.space(frame.centre, frame.height / 2.0);
        if let (Some(back), Some(_)) = (info.winding_return_radius, &info.winding_return) {
            // The winding is one turn of the area `m` around the ring. The return wire runs back at
            // its own radius. Both at half height: the winding is spread over the whole ring.
            out.extend(round_turn(axes, axis, at, (m / PI).sqrt(), 1.0));
            out.extend(round_turn(axes, axis, at, back, -1.0));
            return out;
        }
        let moment = along([0.0; 3], n, m);
        out.push(Source::Dipole { moment, at });
        if info.winding_return.as_deref() == Some("top") {
            // The winding is one turn around the ring at half height, the return on the ring runs back.
            let half = [frame.body.0, frame.body.1, frame.height][axis] / 2.0 * 1e-3;
            out.push(Source::Dipole {
                moment: along([0.0; 3], n, -m),
                at: along(at, n, half),
            });
        }
    }
    out
}

/// Copper of all zones on one layer.
struct Plane<'a> {
    layer: &'a str,
    /// From the front, mm.
    depth: f64,
    fills: Vec<&'a [Pt]>,
}

/// Copper layers with their distance from the front in mm, evenly spaced like in `dc`.
fn depths(board: &Board) -> Vec<(String, f64)> {
    let layers = physical_layers(board);
    let gaps = layers.len().saturating_sub(1).max(1) as f64;
    let step = board.thickness_mm.unwrap_or(THICKNESS) / gaps;
    let deep = layers.into_iter().enumerate();
    deep.map(|(k, (name, _))| (name, k as f64 * step)).collect()
}

/// The planes, and whether a zone without a fill is there (then its outline counts).
fn planes<'a>(board: &'a Board, layers: &'a [(String, f64)]) -> (Vec<Plane<'a>>, bool) {
    let mut unfilled = false;
    let mut out = Vec::new();
    for (layer, depth) in layers {
        let mut fills: Vec<&[Pt]> = Vec::new();
        for z in board.zones.iter().filter(|z| !z.rule_area) {
            if z.fills.is_empty() {
                let here = |l: &String| match l.as_str() {
                    "*.Cu" => true,
                    "F&B.Cu" => layer == "F.Cu" || layer == "B.Cu",
                    l => l == layer,
                };
                if z.layers.iter().any(here) && z.outline.len() >= 3 {
                    unfilled = true;
                    fills.push(&z.outline);
                }
            }
            let on = z.fills.iter().filter(|(l, _)| l == layer);
            fills.extend(on.map(|(_, p)| p.as_slice()));
        }
        if !fills.is_empty() {
            out.push(Plane {
                layer,
                depth: *depth,
                fills,
            });
        }
    }
    (out, unfilled)
}

/// What a plane has under a part.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Under {
    Solid,
    /// Longest opening in mm.
    Open(f64),
    /// Less than half of the body.
    Missing,
}

impl Plane<'_> {
    /// Look at the plane under the body in steps of 0.1 mm (at most 1000 per side).
    fn under(&self, frame: &Frame<'_>) -> Under {
        let (w, h) = frame.body;
        let step = 0.1_f64.max(w.max(h) / 1000.0);
        let (nx, ny) = ((w / step).ceil() as usize, (h / step).ceil() as usize);
        let (dx, dy) = (w / nx as f64, h / ny as f64);
        let mut copper = vec![false; nx * ny];
        for fill in &self.fills {
            let local = |p: &Pt| {
                let p = (p.0 - frame.centre.0, p.1 - frame.centre.1);
                let p = geom::rotate(p, -frame.part.rotation);
                (p.0 + w / 2.0, p.1 + h / 2.0)
            };
            let points: Vec<Pt> = fill.iter().map(local).collect();
            for row in 0..ny {
                let y = (row as f64 + 0.5) * dy;
                let mut cuts = Vec::new();
                for (k, a) in points.iter().enumerate() {
                    let b = points[(k + 1) % points.len()];
                    if (a.1 > y) != (b.1 > y) {
                        cuts.push(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0));
                    }
                }
                cuts.sort_by(f64::total_cmp);
                for pair in cuts.chunks_exact(2) {
                    let cell = |x: f64| (x / dx - 0.5).ceil().clamp(0.0, nx as f64) as usize;
                    let (from, to) = (cell(pair[0]), cell(pair[1]));
                    copper[row * nx + from..row * nx + to.max(from)].fill(true);
                }
            }
        }
        if 2 * copper.iter().filter(|c| **c).count() < copper.len() {
            return Under::Missing;
        }
        let mut longest = 0.0_f64;
        for start in 0..copper.len() {
            if copper[start] {
                continue;
            }
            copper[start] = true;
            let mut todo = vec![start];
            let (mut low, mut high) = ((nx, ny), (0, 0));
            while let Some(k) = todo.pop() {
                let (x, y) = (k % nx, k / nx);
                low = (low.0.min(x), low.1.min(y));
                high = (high.0.max(x), high.1.max(y));
                for v in y.saturating_sub(1)..=(y + 1).min(ny - 1) {
                    for u in x.saturating_sub(1)..=(x + 1).min(nx - 1) {
                        let k = v * nx + u;
                        if !copper[k] {
                            copper[k] = true;
                            todo.push(k);
                        }
                    }
                }
            }
            let size = (
                (high.0 - low.0 + 1) as f64 * dx,
                (high.1 - low.1 + 1) as f64 * dy,
            );
            longest = longest.max(geom::dist((0.0, 0.0), size));
        }
        if longest > OPENING {
            Under::Open(longest)
        } else {
            Under::Solid
        }
    }

    /// Whether the plane goes along a track: no opening above [`OPENING`], and more than half of it.
    fn follows(&self, points: &[Pt]) -> bool {
        let (mut open, mut run, mut total) = (0.0, 0.0_f64, 0.0);
        for w in points.windows(2) {
            let length = geom::dist(w[0], w[1]);
            let n = (length / 0.1).ceil().max(1.0) as usize;
            let step = length / n as f64;
            total += length;
            for k in 0..n {
                let t = (k as f64 + 0.5) / n as f64;
                let p = (
                    w[0].0 + (w[1].0 - w[0].0) * t,
                    w[0].1 + (w[1].1 - w[0].1) * t,
                );
                if self.fills.iter().any(|f| in_polygon(p, f)) {
                    run = 0.0;
                } else {
                    run += step;
                    open += step;
                    if run > OPENING {
                        return false;
                    }
                }
            }
        }
        2.0 * open < total
    }
}

/// An inductor with data, ready to use.
struct Ready<'a> {
    name: &'a str,
    info: InductorInfo,
    frame: Frame<'a>,
    sources: Vec<Source>,
    /// Steepest current, A/s; `None`: not known.
    slope: Option<f64>,
    /// Planes that are solid under the part: distance from its side in mm, nearest first.
    shields: Vec<(f64, usize)>,
    /// Height of the air gap above the board, mm.
    gap_height: f64,
    worst: f64,
}

/// Effect of the planes on a pair of inductor and track.
#[derive(Clone, Copy, PartialEq)]
enum Shield {
    None,
    /// Both on the same side of a plane at this distance in mm.
    Below(f64),
    /// The plane lies between them.
    Between,
}

/// Distance of a layer from the side of the part, mm.
fn from_side(side: Side, depth: f64, board: f64) -> f64 {
    match side {
        Side::Front => depth,
        Side::Back => board - depth,
    }
}

fn points(t: &Track) -> Vec<Pt> {
    match t.mid {
        Some(m) => geom::arc_points(t.start, m, t.end, ARC_PIECES),
        None => vec![t.start, t.end],
    }
}

/// Distance of two straight pieces.
fn apart(a: (Pt, Pt), b: (Pt, Pt)) -> f64 {
    let turn = |p: Pt, q: Pt, r: Pt| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    if turn(a.0, a.1, b.0) * turn(a.0, a.1, b.1) < 0.0
        && turn(b.0, b.1, a.0) * turn(b.0, b.1, a.1) < 0.0
    {
        return 0.0;
    }
    let to = |p: Pt, s: (Pt, Pt)| geom::dist(p, geom::foot(p, s.0, s.1));
    to(a.0, b).min(to(a.1, b)).min(to(b.0, a)).min(to(b.1, a))
}

/// Where the air gap is, seen from above: the outline of the body, or the area of the centre leg.
struct Gap {
    corners: Vec<Pt>,
    filled: bool,
}

impl Gap {
    fn of(l: &Ready<'_>) -> Option<Self> {
        let filled = match l.info.gap_position.as_deref()? {
            "outer_leg" => false,
            "center_leg" => true,
            _ => return None,
        };
        let (w, h) = l.frame.body;
        let side = CENTRE_LEG.sqrt();
        let size = if filled { (w * side, h * side) } else { (w, h) };
        Some(Self {
            corners: l.frame.corners(size),
            filled,
        })
    }

    /// Distance of a line (`filled`: an area) to the gap, seen from above.
    fn distance(&self, line: &[Pt], filled: bool) -> f64 {
        let Some(&first) = line.first() else {
            return f64::INFINITY;
        };
        if self.filled && in_polygon(first, &self.corners)
            || filled && in_polygon(self.corners[0], line)
        {
            return 0.0;
        }
        let edges = |p: &[Pt], closed: bool| -> Vec<(Pt, Pt)> {
            let mut e: Vec<(Pt, Pt)> = p.windows(2).map(|w| (w[0], w[1])).collect();
            if closed || p.len() == 1 {
                e.push((p[p.len() - 1], p[0]));
            }
            e
        };
        let own = edges(&self.corners, true);
        let mut best = f64::INFINITY;
        for e in edges(line, filled) {
            best = own.iter().fold(best, |b, o| b.min(apart(e, *o)));
        }
        best
    }
}

/// A piece of copper for the distance to a gap.
struct Conductor<'a> {
    what: String,
    net: Option<&'a str>,
    /// Distance from the front, mm.
    depth: f64,
    line: Vec<Pt>,
    /// Half of the width, mm.
    half: f64,
    area: bool,
}

/// All copper but that of the part `own` and of its nets, which must reach it.
fn conductors<'a>(
    board: &'a Board,
    layers: &'a [(String, f64)],
    planes: &[Plane<'a>],
    own: &Footprint,
) -> Vec<Conductor<'a>> {
    let nets: BTreeSet<&str> = own.pads.iter().filter_map(|p| p.net.as_deref()).collect();
    let of = |net: &Option<String>| net.as_deref().map_or(String::new(), |n| format!(" '{n}'"));
    let depth = |layer: &str| layers.iter().find(|l| l.0 == layer).map(|l| l.1);
    let mut out = Vec::new();
    for t in &board.tracks {
        let Some(depth) = depth(&t.layer) else {
            continue;
        };
        out.push(Conductor {
            what: format!("track{} on {}", of(&t.net), t.layer),
            net: t.net.as_deref(),
            depth,
            line: points(t),
            half: t.width / 2.0,
            area: false,
        });
    }
    for v in &board.vias {
        // The barrel goes through: its nearest end counts.
        let ends = v.layers.iter().filter_map(|l| depth(l));
        let nearest = match own.side {
            Side::Front => ends.fold(f64::INFINITY, f64::min),
            Side::Back => ends.fold(f64::NEG_INFINITY, f64::max),
        };
        if nearest.is_finite() {
            out.push(Conductor {
                what: format!("via{}", of(&v.net)),
                net: v.net.as_deref(),
                depth: nearest,
                line: vec![v.pos],
                half: v.size / 2.0,
                area: false,
            });
        }
    }
    let others = board.footprints.iter().filter(|f| !std::ptr::eq(*f, own));
    for (f, p) in others.flat_map(|f| f.pads.iter().map(move |p| (f, p))) {
        for (layer, depth) in layers.iter().filter(|l| p.on_layer(&l.0)) {
            out.push(Conductor {
                what: format!("pad {}.{} on {layer}", f.reference, p.number),
                net: p.net.as_deref(),
                depth: *depth,
                line: p.corners().to_vec(),
                half: 0.0,
                area: true,
            });
        }
    }
    for p in planes {
        out.extend(p.fills.iter().map(|fill| Conductor {
            what: format!("zone on {}", p.layer),
            net: None,
            depth: p.depth,
            line: fill.to_vec(),
            half: 0.0,
            area: true,
        }));
    }
    out.retain(|c| c.net.map_or(true, |n| !nets.contains(n)));
    out
}

/// The nets to look at: `--victims`, else `[[sensitive]]` and the sense and measuring pads of
/// `[[kelvin]]` (E1380 for a net that is not on the board).
fn victim_nets(
    board: &Board,
    cfg: &Config,
    wanted: &[String],
) -> Result<BTreeSet<String>, LayoutError> {
    let mut nets: BTreeSet<String> = wanted.iter().cloned().collect();
    if nets.is_empty() {
        nets.extend(cfg.sensitive.iter().cloned());
        let pads = cfg
            .kelvin
            .iter()
            .flat_map(|k| k.sense.iter().chain(&k.meas));
        let net = |p: &String| board.pad(p).and_then(|(_, p)| p.net.clone());
        nets.extend(pads.flatten().filter_map(net));
    }
    let known = board.nets();
    match nets.iter().find(|n| !known.contains(n.as_str())) {
        Some(n) => Err(LayoutError::input(
            "E1380",
            format!("net '{n}' not on the board"),
        )),
        None => Ok(nets),
    }
}

/// A smaller voltage is better (R6).
pub fn direction(key: &str) -> Direction {
    match key {
        "max_induced_uv" | "induced_uv" => Direction::Lower,
        _ => Direction::None,
    }
}

/// A victim track and its voltage.
struct Hit {
    voltage: f64,
    json: J,
}

fn place(p: Pt) -> String {
    format!("({}, {})", fmt4(p.0), fmt4(p.1))
}

fn finding(kind: &str, item: &str, text: &str) -> J {
    let message = if text.is_empty() {
        format!("{kind}: {item}")
    } else {
        format!("{kind}: {item}: {text}")
    };
    J::finding(kind, item, message)
}

/// Check the inductors `entries`; `all`: name the inductors of the board without an entry too.
pub fn run(
    board: &Board,
    cfg: &Config,
    (entries, all): (&[&StrayInductor], bool),
    victims: &[String],
    sim: Option<&Path>,
) -> Result<ToolOutput, LayoutError> {
    let nets = victim_nets(board, cfg, victims)?;
    let sim = sim.map(Simulation::read).transpose()?;
    let (mut findings, mut warnings) = (Vec::new(), Vec::new());
    let layers = depths(board);
    let thickness = layers.last().map_or(0.0, |l| l.1);
    let (planes, unfilled) = planes(board, &layers);
    if unfilled {
        warnings.push("zone without fill: its outline counts as copper".to_owned());
    }
    if nets.is_empty() {
        warnings.push(NO_VICTIMS.to_owned());
    }

    let mut parts: Vec<&Footprint> = board.footprints.iter().collect();
    parts.sort_by(|a, b| natural_cmp(&a.reference, &b.reference));
    let mut ready: Vec<Ready<'_>> = Vec::new();
    for part in parts {
        let name = part.reference.as_str();
        let entry = entries.iter().find(|e| e.reference == name);
        let info = match entry {
            Some(l) => cfg
                .part_file(&l.part, &l.reference, "E1381")?
                .inductor
                .map(|i| (*l, i)),
            None if all && is_inductor(name) => None,
            None => continue,
        };
        let Some((l, info)) = info else {
            findings.push(finding("no_construction_data", name, ""));
            continue;
        };
        let Some(frame) = frame(part, l, &info) else {
            warnings.push(format!("{name}: no pads and no body_mm; skipped"));
            continue;
        };
        let slope = match (&sim, &l.current_signal, l.ripple) {
            (Some(sim), Some(signal), _) => Some(sim.slope(signal)? * 1e9),
            // Peak-to-peak value of a sine.
            (_, _, Some((ripple, f))) => Some(PI * f * ripple),
            _ => None,
        };
        let missing = missing_gap_data(&info);
        if !missing.is_empty() {
            warnings.push(format!(
                "{name}: the part has an air gap but no {}; the field of the gap is left out",
                missing.join(" and no ")
            ));
        }
        let sources = sources(&info, &frame);
        if sources.is_empty() {
            let text = "the part has no stray_dipole; no induced voltage";
            findings.push(finding("no_stray_data", name, text));
        } else if slope.is_none() {
            warnings.push(format!(
                "{name}: no ripple_a and f_hz, and no current_signal with --sim; no induced voltage"
            ));
        }
        ready.push(Ready {
            name,
            info,
            frame,
            sources,
            slope,
            shields: Vec::new(),
            gap_height: l.gap_height_mm,
            worst: 0.0,
        });
    }

    for l in &mut ready {
        rules(
            board,
            cfg,
            &nets,
            (&layers, thickness),
            &planes,
            l,
            &mut findings,
        );
    }

    // Voltage of every victim track: the sum over the inductors, as if all peaks came together.
    let depth = |layer: &str| layers.iter().find(|l| l.0 == layer).map(|l| l.1);
    let known = ready
        .iter()
        .any(|l| l.slope.is_some() && !l.sources.is_empty());
    let mut hits: Vec<Hit> = Vec::new();
    let mut rough = BTreeSet::new();
    for t in &board.tracks {
        let Some(net) = t.net.as_ref().filter(|n| nets.contains(*n)) else {
            continue;
        };
        let Some(depth) = depth(&t.layer).filter(|_| known) else {
            continue;
        };
        let line = points(t);
        let mut total = 0.0;
        let mut most: Option<(f64, &str, Shield)> = None;
        for l in &mut ready {
            let Some(slope) = l.slope else { continue };
            let z = from_side(l.frame.part.side, depth, thickness);
            // The nearest plane that goes along the track too.
            let plane = l.shields.iter().find(|s| planes[s.1].follows(&line));
            let shield = match plane {
                None => Shield::None,
                Some((at, _)) if z < *at => Shield::Below(*at),
                Some(_) => Shield::Between,
            };
            let mut flux = 0.0;
            for w in line.windows(2).filter(|_| shield != Shield::Between) {
                let (a, b) = (l.frame.space(w[0], -z), l.frame.space(w[1], -z));
                for s in &l.sources {
                    flux += s.coupling(a, b);
                    if let Shield::Below(at) = shield {
                        flux += s.image(-at * 1e-3).coupling(a, b);
                    }
                }
            }
            let voltage = (flux * slope).abs() * 1e6;
            total += voltage;
            l.worst = l.worst.max(voltage);
            if most.map_or(true, |m| voltage > m.0) {
                most = Some((voltage, l.name, shield));
            }
            let body = l.frame.corners(l.frame.body);
            let inside = line.windows(2).any(|w| {
                let edges = (0..4).map(|k| (body[k], body[(k + 1) % 4]));
                in_polygon(w[0], &body) || edges.into_iter().any(|e| apart((w[0], w[1]), e) == 0.0)
            });
            if inside && l.info.spiral.is_none() && rough.insert((l.name, net.clone())) {
                warnings.push(format!(
                    "{}: track '{net}' runs under the part; its voltage is only a rough value",
                    l.name
                ));
            }
        }
        let Some((_, by, shield)) = most else {
            continue;
        };
        let middle = match t.mid {
            Some(m) => m,
            None => ((t.start.0 + t.end.0) / 2.0, (t.start.1 + t.end.1) / 2.0),
        };
        let plane = match shield {
            Shield::None => "none",
            Shield::Below(_) => "below",
            Shield::Between => "between",
        };
        hits.push(Hit {
            voltage: total,
            json: J::obj([
                (
                    "name",
                    J::Str(format!("{net} {} {}", t.layer, place(middle))),
                ),
                ("net", J::str(net)),
                ("layer", J::str(&t.layer)),
                ("x_mm", J::Num(middle.0)),
                ("y_mm", J::Num(middle.1)),
                ("length_mm", J::Num(t.length())),
                ("induced_uv", J::Num(total)),
                ("inductor", J::str(by)),
                ("plane", J::str(plane)),
            ]),
        });
    }
    // Stable: tracks with the same voltage stay in the order of the board.
    hits.sort_by(|a, b| b.voltage.total_cmp(&a.voltage));
    let list = ready.iter().map(|l| {
        let voltage = l
            .slope
            .filter(|_| !hits.is_empty() && !l.sources.is_empty());
        J::obj([
            ("ref", J::str(l.name)),
            ("construction", J::str(&l.info.construction)),
            ("di_dt_a_us", J::opt_num(l.slope.map(|s| s * 1e-6))),
            ("max_induced_uv", J::opt_num(voltage.map(|_| l.worst))),
        ])
    });
    let results = J::obj([
        (
            "max_induced_uv",
            J::opt_num(hits.first().map(|h| h.voltage)),
        ),
        (
            "victim_nets",
            J::Arr(nets.iter().map(|n| J::str(n)).collect()),
        ),
        ("victim_segments", J::count(hits.len())),
        ("inductors", J::Arr(list.collect())),
        (
            "victims",
            J::Arr(hits.iter().take(WORST).map(|h| h.json.clone()).collect()),
        ),
    ]);
    Ok(ToolOutput {
        results,
        findings,
        warnings,
    })
}

/// The rules for one inductor (R3); fills in its planes.
fn rules(
    board: &Board,
    cfg: &Config,
    nets: &BTreeSet<String>,
    (layers, thickness): (&[(String, f64)], f64),
    planes: &[Plane<'_>],
    l: &mut Ready<'_>,
    findings: &mut Vec<J>,
) {
    let side = l.frame.part.side;
    let mut below: Vec<(f64, usize, Under)> = planes
        .iter()
        .enumerate()
        .map(|(k, p)| (from_side(side, p.depth, thickness), k, p.under(&l.frame)))
        .filter(|p| p.0 > 0.0)
        .collect();
    below.sort_by(|a, b| a.0.total_cmp(&b.0));
    let solid = below.iter().filter(|p| p.2 == Under::Solid);
    l.shields = solid.map(|p| (p.0, p.1)).collect();

    if l.info.spiral.is_some() && l.shields.is_empty() {
        let open = below.iter().find_map(|p| match p.2 {
            Under::Open(mm) => Some((planes[p.1].layer, mm)),
            _ => None,
        });
        let text = match open {
            Some((layer, mm)) => {
                format!(
                    "the plane on {layer} has an opening of {} mm under the spiral",
                    fmt4(mm)
                )
            }
            None => "no plane under the spiral".to_owned(),
        };
        findings.push(finding("spiral_no_ground", l.name, &text));
    }
    if l.info.winding_return.as_deref() == Some("outside") {
        let text = "the return wire of the winding runs outside; the winding acts as one open turn";
        findings.push(finding("toroid_return_outside", l.name, text));
    }

    let Some(gap) = Gap::of(l) else { return };
    let width = l.info.gap_width_mm.unwrap_or(0.0);
    // Per kind and net or zone layer the nearest one.
    let mut close: Vec<(Option<String>, f64, String)> = Vec::new();
    let mut near: Vec<(String, f64, String)> = Vec::new();
    for c in conductors(board, layers, planes, l.frame.part) {
        let flat = (gap.distance(&c.line, c.area) - c.half).max(0.0);
        let deep = l.gap_height + from_side(side, c.depth, thickness);
        let mm = geom::dist((0.0, 0.0), (flat, deep));
        let feet = c.line.iter().zip(c.line.iter().cycle().skip(1));
        // The last point has no next one, but for an area.
        let feet = feet.take(c.line.len().max(2) - usize::from(!c.area));
        let feet = feet.map(|(a, b)| geom::foot(l.frame.centre, *a, *b));
        let far = |p: &Pt| geom::dist(*p, l.frame.centre);
        let foot = feet.min_by(|a, b| far(a).total_cmp(&far(b)));
        let what = format!("{} at {}", c.what, place(foot.unwrap_or(c.line[0])));
        if width > 0.0 && mm < cfg.stray.gap_factor * width {
            let key = c.net.map(str::to_owned);
            // Zones have no net here: their text tells them apart.
            let same =
                |x: &(Option<String>, f64, String)| x.0 == key && (key.is_some() || x.2 == what);
            match close.iter_mut().find(|x| same(x)) {
                Some(x) if mm < x.1 => (x.1, x.2) = (mm, what.clone()),
                Some(_) => {}
                None => close.push((key, mm, what.clone())),
            }
        }
        let victim = c.net.filter(|n| nets.contains(*n));
        if let Some(net) = victim.filter(|_| !gap.filled && mm <= cfg.stray.outer_gap_mm) {
            match near.iter_mut().find(|x| x.0 == net) {
                Some(x) if mm < x.1 => (x.1, x.2) = (mm, what),
                Some(_) => {}
                None => near.push((net.to_owned(), mm, what)),
            }
        }
    }
    for (_, mm, what) in close {
        let text = format!(
            "{what} is {} mm from the air gap, limit {} mm ({} x {} mm)",
            fmt4(mm),
            fmt4(cfg.stray.gap_factor * width),
            cfg.stray.gap_factor,
            width
        );
        findings.push(finding("gap_too_close", l.name, &text));
    }
    for (_, mm, what) in near {
        let text = format!(
            "air gap in the outer leg, {what} is {} mm away, limit {} mm",
            fmt4(mm),
            fmt4(cfg.stray.outer_gap_mm)
        );
        findings.push(finding("outer_gap", l.name, &text));
    }
}

#[cfg(test)]
mod tests;
