// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Footprints for the PCB edit tools (LoHuWiKa#022).
//!
//! KiCad 10 has no IPC request that loads a library footprint: `CreateItems` takes the
//! whole `FootprintInstance` with every pad, shape and text at board coordinates
//! (`FOOTPRINT::Deserialize`, KiCad 10.0.8). So this module
//!
//! - finds `<lib>:<name>` through the project and the global `fp-lib-table`,
//! - converts the `.kicad_mod` file into a `FootprintInstance` at the origin,
//! - and moves, rotates and flips a footprint with all its children ([`Xf`]), used for
//!   placing and for `pcb_move_item`. KiCad takes the children's coordinates from the
//!   message as they are, so they must be moved by the client.

use crate::board::{self, types, Item};
use crate::error::McpError;
use crate::msg::{Msg, Val};
use crate::proto::Writer;
use lohuwika_sexpr::{self as sexpr, Sx};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------------------
// Layers

const LAYERS: &[(&str, u64)] = &[
    ("F.Cu", 3),
    ("B.Cu", 34),
    ("B.Adhes", 35),
    ("F.Adhes", 36),
    ("B.Paste", 37),
    ("F.Paste", 38),
    ("B.SilkS", 39),
    ("F.SilkS", 40),
    ("B.Mask", 41),
    ("F.Mask", 42),
    ("Dwgs.User", 43),
    ("Cmts.User", 44),
    ("Eco1.User", 45),
    ("Eco2.User", 46),
    ("Edge.Cuts", 47),
    ("Margin", 48),
    ("B.CrtYd", 49),
    ("F.CrtYd", 50),
    ("B.Fab", 51),
    ("F.Fab", 52),
    ("Rescue", 62),
];

const ALIASES: &[(&str, &str)] = &[
    ("F.Silkscreen", "F.SilkS"),
    ("B.Silkscreen", "B.SilkS"),
    ("F.Courtyard", "F.CrtYd"),
    ("B.Courtyard", "B.CrtYd"),
    ("F.Adhesive", "F.Adhes"),
    ("B.Adhesive", "B.Adhes"),
    ("User.Drawings", "Dwgs.User"),
    ("User.Comments", "Cmts.User"),
    ("User.Eco1", "Eco1.User"),
    ("User.Eco2", "Eco2.User"),
];

/// `BoardLayer` value of a KiCad layer name (`F.Cu`, `In2.Cu`, `F.SilkS`, `User.3`).
#[must_use]
pub fn layer_id(name: &str) -> Option<u64> {
    let name = ALIASES
        .iter()
        .find(|(a, _)| *a == name)
        .map_or(name, |(_, c)| c);
    if let Some((_, v)) = LAYERS.iter().find(|(n, _)| *n == name) {
        return Some(*v);
    }
    let num =
        |p: &str, s: &str| -> Option<u64> { name.strip_prefix(p)?.strip_suffix(s)?.parse().ok() };
    if let Some(n) = num("In", ".Cu").filter(|n| (1..=30).contains(n)) {
        return Some(3 + n);
    }
    match num("User.", "") {
        Some(n @ 1..=9) => Some(52 + n),
        Some(n @ 10..=45) => Some(53 + n),
        _ => None,
    }
}

/// `BoardLayer` of a copper layer name only.
#[must_use]
pub fn copper_layer_id(name: &str) -> Option<u64> {
    layer_id(name).filter(|v| (3..=34).contains(v))
}

/// The layer on the other side (`F.SilkS` and `B.SilkS`); other layers stay.
#[must_use]
pub fn flip_layer(id: u64) -> u64 {
    match id {
        3 => 34,
        34 => 3,
        35..=42 if id % 2 == 1 => id + 1,
        35..=42 => id - 1,
        49 | 51 => id + 1,
        50 | 52 => id - 1,
        _ => id,
    }
}

const ALL_COPPER: [u64; 32] = {
    let mut a = [0u64; 32];
    let mut i = 0;
    while i < 31 {
        a[i] = 3 + i as u64;
        i += 1;
    }
    a[31] = 34;
    a
};

/// Layer names of a pad (`*.Cu`, `F&B.Cu`, `F.Mask`) to `BoardLayer` values.
fn pad_layers(names: &[&str]) -> Result<Vec<u64>, String> {
    let mut out = Vec::new();
    let push = |v: u64, out: &mut Vec<u64>| {
        if !out.contains(&v) {
            out.push(v);
        }
    };
    for n in names {
        match *n {
            "*.Cu" => ALL_COPPER.iter().for_each(|v| push(*v, &mut out)),
            "F&B.Cu" => {
                push(3, &mut out);
                push(34, &mut out);
            }
            _ if n.starts_with("*.") => {
                for side in ["F", "B"] {
                    let l = format!("{side}.{}", &n[2..]);
                    push(
                        layer_id(&l).ok_or(format!("unknown layer '{n}'"))?,
                        &mut out,
                    );
                }
            }
            _ => push(layer_id(n).ok_or(format!("unknown layer '{n}'"))?, &mut out),
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------
// Geometry

/// Millimetres to nanometres, rounded.
#[must_use]
pub fn nm(mm: f64) -> i64 {
    (mm * 1e6).round() as i64
}

/// Nanometres to millimetres.
#[must_use]
pub fn mm(nm: i64) -> f64 {
    nm as f64 / 1e6
}

/// Angle in `[0, 360)`.
#[must_use]
pub fn norm360(a: f64) -> f64 {
    let r = a.rem_euclid(360.0);
    if r >= 360.0 {
        0.0
    } else {
        r
    }
}

/// Angle in `(-180, 180]`, as KiCad reports footprint orientations.
#[must_use]
pub fn norm180(a: f64) -> f64 {
    let r = norm360(a);
    if r > 180.0 {
        r - 360.0
    } else {
        r
    }
}

/// KiCad's `RotatePoint` (y down, positive angle turns counter-clockwise on screen),
/// exact for multiples of 90°.
#[must_use]
pub fn rotate(x: f64, y: f64, deg: f64) -> (f64, f64) {
    let a = norm360(deg);
    if a == 0.0 {
        (x, y)
    } else if a == 90.0 {
        (y, -x)
    } else if a == 180.0 {
        (-x, -y)
    } else if a == 270.0 {
        (-y, x)
    } else {
        let (s, c) = a.to_radians().sin_cos();
        (y * s + x * c, y * c - x * s)
    }
}

fn right_angle(deg: f64) -> bool {
    norm360(deg) % 90.0 == 0.0
}

/// One move of a footprint and its children: `p' = to + rotate(mirror(p - from), deg)`.
/// `mirror` flips y around `from` and swaps the board sides (placing on `B.Cu`, as KiCad's
/// `FOOTPRINT::Flip`: mirror around the X axis, angles negated).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Xf {
    /// Origin before (nm).
    pub from: (i64, i64),
    /// Origin after (nm).
    pub to: (i64, i64),
    /// Rotation (degrees).
    pub deg: f64,
    /// Flip to the other side.
    pub mirror: bool,
}

impl Xf {
    fn point(&self, x: i64, y: i64) -> (i64, i64) {
        let lx = (x - self.from.0) as f64;
        let mut ly = (y - self.from.1) as f64;
        if self.mirror {
            ly = -ly;
        }
        let (rx, ry) = rotate(lx, ly, self.deg);
        (self.to.0 + rx.round() as i64, self.to.1 + ry.round() as i64)
    }

    fn angle(&self, a: f64) -> f64 {
        norm360(if self.mirror {
            self.deg - a
        } else {
            self.deg + a
        })
    }

    fn layer(&self, l: u64) -> u64 {
        if self.mirror {
            flip_layer(l)
        } else {
            l
        }
    }
}

type R<T> = Result<T, McpError>;

/// `Vector2 { x_nm, y_nm }`.
fn vec2(x: i64, y: i64) -> Msg {
    let mut m = Msg::default();
    m.set_int64(1, x);
    m.set_int64(2, y);
    m
}

fn xf_vec(m: &mut Msg, n: u32, xf: &Xf) -> R<()> {
    if let Some(v) = m.msg(n)? {
        let (x, y) = xf.point(v.int64(1), v.int64(2));
        m.set_msg(n, &vec2(x, y));
    }
    Ok(())
}

/// Turn an `Angle { value_degrees }` field.
fn xf_angle(m: &mut Msg, n: u32, xf: &Xf) -> R<()> {
    m.edit(n, |a: &mut Msg| {
        a.set_double(1, xf.angle(a.double(1)));
        Ok::<(), McpError>(())
    })
}

fn xf_layer(m: &mut Msg, n: u32, xf: &Xf) {
    if m.has(n) {
        let l = m.uint(n);
        m.set(n, Val::Varint(xf.layer(l)));
    }
}

/// `Text`: position, angle, mirrored on a flip.
fn xf_text(t: &mut Msg, xf: &Xf) -> R<()> {
    xf_vec(t, 2, xf)?;
    t.edit(3, |a: &mut Msg| {
        xf_angle(a, 4, xf)?;
        if xf.mirror {
            let m = a.uint(11) != 0;
            if m {
                a.remove(11);
            } else {
                a.set(11, Val::Varint(1));
            }
        }
        Ok::<(), McpError>(())
    })
}

/// `BoardText`.
fn xf_board_text(b: &mut Msg, xf: &Xf) -> R<()> {
    b.edit(2, |t: &mut Msg| xf_text(t, xf))?;
    xf_layer(b, 3, xf);
    Ok(())
}

/// `Field`.
fn xf_field(f: &mut Msg, xf: &Xf) -> R<()> {
    if f.has(3) {
        f.edit(3, |b: &mut Msg| xf_board_text(b, xf))?;
    }
    Ok(())
}

fn xf_polyline(p: &mut Msg, xf: &Xf) -> R<()> {
    let mut nodes = p.msgs(1)?;
    for n in &mut nodes {
        xf_vec(n, 1, xf)?;
        if n.has(2) {
            n.edit(2, |a: &mut Msg| {
                for k in 1..=3 {
                    xf_vec(a, k, xf)?;
                }
                Ok::<(), McpError>(())
            })?;
        }
    }
    p.set_msgs(1, &nodes);
    Ok(())
}

/// `GraphicShape`: every point; a rectangle turned by a non-right angle becomes a polygon.
fn xf_graphic(g: &mut Msg, xf: &Xf) -> R<()> {
    for (field, points) in [(4u32, 2u32), (6, 3), (7, 2), (9, 4)] {
        if g.has(field) {
            g.edit(field, |s: &mut Msg| {
                for k in 1..=points {
                    xf_vec(s, k, xf)?;
                }
                Ok::<(), McpError>(())
            })?;
        }
    }
    if g.has(8) {
        g.edit(8, |ps: &mut Msg| {
            let mut polys = ps.msgs(1)?;
            for p in &mut polys {
                if p.has(1) {
                    p.edit(1, |o: &mut Msg| xf_polyline(o, xf))?;
                }
                let mut holes = p.msgs(2)?;
                for h in &mut holes {
                    xf_polyline(h, xf)?;
                }
                p.set_msgs(2, &holes);
            }
            ps.set_msgs(1, &polys);
            Ok::<(), McpError>(())
        })?;
    }
    // After the polygons: the corners of a new one have moved already.
    if let Some(r) = g.msg(5)? {
        let a = r.msg(1)?.unwrap_or_default();
        let b = r.msg(2)?.unwrap_or_default();
        let corners = [
            (a.int64(1), a.int64(2)),
            (b.int64(1), a.int64(2)),
            (b.int64(1), b.int64(2)),
            (a.int64(1), b.int64(2)),
        ]
        .map(|(x, y)| xf.point(x, y));
        if right_angle(xf.deg) {
            let xs = corners.map(|c| c.0);
            let ys = corners.map(|c| c.1);
            let mut nr = r.clone();
            nr.set_msg(1, &vec2(min(&xs), min(&ys)));
            nr.set_msg(2, &vec2(max(&xs), max(&ys)));
            g.set_msg(5, &nr);
        } else {
            g.remove(5);
            g.set_msg(8, &polyset(&corners));
        }
    }
    Ok(())
}

fn min(v: &[i64; 4]) -> i64 {
    v.iter().copied().min().unwrap_or_default()
}

fn max(v: &[i64; 4]) -> i64 {
    v.iter().copied().max().unwrap_or_default()
}

/// `PolySet` with one closed outline.
fn polyset(points: &[(i64, i64)]) -> Msg {
    let mut line = Msg::default();
    for (x, y) in points {
        let mut node = Msg::default();
        node.set_msg(1, &vec2(*x, *y));
        line.fields.push((1, Val::Bytes(node.encode())));
    }
    line.set(2, Val::Varint(1));
    let mut poly = Msg::default();
    poly.set_msg(1, &line);
    let mut set = Msg::default();
    set.set_msg(1, &poly);
    set
}

/// `Pad`: position, pad stack angle and, on a flip, layers and pad-local shapes.
fn xf_pad(p: &mut Msg, xf: &Xf) -> R<()> {
    xf_vec(p, 7, xf)?;
    p.edit(6, |ps: &mut Msg| {
        xf_angle(ps, 6, xf)?;
        if xf.mirror {
            let layers = crate::proto::get_uints(&crate::proto::fields(&ps.encode())?, 2)?;
            ps.remove(2);
            let mut w = Writer::new();
            w.packed(
                2,
                &layers.iter().map(|l| flip_layer(*l)).collect::<Vec<_>>(),
            );
            if let Some(b) = Msg::parse(&w.into_bytes())?.bytes(2) {
                ps.fields
                    .insert(1.min(ps.fields.len()), (2, Val::Bytes(b.to_vec())));
            }
            // Pad-local data: mirror y (as PAD::Flip).
            let mirror_local = Xf {
                from: (0, 0),
                to: (0, 0),
                deg: 0.0,
                mirror: true,
            };
            let mut cl = ps.msgs(5)?;
            for c in &mut cl {
                xf_vec(c, 11, &mirror_local)?;
                xf_vec(c, 10, &mirror_local)?;
                let mut shapes = c.msgs(7)?;
                for s in &mut shapes {
                    s.edit(1, |g: &mut Msg| xf_graphic(g, &mirror_local))?;
                }
                c.set_msgs(7, &shapes);
            }
            ps.set_msgs(5, &cl);
        }
        Ok::<(), McpError>(())
    })
}

/// Move one child item of a footprint (`Any` in `Footprint.items`).
fn xf_child(item: &mut Item, xf: &Xf, fp: &str) -> R<()> {
    let m = &mut item.msg;
    match item.type_name.as_str() {
        types::PAD => xf_pad(m, xf),
        types::SHAPE => {
            m.edit(1, |g: &mut Msg| xf_graphic(g, xf))?;
            xf_layer(m, 2, xf);
            Ok(())
        }
        types::TEXT => xf_board_text(m, xf),
        types::FIELD => xf_field(m, xf),
        types::TEXTBOX => {
            if !right_angle(xf.deg) {
                return Err(McpError::edit_refused(format!(
                    "cannot turn footprint {fp} by {} degrees: it has a text box",
                    xf.deg
                )));
            }
            m.edit(2, |tb: &mut Msg| {
                let a = tb.msg(2)?.unwrap_or_default();
                let b = tb.msg(3)?.unwrap_or_default();
                let p = [
                    xf.point(a.int64(1), a.int64(2)),
                    xf.point(b.int64(1), b.int64(2)),
                ];
                tb.set_msg(2, &vec2(p[0].0.min(p[1].0), p[0].1.min(p[1].1)));
                tb.set_msg(3, &vec2(p[0].0.max(p[1].0), p[0].1.max(p[1].1)));
                tb.edit(4, |a: &mut Msg| xf_angle(a, 4, xf))
            })?;
            xf_layer(m, 3, xf);
            Ok(())
        }
        types::MODEL => Ok(()),
        other => Err(McpError::edit_refused(format!(
            "cannot move footprint {fp}: it has an item of type {} that lohuwika-mcp cannot move",
            board::kind_name(other)
        ))),
    }
}

/// Move a `FootprintInstance` with all its children by `xf`. Sets position, orientation
/// and, for a flip, the side.
///
/// # Errors
/// `edit_refused` for children that cannot be moved; nothing is sent to KiCad then.
pub fn transform(fp: &mut Item, xf: &Xf) -> R<()> {
    let uuid = fp.uuid();
    let m = &mut fp.msg;
    let pos = m.msg(2)?.unwrap_or_default();
    let (x, y) = xf.point(pos.int64(1), pos.int64(2));
    m.set_msg(2, &vec2(x, y));
    let mut o = m.msg(3)?.unwrap_or_default();
    let old = o.double(1);
    let new = if xf.mirror {
        norm180(xf.deg - old)
    } else {
        norm180(xf.deg + old)
    };
    o.set_double(1, new);
    m.set_msg(3, &o);
    xf_layer(m, 4, xf);
    for n in 7..=10 {
        if m.has(n) {
            m.edit(n, |f: &mut Msg| xf_field(f, xf))?;
        }
    }
    let mut def = m.msg(6)?.unwrap_or_default();
    let mut items = Vec::new();
    for a in def.msgs(11)? {
        let mut it = Item::from_any(&a.encode())?;
        xf_child(&mut it, xf, &uuid)?;
        items.push(Msg::parse(&it.to_any().into_bytes())?);
    }
    def.set_msgs(11, &items);
    m.set_msg(6, &def);
    Ok(())
}

/// Position (mm) and orientation (degrees) of a footprint.
#[must_use]
pub fn placement(fp: &Item) -> (f64, f64, f64) {
    let p = fp.msg.msg(2).ok().flatten().unwrap_or_default();
    let o = fp.msg.msg(3).ok().flatten().unwrap_or_default();
    (mm(p.int64(1)), mm(p.int64(2)), o.double(1))
}

// ---------------------------------------------------------------------------------------
// Library lookup

/// Where to look for footprint libraries.
#[derive(Debug, Clone, Default)]
pub struct LibEnv {
    /// Project folder (`KIPRJMOD`); its `fp-lib-table` comes first.
    pub project_dir: Option<PathBuf>,
    /// Folder of the global `fp-lib-table` (KiCad's config folder for 10.0).
    pub config_dir: Option<PathBuf>,
}

impl LibEnv {
    /// From the environment: `KICAD_CONFIG_HOME`, else the KiCad 10 default config folder.
    #[must_use]
    pub fn from_env(project_dir: &str) -> Self {
        let env = |k: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let config = env("KICAD_CONFIG_HOME")
            .or_else(|| {
                if cfg!(windows) {
                    env("APPDATA").map(|a| a.join("kicad"))
                } else if cfg!(target_os = "macos") {
                    env("HOME").map(|h| h.join("Library/Preferences/kicad"))
                } else {
                    env("XDG_CONFIG_HOME")
                        .or_else(|| env("HOME").map(|h| h.join(".config")))
                        .map(|c| c.join("kicad"))
                }
            })
            .map(|c| c.join("10.0"));
        Self {
            project_dir: Some(PathBuf::from(project_dir)).filter(|p| !p.as_os_str().is_empty()),
            config_dir: config,
        }
    }
}

/// Default folder of KiCad's footprint libraries when `KICAD10_FOOTPRINT_DIR` is not set.
fn default_footprint_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\Program Files\KiCad\10.0\share\kicad\footprints")
    } else if cfg!(target_os = "macos") {
        PathBuf::from("/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints")
    } else {
        PathBuf::from("/usr/share/kicad/footprints")
    }
}

fn expand(uri: &str, env: &LibEnv) -> String {
    let mut out = String::new();
    let mut rest = uri;
    while let Some(i) = rest.find("${") {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find('}') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let var = &rest[i + 2..i + j];
        let value = match var {
            "KIPRJMOD" => env
                .project_dir
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            _ => std::env::var(var).ok().filter(|v| !v.is_empty()),
        }
        .or_else(|| {
            (var == "KICAD10_FOOTPRINT_DIR")
                .then(|| default_footprint_dir().to_string_lossy().into_owned())
        });
        match value {
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[i..=i + j]),
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out
}

/// One row of an `fp-lib-table`.
#[derive(Debug, Clone, PartialEq)]
struct LibRow {
    name: String,
    kind: String,
    uri: String,
    disabled: bool,
}

fn read_table(path: &Path) -> Result<Option<Vec<LibRow>>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let sx = sexpr::parse(&text).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Ok(Some(
        sx.children("lib")
            .map(|l| {
                let get = |k: &str| {
                    l.child(k)
                        .and_then(|c| c.str_arg(0))
                        .unwrap_or_default()
                        .to_owned()
                };
                LibRow {
                    name: get("name"),
                    kind: get("type"),
                    uri: get("uri"),
                    disabled: l.child("disabled").is_some(),
                }
            })
            .collect(),
    ))
}

/// Library and footprint of a `lib_id` (`<library>:<footprint>`). Both become parts of a path, so
/// nothing that leaves the library folder is taken (LoHuWiKa#351).
///
/// # Errors
/// A fixed text without the value.
///
/// ```
/// use lohuwika_mcp::footprint::split_lib_id;
/// assert_eq!(split_lib_id("Resistor_SMD:R_0603"), Ok(("Resistor_SMD", "R_0603")));
/// assert!(split_lib_id("Resistor_SMD:../../x").is_err());
/// ```
pub fn split_lib_id(lib_id: &str) -> Result<(&str, &str), &'static str> {
    let Some((lib, name)) = lib_id
        .split_once(':')
        .filter(|(l, n)| !l.is_empty() && !n.is_empty())
    else {
        return Err("argument 'lib_id' must be <library>:<footprint>");
    };
    let leaves = |part: &str| part.contains(['/', '\\', ':']) || part.contains("..");
    if leaves(lib) || leaves(name) {
        return Err("library and footprint in 'lib_id' must not contain '/', '\\', '..' or ':'");
    }
    Ok((lib, name))
}

/// Path of the `.kicad_mod` file of `lib:name`. Project table first, then the global
/// table; without a global table KiCad's own library folder is used.
///
/// # Errors
/// Text after `footprint '<lib_id>' not found: `.
pub fn find(lib: &str, name: &str, env: &LibEnv) -> Result<PathBuf, String> {
    let mut tables = Vec::new();
    if let Some(p) = &env.project_dir {
        tables.push(p.join("fp-lib-table"));
    }
    let global = env.config_dir.as_ref().map(|c| c.join("fp-lib-table"));
    tables.extend(global.clone());
    let mut global_found = false;
    for t in &tables {
        let Some(rows) = read_table(t)? else {
            continue;
        };
        if Some(t) == global.as_ref() {
            global_found = true;
        }
        if let Some(row) = rows.iter().find(|r| r.name == lib && !r.disabled) {
            if !row.kind.eq_ignore_ascii_case("KiCad") {
                return Err(format!(
                    "library '{lib}' has type {}; only KiCad libraries are supported",
                    row.kind
                ));
            }
            return file_in(&native(&expand(&row.uri, env)), name);
        }
    }
    if !global_found {
        let dir = native(&expand("${KICAD10_FOOTPRINT_DIR}", env)).join(format!("{lib}.pretty"));
        if dir.is_dir() {
            return file_in(&dir, name);
        }
    }
    Err(format!("library '{lib}' is not in fp-lib-table"))
}

/// `path` with the separators of the system. `fp-lib-table` URIs use `/` on every system
/// (`${KIPRJMOD}/lib.pretty`); on Windows the parts are joined with `\` again, so messages show
/// one kind of separator. Elsewhere `\` is a normal character of a name and stays.
fn native(path: &str) -> PathBuf {
    Path::new(path).components().collect()
}

fn file_in(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let f = dir.join(format!("{name}.kicad_mod"));
    if f.is_file() {
        Ok(f)
    } else {
        Err(format!("no file {}", f.display()))
    }
}

// ---------------------------------------------------------------------------------------
// .kicad_mod to FootprintInstance

/// A footprint read from a library, at the origin, rotation 0, front side.
#[derive(Debug, Clone)]
pub struct LibFootprint {
    /// The `FootprintInstance` (children at footprint-local coordinates).
    pub item: Item,
    /// Parts of the file that are not transferred (sorted, unique).
    pub skipped: Vec<String>,
}

/// Elements that carry nothing for the board item.
const IGNORED: &[&str] = &[
    "version",
    "generator",
    "generator_version",
    "layer",
    "uuid",
    "tstamp",
    "tedit",
    "locked",
    "placed",
    "embedded_fonts",
    "autoplace_cost90",
    "autoplace_cost180",
];

fn str_list<'a>(sx: &'a Sx, name: &str) -> Vec<&'a str> {
    sx.child(name)
        .map(|c| c.items().iter().skip(1).filter_map(Sx::text).collect())
        .unwrap_or_default()
}

/// `(at x y [angle])` in nm and degrees.
fn at(sx: &Sx) -> (i64, i64, f64) {
    let a = sx.child("at");
    let x = a.and_then(|a| a.num(0)).unwrap_or(0.0);
    let y = a.and_then(|a| a.num(1)).unwrap_or(0.0);
    let r = a.and_then(|a| a.num(2)).unwrap_or(0.0);
    (nm(x), nm(y), r)
}

fn point(sx: &Sx, name: &str) -> Option<Msg> {
    sx.point(name).map(|(x, y)| vec2(nm(x), nm(y)))
}

fn yes(sx: &Sx, name: &str) -> bool {
    match sx.child(name) {
        Some(c) => !matches!(c.str_arg(0), Some("no" | "false")),
        None => sx.has_atom(name),
    }
}

fn layer_of(sx: &Sx) -> Result<u64, String> {
    let l = sx
        .child("layer")
        .and_then(|l| l.str_arg(0))
        .unwrap_or("F.SilkS");
    layer_id(l).ok_or(format!("unknown layer '{l}'"))
}

fn uuid_msg() -> R<Msg> {
    let mut k = Msg::default();
    k.set_string(1, &board::new_uuid()?);
    Ok(k)
}

/// `Text` with attributes from `(effects ...)`.
fn text(sx: &Sx, value: &str, hidden: bool) -> Msg {
    let (x, y, r) = at(sx);
    let e = sx.child("effects");
    let font = e.and_then(|e| e.child("font"));
    let size = font.and_then(|f| f.child("size"));
    let h = size.and_then(|s| s.num(0)).unwrap_or(1.0);
    let w = size.and_then(|s| s.num(1)).unwrap_or(h);
    let thick = font
        .and_then(|f| f.child("thickness"))
        .and_then(|t| t.num(0))
        .unwrap_or(0.15);
    let just = e.map(|e| str_list(e, "justify")).unwrap_or_default();
    let mut a = Msg::default();
    if let Some(face) = font
        .and_then(|f| f.child("face"))
        .and_then(|f| f.str_arg(0))
    {
        a.set_string(1, face);
    }
    let ha = if just.contains(&"left") {
        1
    } else if just.contains(&"right") {
        3
    } else {
        2
    };
    let va = if just.contains(&"top") {
        1
    } else if just.contains(&"bottom") {
        3
    } else {
        2
    };
    a.set(2, Val::Varint(ha));
    a.set(3, Val::Varint(va));
    let mut ang = Msg::default();
    ang.set_double(1, r);
    a.set_msg(4, &ang);
    a.set_double(5, 1.0);
    let mut sw = Msg::default();
    sw.set_int64(1, nm(thick));
    a.set_msg(6, &sw);
    if font.is_some_and(|f| yes(f, "italic")) {
        a.set(7, Val::Varint(1));
    }
    if font.is_some_and(|f| yes(f, "bold")) {
        a.set(8, Val::Varint(1));
    }
    let hide = hidden || yes(sx, "hide") || e.is_some_and(|e| yes(e, "hide"));
    if !hide {
        a.set(10, Val::Varint(1));
    }
    if just.contains(&"mirror") {
        a.set(11, Val::Varint(1));
    }
    a.set(13, Val::Varint(1));
    a.set_msg(14, &vec2(nm(w), nm(h)));
    let mut t = Msg::default();
    t.set_msg(2, &vec2(x, y));
    t.set_msg(3, &a);
    t.set_string(5, value);
    t
}

fn visible(t: &Msg) -> bool {
    t.msg(3).ok().flatten().is_some_and(|a| a.uint(10) != 0)
}

/// `BoardText`.
fn board_text(sx: &Sx, value: &str, hidden: bool) -> Result<Msg, McpError> {
    let mut b = Msg::default();
    b.set_msg(1, &uuid_msg()?);
    b.set_msg(2, &text(sx, value, hidden));
    b.set(
        3,
        Val::Varint(layer_of(sx).map_err(McpError::edit_refused)?),
    );
    Ok(b)
}

/// `Field { name, text, visible }`.
fn field(sx: &Sx, name: &str, value: &str) -> R<Msg> {
    let b = board_text(sx, value, false)?;
    let vis = b.msg(2)?.is_some_and(|t| visible(&t));
    let mut f = Msg::default();
    f.set_string(2, name);
    f.set_msg(3, &b);
    if vis {
        f.set(4, Val::Varint(1));
    }
    Ok(f)
}

fn stroke_style(name: &str) -> u64 {
    match name {
        "solid" => 2,
        "dash" => 3,
        "dot" => 4,
        "dash_dot" => 5,
        "dash_dot_dot" => 6,
        _ => 1,
    }
}

/// `GraphicAttributes` from `(stroke (width) (type))` or `(width)`, and `(fill)`.
fn graphic_attrs(sx: &Sx) -> Msg {
    let (w, style) = match sx.child("stroke") {
        Some(s) => (
            s.child("width").and_then(|w| w.num(0)).unwrap_or(0.0),
            s.child("type")
                .and_then(|t| t.str_arg(0))
                .unwrap_or("solid"),
        ),
        None => (
            sx.child("width").and_then(|w| w.num(0)).unwrap_or(0.0),
            "solid",
        ),
    };
    let mut width = Msg::default();
    width.set_int64(1, nm(w));
    let mut st = Msg::default();
    st.set_msg(1, &width);
    st.set(2, Val::Varint(stroke_style(style)));
    let filled = matches!(
        sx.child("fill").and_then(|f| f.str_arg(0)),
        Some("yes" | "solid")
    );
    let mut fill = Msg::default();
    fill.set(1, Val::Varint(if filled { 2 } else { 1 }));
    let mut a = Msg::default();
    a.set_msg(1, &st);
    a.set_msg(2, &fill);
    a
}

/// `GraphicShape` of `fp_line`, `fp_rect`, `fp_circle`, `fp_arc`, `fp_poly`, `fp_curve`
/// (also the `gr_*` primitives of custom pads). `None`: not a shape.
fn graphic(sx: &Sx) -> Option<Msg> {
    let head = sx.head()?;
    let kind = head.split_once('_').map_or(head, |(_, k)| k);
    let mut g = Msg::default();
    g.set_msg(3, &graphic_attrs(sx));
    let mut geo = Msg::default();
    let field = match kind {
        "line" => {
            geo.set_msg(1, &point(sx, "start")?);
            geo.set_msg(2, &point(sx, "end")?);
            4
        }
        "rect" => {
            let (a, b) = (sx.point("start")?, sx.point("end")?);
            geo.set_msg(1, &vec2(nm(a.0.min(b.0)), nm(a.1.min(b.1))));
            geo.set_msg(2, &vec2(nm(a.0.max(b.0)), nm(a.1.max(b.1))));
            5
        }
        "arc" => {
            geo.set_msg(1, &point(sx, "start")?);
            geo.set_msg(2, &point(sx, "mid")?);
            geo.set_msg(3, &point(sx, "end")?);
            6
        }
        "circle" => {
            geo.set_msg(1, &point(sx, "center")?);
            geo.set_msg(2, &point(sx, "end")?);
            7
        }
        "poly" | "curve" => {
            let pts = sx.child("pts")?;
            if kind == "curve" {
                let xy: Vec<&Sx> = pts.children("xy").collect();
                if xy.len() != 4 {
                    return None;
                }
                for (i, p) in xy.iter().enumerate() {
                    geo.set_msg(i as u32 + 1, &vec2(nm(p.num(0)?), nm(p.num(1)?)));
                }
                9
            } else {
                let mut line = Msg::default();
                for p in pts.items().iter().skip(1) {
                    let mut node = Msg::default();
                    match p.head() {
                        Some("xy") => node.set_msg(1, &vec2(nm(p.num(0)?), nm(p.num(1)?))),
                        Some("arc") => {
                            let mut a = Msg::default();
                            a.set_msg(1, &point(p, "start")?);
                            a.set_msg(2, &point(p, "mid")?);
                            a.set_msg(3, &point(p, "end")?);
                            node.set_msg(2, &a);
                        }
                        _ => continue,
                    }
                    line.fields.push((1, Val::Bytes(node.encode())));
                }
                line.set(2, Val::Varint(1));
                let mut poly = Msg::default();
                poly.set_msg(1, &line);
                geo.set_msg(1, &poly);
                8
            }
        }
        _ => return None,
    };
    g.set_msg(field, &geo);
    Some(g)
}

fn pad_shape(name: &str) -> Option<u64> {
    Some(match name {
        "circle" => 1,
        "rect" => 2,
        "oval" => 3,
        "trapezoid" => 4,
        "roundrect" => 5,
        "chamfered_rect" => 6,
        "custom" => 7,
        _ => return None,
    })
}

/// Pad children that are not transferred.
const PAD_SKIPPED: &[&str] = &[
    "solder_mask_margin",
    "solder_paste_margin",
    "solder_paste_margin_ratio",
    "clearance",
    "zone_connect",
    "thermal_width",
    "thermal_bridge_width",
    "thermal_gap",
    "thermal_bridge_angle",
    "die_length",
    "die_delay",
    "teardrops",
    "property",
    "padstack",
    "zone_layer_connections",
    "tenting",
];

fn pad(sx: &Sx, skipped: &mut Vec<String>) -> Result<Msg, String> {
    let number = sx.str_arg(0).unwrap_or_default();
    let kind = match sx.arg(1).and_then(Sx::text) {
        Some("thru_hole") => 1,
        Some("smd") => 2,
        Some("connect") => 3,
        Some("np_thru_hole") => 4,
        other => return Err(format!("pad '{number}' has an unknown type {other:?}")),
    };
    let shape_name = sx.arg(2).and_then(Sx::text).unwrap_or_default();
    let shape = pad_shape(shape_name).ok_or(format!(
        "pad '{number}' has an unknown shape '{shape_name}'"
    ))?;
    let (x, y, r) = at(sx);
    let size = sx.point("size").unwrap_or((0.0, 0.0));
    let layers = pad_layers(&str_list(sx, "layers"))?;
    for c in sx.items().iter().skip(1) {
        if let Some(h) = c.head().filter(|h| PAD_SKIPPED.contains(h)) {
            push_unique(skipped, &format!("pad {h}"));
        }
    }

    let mut cl = Msg::default();
    cl.set(1, Val::Varint(3)); // PADSTACK::ALL_LAYERS = F.Cu
    cl.set(2, Val::Varint(shape));
    cl.set_msg(3, &vec2(nm(size.0), nm(size.1)));
    if let Some(v) = sx.child("roundrect_rratio").and_then(|c| c.num(0)) {
        cl.set_double(4, v);
    }
    if let Some(v) = sx.child("chamfer_ratio").and_then(|c| c.num(0)) {
        cl.set_double(5, v);
    }
    let corners = str_list(sx, "chamfer");
    if !corners.is_empty() {
        let mut c = Msg::default();
        for (i, n) in ["top_left", "top_right", "bottom_left", "bottom_right"]
            .iter()
            .enumerate()
        {
            if corners.contains(n) {
                c.set(i as u32 + 1, Val::Varint(1));
            }
        }
        cl.set_msg(6, &c);
    }
    if shape == 7 {
        let anchor = sx
            .child("options")
            .and_then(|o| o.child("anchor"))
            .and_then(|a| a.str_arg(0))
            .and_then(pad_shape)
            .unwrap_or(1);
        if let Some(prims) = sx.child("primitives") {
            for p in prims.items().iter().skip(1) {
                match graphic(p) {
                    Some(g) => {
                        let mut s = Msg::default();
                        s.set_msg(1, &g);
                        s.set(2, Val::Varint(3));
                        cl.fields.push((7, Val::Bytes(s.encode())));
                    }
                    None => push_unique(
                        skipped,
                        &format!("pad primitive {}", p.head().unwrap_or("?")),
                    ),
                }
            }
        }
        cl.set(8, Val::Varint(anchor));
    }
    if let Some((dx, dy)) = sx.point("rect_delta") {
        cl.set_msg(10, &vec2(nm(dx), nm(dy)));
    }
    let drill = sx.child("drill");
    if let Some(off) = drill.and_then(|d| d.point("offset")) {
        cl.set_msg(11, &vec2(nm(off.0), nm(off.1)));
    }

    let mut d = Msg::default();
    d.set(1, Val::Varint(3));
    d.set(2, Val::Varint(34));
    if let Some(dr) = drill {
        let oval = dr.has_atom("oval");
        let nums: Vec<f64> = dr
            .items()
            .iter()
            .skip(1)
            .filter_map(|v| v.text()?.parse().ok())
            .collect();
        let dx = nums.first().copied().unwrap_or(0.0);
        let dy = if oval {
            nums.get(1).copied().unwrap_or(dx)
        } else {
            dx
        };
        d.set_msg(3, &vec2(nm(dx), nm(dy)));
        d.set(4, Val::Varint(if oval { 2 } else { 1 }));
    } else {
        d.set(4, Val::Varint(1));
    }

    let mut ps = Msg::default();
    ps.set(1, Val::Varint(1)); // PST_NORMAL
    let mut w = Writer::new();
    w.packed(2, &layers);
    if let Some(b) = Msg::parse(&w.into_bytes())
        .ok()
        .and_then(|m| m.bytes(2).map(<[u8]>::to_vec))
    {
        ps.fields.push((2, Val::Bytes(b)));
    }
    ps.set_msg(3, &d);
    ps.set(4, Val::Varint(1)); // ULR_KEEP
    ps.set_msg(5, &cl);
    let mut ang = Msg::default();
    ang.set_double(1, norm360(r));
    ps.set_msg(6, &ang);

    let mut p = Msg::default();
    p.set_msg(1, &uuid_msg().map_err(|e| e.message)?);
    p.set_string(3, number);
    p.set(5, Val::Varint(kind));
    p.set_msg(6, &ps);
    p.set_msg(7, &vec2(x, y));
    Ok(p)
}

fn push_unique(v: &mut Vec<String>, s: &str) {
    if !v.iter().any(|x| x == s) {
        v.push(s.to_owned());
    }
}

fn xyz(sx: &Sx, name: &str, default: f64) -> Msg {
    let v = sx.child(name).and_then(|c| c.child("xyz"));
    let mut m = Msg::default();
    for i in 0..3 {
        m.set_double(i as u32 + 1, v.and_then(|v| v.num(i)).unwrap_or(default));
    }
    m
}

fn any_msg(type_name: &str, m: &Msg) -> Msg {
    Msg::parse(&board::any(type_name, &m.encode()).into_bytes()).unwrap_or_default()
}

/// Read a `.kicad_mod` text as a footprint at the origin.
///
/// # Errors
/// Text after `cannot read footprint '<lib_id>': `.
pub fn from_kicad_mod(text: &str, lib: &str, name: &str) -> Result<LibFootprint, String> {
    let sx = sexpr::parse(text)?;
    if !matches!(sx.head(), Some("footprint" | "module")) {
        return Err("not a footprint file".into());
    }
    let mut skipped = Vec::new();
    let mut items = Vec::new();
    let mut fields: [Option<Msg>; 4] = [None, None, None, None];
    let mandatory = ["Reference", "Value", "Datasheet", "Description"];
    let mut mount = 3u64;
    let mut attrs = Msg::default();
    let e = |e: McpError| e.message;
    for c in sx.items().iter().skip(2) {
        let Some(head) = c.head() else { continue };
        match head {
            "descr" | "tags" => {}
            "property" => {
                let n = c.str_arg(0).unwrap_or_default();
                let v = c.str_arg(1).unwrap_or_default();
                let f = field(c, n, v).map_err(e)?;
                match mandatory.iter().position(|m| *m == n) {
                    Some(i) => fields[i] = Some(f),
                    None => items.push(any_msg(types::FIELD, &f)),
                }
            }
            "fp_text" => {
                let v = c.str_arg(1).unwrap_or_default();
                match c.str_arg(0) {
                    Some("reference") => fields[0] = Some(field(c, "Reference", v).map_err(e)?),
                    Some("value") => fields[1] = Some(field(c, "Value", v).map_err(e)?),
                    _ => items.push(any_msg(types::TEXT, &board_text(c, v, false).map_err(e)?)),
                }
            }
            "attr" => {
                if c.has_atom("smd") {
                    mount = 2;
                } else if c.has_atom("through_hole") {
                    mount = 1;
                }
                for (i, flag) in [
                    (3u32, "board_only"),
                    (4, "exclude_from_pos_files"),
                    (5, "exclude_from_bom"),
                    (6, "allow_missing_courtyard"),
                    (7, "dnp"),
                    (9, "allow_soldermask_bridges"),
                ] {
                    if c.has_atom(flag) {
                        attrs.set(i, Val::Varint(1));
                    }
                }
            }
            "pad" => items.push(any_msg(types::PAD, &pad(c, &mut skipped)?)),
            "fp_line" | "fp_rect" | "fp_circle" | "fp_arc" | "fp_poly" | "fp_curve" => {
                let g = graphic(c).ok_or(format!("{head} without its points"))?;
                let mut s = Msg::default();
                s.set_msg(1, &g);
                s.set(2, Val::Varint(layer_of(c)?));
                s.set_msg(4, &uuid_msg().map_err(e)?);
                items.push(any_msg(types::SHAPE, &s));
            }
            "model" => {
                let mut m = Msg::default();
                m.set_string(1, c.str_arg(0).unwrap_or_default());
                m.set_msg(2, &xyz(c, "scale", 1.0));
                m.set_msg(3, &xyz(c, "rotate", 0.0));
                m.set_msg(4, &xyz(c, "offset", 0.0));
                if !yes(c, "hide") {
                    m.set(5, Val::Varint(1));
                }
                m.set_double(6, c.child("opacity").and_then(|o| o.num(0)).unwrap_or(1.0));
                items.push(any_msg(types::MODEL, &m));
            }
            h if IGNORED.contains(&h) => {}
            h => push_unique(&mut skipped, h),
        }
    }
    attrs.set(8, Val::Varint(mount));
    let text_of = |k: &str| {
        sx.child(k)
            .and_then(|d| d.str_arg(0))
            .unwrap_or_default()
            .to_owned()
    };
    let mut lid = Msg::default();
    lid.set_string(1, lib);
    lid.set_string(2, name);
    let mut dattr = Msg::default();
    dattr.set_string(1, &text_of("descr"));
    dattr.set_string(2, &text_of("tags"));
    let mut def = Msg::default();
    def.set_msg(1, &lid);
    def.set_msg(3, &dattr);
    def.set_msgs(11, &items);

    let mut fp = Msg::default();
    fp.set_msg(1, &uuid_msg().map_err(e)?);
    fp.set_msg(2, &vec2(0, 0));
    let mut o = Msg::default();
    o.set_double(1, 0.0);
    fp.set_msg(3, &o);
    fp.set(4, Val::Varint(3));
    fp.set(5, Val::Varint(board::LS_UNLOCKED));
    fp.set_msg(6, &def);
    for (i, f) in fields.iter().enumerate() {
        if let Some(f) = f {
            fp.set_msg(7 + i as u32, f);
        }
    }
    fp.set_msg(11, &attrs);
    skipped.sort();
    Ok(LibFootprint {
        item: Item {
            type_name: types::FOOTPRINT.into(),
            msg: fp,
        },
        skipped,
    })
}

/// Set the text of the reference field.
///
/// # Errors
/// Unreadable message.
pub fn set_field_text(fp: &mut Item, n: u32, value: &str) -> R<()> {
    fp.msg.edit(n, |f: &mut Msg| {
        f.edit(3, |b: &mut Msg| {
            b.edit(2, |t: &mut Msg| {
                t.set_string(5, value);
                Ok::<(), McpError>(())
            })
        })
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn layer_names() {
        assert_eq!(layer_id("F.Cu"), Some(3));
        assert_eq!(layer_id("In2.Cu"), Some(5));
        assert_eq!(layer_id("B.Cu"), Some(34));
        assert_eq!(layer_id("F.Silkscreen"), Some(40));
        assert_eq!(layer_id("User.1"), Some(53));
        assert_eq!(layer_id("User.10"), Some(63));
        assert_eq!(layer_id("In31.Cu"), None);
        assert_eq!(layer_id("F.Nope"), None);
        assert_eq!(copper_layer_id("F.SilkS"), None);
        assert_eq!(flip_layer(40), 39);
        assert_eq!(flip_layer(39), 40);
        assert_eq!(flip_layer(50), 49);
        assert_eq!(flip_layer(52), 51);
        assert_eq!(flip_layer(3), 34);
        assert_eq!(flip_layer(47), 47);
        assert_eq!(pad_layers(&["*.Cu", "*.Mask"]).unwrap().len(), 34);
        assert_eq!(
            pad_layers(&["F.Cu", "X.Y"]).unwrap_err(),
            "unknown layer 'X.Y'"
        );
    }

    #[test]
    fn rotation_is_kicad_rotate_point() {
        // KiCad: RotatePoint by 90 deg maps (1, 0) to (0, -1) (y down, counter-clockwise).
        assert_eq!(rotate(1.0, 0.0, 90.0), (0.0, -1.0));
        assert_eq!(rotate(1.0, 2.0, 180.0), (-1.0, -2.0));
        assert_eq!(rotate(1.0, 2.0, -90.0), (-2.0, 1.0));
        let (x, y) = rotate(1.0, 0.0, 45.0);
        assert!((x - 0.5f64.sqrt()).abs() < 1e-12 && (y + 0.5f64.sqrt()).abs() < 1e-12);
        assert_eq!(norm180(270.0), -90.0);
        assert_eq!(norm180(180.0), 180.0);
        assert_eq!(norm360(-90.0), 270.0);
    }

    const FP: &str = r#"(footprint "T" (version 20241229) (layer "F.Cu")
      (descr "test") (tags "t")
      (property "Reference" "REF**" (at 0 -1 0) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))
      (property "Value" "T" (at 0 1 0) (layer "F.Fab") (hide yes) (effects (font (size 1 1) (thickness 0.15))))
      (attr smd)
      (fp_rect (start -1 -0.5) (end 1 0.5) (stroke (width 0.05) (type solid)) (fill no) (layer "F.CrtYd"))
      (pad "1" smd roundrect (at -0.8 0 90) (size 0.8 0.9) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.25) (solder_mask_margin 0.1))
      (zone (net 0))
    )"#;

    fn child(fp: &Item, t: &str) -> Item {
        let def = fp.msg.msg(6).unwrap().unwrap();
        def.msgs(11)
            .unwrap()
            .iter()
            .map(|a| Item::from_any(&a.encode()).unwrap())
            .find(|i| i.type_name == t)
            .unwrap()
    }

    #[test]
    fn kicad_mod_becomes_a_footprint_instance() {
        let f = from_kicad_mod(FP, "Lib", "T").unwrap();
        assert_eq!(f.skipped, vec!["pad solder_mask_margin", "zone"]);
        let m = &f.item.msg;
        let lid = m.msg(6).unwrap().unwrap().msg(1).unwrap().unwrap();
        assert_eq!((lid.string(1), lid.string(2)), ("Lib".into(), "T".into()));
        assert_eq!(f.item.reference().as_deref(), Some("REF**"));
        assert_eq!(m.msg(11).unwrap().unwrap().uint(8), 2, "SMD");
        let value = m.msg(8).unwrap().unwrap();
        assert_eq!(value.uint(4), 0, "hidden value");
        let pad = child(&f.item, types::PAD);
        assert_eq!(pad.msg.string(3), "1");
        let pos = pad.msg.msg(7).unwrap().unwrap();
        assert_eq!((pos.int64(1), pos.int64(2)), (-800_000, 0));
        let ps = pad.msg.msg(6).unwrap().unwrap();
        assert_eq!(ps.msg(6).unwrap().unwrap().double(1), 90.0);
        let layers =
            crate::proto::get_uints(&crate::proto::fields(&ps.encode()).unwrap(), 2).unwrap();
        assert_eq!(layers, vec![3, 42, 38]);
        let cl = ps.msg(5).unwrap().unwrap();
        assert_eq!((cl.uint(1), cl.uint(2), cl.double(4)), (3, 5, 0.25));
    }

    #[test]
    fn broken_kicad_mod_is_refused() {
        assert_eq!(
            from_kicad_mod("(symbol x)", "L", "T").unwrap_err(),
            "not a footprint file"
        );
        assert_eq!(
            from_kicad_mod("(footprint \"T\" (pad \"1\" smd blob (at 0 0)))", "L", "T")
                .unwrap_err(),
            "pad '1' has an unknown shape 'blob'"
        );
        assert_eq!(
            from_kicad_mod(
                "(footprint \"T\" (fp_line (start 0 0) (layer \"Q\")))",
                "L",
                "T"
            )
            .unwrap_err(),
            "fp_line without its points"
        );
        assert!(from_kicad_mod("(footprint", "L", "T").is_err());
    }

    #[test]
    fn placing_moves_rotates_and_flips_children() {
        let mut f = from_kicad_mod(FP, "Lib", "T").unwrap().item;
        let xf = Xf {
            from: (0, 0),
            to: (nm(50.0), nm(40.0)),
            deg: 90.0,
            mirror: false,
        };
        transform(&mut f, &xf).unwrap();
        assert_eq!(placement(&f), (50.0, 40.0, 90.0));
        let pad = child(&f, types::PAD);
        let p = pad.msg.msg(7).unwrap().unwrap();
        // (-0.8, 0) turned by 90 deg: (0, 0.8).
        assert_eq!((p.int64(1), p.int64(2)), (nm(50.0), nm(40.8)));
        let ps = pad.msg.msg(6).unwrap().unwrap();
        assert_eq!(ps.msg(6).unwrap().unwrap().double(1), 180.0);
        // Rectangle -1..1 x -0.5..0.5 turned by 90 deg: -0.5..0.5 x -1..1.
        let r = child(&f, types::SHAPE)
            .msg
            .msg(1)
            .unwrap()
            .unwrap()
            .msg(5)
            .unwrap()
            .unwrap();
        let tl = r.msg(1).unwrap().unwrap();
        assert_eq!((tl.int64(1), tl.int64(2)), (nm(49.5), nm(39.0)));

        let mut b = from_kicad_mod(FP, "Lib", "T").unwrap().item;
        transform(
            &mut b,
            &Xf {
                from: (0, 0),
                to: (0, 0),
                deg: 0.0,
                mirror: true,
            },
        )
        .unwrap();
        assert_eq!(b.msg.uint(4), 34, "footprint on B.Cu");
        let ps = child(&b, types::PAD).msg.msg(6).unwrap().unwrap();
        let layers =
            crate::proto::get_uints(&crate::proto::fields(&ps.encode()).unwrap(), 2).unwrap();
        assert_eq!(layers, vec![34, 41, 37]);
        assert_eq!(ps.msg(6).unwrap().unwrap().double(1), 270.0, "-90");
        let reff = b.msg.msg(7).unwrap().unwrap().msg(3).unwrap().unwrap();
        assert_eq!(reff.uint(3), 39, "reference on B.SilkS");
        let t = reff.msg(2).unwrap().unwrap();
        assert_eq!(t.msg(2).unwrap().unwrap().int64(2), nm(1.0), "y mirrored");
        assert_eq!(t.msg(3).unwrap().unwrap().uint(11), 1, "text mirrored");
    }

    #[test]
    fn odd_angle_turns_a_rectangle_into_a_polygon_and_refuses_unknown_children() {
        let mut f = from_kicad_mod(FP, "Lib", "T").unwrap().item;
        transform(
            &mut f,
            &Xf {
                from: (0, 0),
                to: (0, 0),
                deg: 30.0,
                mirror: false,
            },
        )
        .unwrap();
        let g = child(&f, types::SHAPE).msg.msg(1).unwrap().unwrap();
        assert!(!g.has(5) && g.has(8));
        let mut def = f.msg.msg(6).unwrap().unwrap();
        let mut items = def.msgs(11).unwrap();
        items.push(any_msg(types::ZONE, &Msg::default()));
        def.set_msgs(11, &items);
        f.msg.set_msg(6, &def);
        let e = transform(
            &mut f,
            &Xf {
                from: (0, 0),
                to: (1, 0),
                deg: 0.0,
                mirror: false,
            },
        )
        .unwrap_err();
        assert_eq!(e.name, "edit_refused");
        assert!(
            e.message
                .ends_with("it has an item of type zone that lohuwika-mcp cannot move"),
            "{}",
            e.message
        );
    }

    #[test]
    fn native_separators() {
        // Positive: a URI with `/` gets the separators of the system.
        let p = native("base/lib/My.pretty");
        let want = Path::new("base").join("lib").join("My.pretty");
        assert_eq!(p.display().to_string(), want.display().to_string());
        // Negative: `\` is only a separator on Windows; elsewhere it stays part of the name.
        let q = native("lib\\My.pretty");
        assert_eq!(q.display().to_string(), "lib\\My.pretty");
        if cfg!(windows) {
            assert_eq!(q.components().count(), 2);
            assert_eq!(
                native("C:/kicad/lib").display().to_string(),
                "C:\\kicad\\lib"
            );
        } else {
            assert_eq!(q.components().count(), 1);
        }
    }

    #[test]
    fn library_tables() {
        let d = std::env::temp_dir().join(format!("lohuwika-mcp-fp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        // TC-343-1: joined part by part; `join("lib/My.pretty")` kept a `/` on Windows, which the
        // message must not show (docs/api/mcp.md, footprints).
        let lib = d.join("lib").join("My.pretty");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::write(lib.join("A.kicad_mod"), FP).unwrap();
        std::fs::write(
            d.join("fp-lib-table"),
            "(fp_lib_table (version 7)\n (lib (name \"My\")(type \"KiCad\")(uri \"${KIPRJMOD}/lib/My.pretty\")(options \"\")(descr \"\"))\n (lib (name \"Off\")(type \"KiCad\")(uri \"x\")(disabled))\n (lib (name \"Leg\")(type \"Legacy\")(uri \"x\")))",
        )
        .unwrap();
        let cfg = d.join("cfg");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(cfg.join("fp-lib-table"), "(fp_lib_table (version 7))").unwrap();
        let env = LibEnv {
            project_dir: Some(d.clone()),
            config_dir: Some(cfg),
        };
        assert_eq!(find("My", "A", &env).unwrap(), lib.join("A.kicad_mod"));
        assert_eq!(
            find("My", "B", &env).unwrap_err(),
            format!("no file {}", lib.join("B.kicad_mod").display())
        );
        assert_eq!(
            find("Off", "A", &env).unwrap_err(),
            "library 'Off' is not in fp-lib-table"
        );
        assert_eq!(
            find("Leg", "A", &env).unwrap_err(),
            "library 'Leg' has type Legacy; only KiCad libraries are supported"
        );
        assert_eq!(
            find("Nope", "A", &env).unwrap_err(),
            "library 'Nope' is not in fp-lib-table"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }
}
