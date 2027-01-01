// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! MCP tools that edit the open board (LoHuWiKa#022), level `edit`.
//!
//! Every call: checks and reads first (`GetOpenDocuments`, `GetItemsById`, `GetItems`,
//! `GetNets`), refusals before any write; then, with `--confirm on`, the owner's
//! confirmation; then the reads again and exactly one commit (`BeginCommit`, items,
//! `EndCommit` with the message `lohuwika-mcp: <tool>`). One Ctrl+Z in KiCad undoes one
//! call. A KiCad error drops the commit and is returned unchanged. Files are never
//! written. Spec: `docs/api/mcp.md`, section "PCB edit tools".

use crate::board::{self, types, Board, Item, Pcb, Writes};
use crate::confirm::Confirmations;
use crate::error::McpError;
use crate::footprint::{self, mm, nm, LibEnv, Xf};
use crate::msg::{Msg, Val};
use crate::server::{Context, Log};
use crate::tools::{param as p, Component, Kind, Level, Param, Tool};
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex};

type R<T> = Result<T, McpError>;

/// Largest coordinate in mm (KiCad stores nm in 32 bits: about ±2147 mm).
pub const MAX_MM: f64 = 2000.0;

/// Settings of the edit tools.
#[derive(Clone)]
pub struct EditConfig {
    /// `Some`: every call waits for the owner (`--confirm on`).
    pub confirm: Option<Arc<Confirmations>>,
    /// Server log.
    pub log: Log,
}

struct Shared {
    cfg: EditConfig,
    // One call at a time: KiCad keeps one open commit per client name.
    busy: Mutex<()>,
}

/// What one call writes, and what it reports.
struct Plan {
    writes: Writes,
    /// `(uuid, type, before)` of changed items.
    changed: Vec<(String, String, Value)>,
    /// Extra answer fields.
    extra: Map<String, Value>,
}

type Planner = dyn Fn(&Pcb<'_>, &Board, &Map<String, Value>) -> R<Plan> + Send + Sync;

fn num(args: &Map<String, Value>, name: &str) -> Option<f64> {
    args.get(name).and_then(Value::as_f64)
}

fn text<'a>(args: &'a Map<String, Value>, name: &str) -> &'a str {
    args.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn coord(args: &Map<String, Value>, name: &str) -> R<f64> {
    let v = num(args, name).unwrap_or(0.0);
    if v.abs() > MAX_MM {
        return Err(McpError::invalid_params(format!(
            "argument '{name}' is out of range (-{MAX_MM} to {MAX_MM} mm)"
        )));
    }
    Ok(v)
}

fn positive(args: &Map<String, Value>, name: &str) -> R<f64> {
    let v = num(args, name).unwrap_or(0.0);
    if v <= 0.0 || v > MAX_MM {
        return Err(McpError::invalid_params(format!(
            "argument '{name}' must be greater than 0 and at most {MAX_MM} mm"
        )));
    }
    Ok(v)
}

fn locked(uuid: &str) -> McpError {
    McpError::edit_refused(format!("item {uuid} is locked"))
}

fn kiid_msg(id: &str) -> Msg {
    let mut k = Msg::default();
    k.set_string(1, id);
    k
}

fn vec2(x: f64, y: f64) -> Msg {
    let mut v = Msg::default();
    v.set_int64(1, nm(x));
    v.set_int64(2, nm(y));
    v
}

fn net_msg(name: &str) -> Msg {
    let mut n = Msg::default();
    n.set_string(2, name);
    n
}

fn check_net(pcb: &Pcb<'_>, b: &Board, net: &str) -> R<()> {
    if pcb.nets(b)?.iter().any(|n| n == net) {
        Ok(())
    } else {
        Err(McpError::edit_refused(format!("net '{net}' not found")))
    }
}

fn check_reference(pcb: &Pcb<'_>, b: &Board, reference: &str, except: &str) -> R<()> {
    let taken = pcb
        .items(b, &[board::KOT_PCB_FOOTPRINT])?
        .iter()
        .any(|f| f.uuid() != except && f.reference().as_deref() == Some(reference));
    if taken {
        Err(McpError::edit_refused(format!(
            "reference '{reference}' already exists"
        )))
    } else {
        Ok(())
    }
}

/// Read one item; refuse a locked one (R6: the lock state is read, nothing is written).
fn unlocked(pcb: &Pcb<'_>, b: &Board, uuid: &str) -> R<Item> {
    let item = pcb
        .items_by_id(b, &[uuid.to_owned()])?
        .pop()
        .ok_or_else(|| McpError::edit_refused(board::NOT_PRESENT))?;
    if item.locked() {
        return Err(locked(uuid));
    }
    Ok(item)
}

fn plan(writes: Writes) -> Plan {
    Plan {
        writes,
        changed: Vec::new(),
        extra: Map::new(),
    }
}

/// Position and rotation of a movable item, for `before` and `after`.
fn where_is(item: &Item) -> Value {
    let p = |n: u32| item.msg.msg(n).ok().flatten().unwrap_or_default();
    match item.type_name.as_str() {
        types::FOOTPRINT => {
            let (x, y, r) = footprint::placement(item);
            json!({"x_mm": x, "y_mm": y, "rotation": r})
        }
        types::VIA => json!({"x_mm": mm(p(2).int64(1)), "y_mm": mm(p(2).int64(2))}),
        types::TRACK | types::ARC => json!({
            "x_mm": mm(p(2).int64(1)), "y_mm": mm(p(2).int64(2)),
            "end_x_mm": mm(p(if item.type_name == types::ARC { 4 } else { 3 }).int64(1)),
            "end_y_mm": mm(p(if item.type_name == types::ARC { 4 } else { 3 }).int64(2)),
        }),
        _ => Value::Null,
    }
}

fn plan_move(pcb: &Pcb<'_>, b: &Board, args: &Map<String, Value>) -> R<Plan> {
    let uuid = text(args, "uuid");
    let (x, y) = (coord(args, "x_mm")?, coord(args, "y_mm")?);
    let rotation = num(args, "rotation");
    let mut item = unlocked(pcb, b, uuid)?;
    let before = where_is(&item);
    match item.type_name.as_str() {
        types::FOOTPRINT => {
            let (_, _, or) = footprint::placement(&item);
            let pos = item.msg.msg(2)?.unwrap_or_default();
            let xf = Xf {
                from: (pos.int64(1), pos.int64(2)),
                to: (nm(x), nm(y)),
                deg: rotation.map_or(0.0, |r| r - or),
                mirror: false,
            };
            footprint::transform(&mut item, &xf)?;
        }
        t @ (types::VIA | types::TRACK | types::ARC) => {
            if rotation.is_some() {
                return Err(McpError::edit_refused(format!(
                    "rotation applies only to footprints; item {uuid} is a {}",
                    board::kind_name(t)
                )));
            }
            let start = item.msg.msg(2)?.unwrap_or_default();
            let (dx, dy) = (nm(x) - start.int64(1), nm(y) - start.int64(2));
            let fields: &[u32] = match t {
                types::VIA => &[2],
                types::TRACK => &[2, 3],
                _ => &[2, 3, 4],
            };
            for f in fields {
                let p = item.msg.msg(*f)?.unwrap_or_default();
                let mut n = Msg::default();
                n.set_int64(1, p.int64(1) + dx);
                n.set_int64(2, p.int64(2) + dy);
                item.msg.set_msg(*f, &n);
            }
        }
        t => {
            return Err(McpError::edit_refused(format!(
                "pcb_move_item cannot move a {}; it moves footprints, tracks, arcs and vias",
                board::kind_name(t)
            )))
        }
    }
    let mut p = plan(Writes {
        update: vec![item.clone()],
        ..Writes::default()
    });
    p.changed.push((uuid.to_owned(), item.type_name, before));
    Ok(p)
}

fn layer_arg(args: &Map<String, Value>, name: &str, default: &str) -> R<(String, u64)> {
    let l = args.get(name).and_then(Value::as_str).unwrap_or(default);
    let id = footprint::copper_layer_id(l).ok_or_else(|| {
        McpError::invalid_params(format!(
            "argument '{name}' must be a copper layer (F.Cu, In1.Cu to In30.Cu, B.Cu)"
        ))
    })?;
    Ok((l.to_owned(), id))
}

fn plan_place(pcb: &Pcb<'_>, b: &Board, args: &Map<String, Value>) -> R<Plan> {
    let lib_id = text(args, "lib_id");
    let reference = text(args, "ref");
    let (x, y) = (coord(args, "x_mm")?, coord(args, "y_mm")?);
    let rotation = num(args, "rotation").unwrap_or(0.0);
    let side = args.get("layer").and_then(Value::as_str).unwrap_or("F.Cu");
    if side != "F.Cu" && side != "B.Cu" {
        return Err(McpError::invalid_params(
            "argument 'layer' must be F.Cu or B.Cu",
        ));
    }
    let (lib, name) = footprint::split_lib_id(lib_id).map_err(McpError::invalid_params)?;
    if reference.trim().is_empty() {
        return Err(McpError::invalid_params("argument 'ref' must not be empty"));
    }
    check_reference(pcb, b, reference, "")?;
    let env = LibEnv::from_env(&b.project_dir);
    let path = footprint::find(lib, name, &env)
        .map_err(|e| McpError::edit_refused(format!("footprint '{lib_id}' not found: {e}")))?;
    let text = std::fs::read_to_string(&path)
        .map_err(|e| McpError::edit_refused(format!("cannot read footprint '{lib_id}': {e}")))?;
    let mut fp = footprint::from_kicad_mod(&text, lib, name)
        .map_err(|e| McpError::edit_refused(format!("cannot read footprint '{lib_id}': {e}")))?;
    footprint::set_field_text(&mut fp.item, 7, reference)?;
    footprint::transform(
        &mut fp.item,
        &Xf {
            from: (0, 0),
            to: (nm(x), nm(y)),
            deg: rotation,
            mirror: side == "B.Cu",
        },
    )?;
    let mut p = plan(Writes {
        create: vec![fp.item],
        ..Writes::default()
    });
    p.extra.insert("not_transferred".into(), json!(fp.skipped));
    Ok(p)
}

fn plan_track(pcb: &Pcb<'_>, b: &Board, args: &Map<String, Value>) -> R<Plan> {
    let net = text(args, "net");
    let (_, layer) = layer_arg(args, "layer", "")?;
    let width = positive(args, "width_mm")?;
    let pts: Vec<(f64, f64)> = args
        .get("points")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|p| (p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)))
                .collect()
        })
        .unwrap_or_default();
    if pts.len() < 2 {
        return Err(McpError::invalid_params(
            "argument 'points' needs at least 2 points",
        ));
    }
    if pts
        .iter()
        .any(|(x, y)| x.abs() > MAX_MM || y.abs() > MAX_MM)
    {
        return Err(McpError::invalid_params(format!(
            "argument 'points' is out of range (-{MAX_MM} to {MAX_MM} mm)"
        )));
    }
    if pts
        .windows(2)
        .any(|w| nm(w[0].0) == nm(w[1].0) && nm(w[0].1) == nm(w[1].1))
    {
        return Err(McpError::invalid_params(
            "argument 'points' has two equal points in a row",
        ));
    }
    check_net(pcb, b, net)?;
    let mut create = Vec::new();
    for w in pts.windows(2) {
        create.push(track_item(
            &board::new_uuid()?,
            w[0],
            w[1],
            width,
            layer,
            net,
        ));
    }
    Ok(plan(Writes {
        create,
        ..Writes::default()
    }))
}

fn plan_via(pcb: &Pcb<'_>, b: &Board, args: &Map<String, Value>) -> R<Plan> {
    let net = text(args, "net");
    let (x, y) = (coord(args, "x_mm")?, coord(args, "y_mm")?);
    let d = positive(args, "diameter_mm")?;
    let drill = positive(args, "drill_mm")?;
    if drill >= d {
        return Err(McpError::invalid_params(
            "argument 'drill_mm' must be smaller than 'diameter_mm'",
        ));
    }
    check_net(pcb, b, net)?;
    Ok(plan(Writes {
        create: vec![via_item(&board::new_uuid()?, (x, y), d, drill, net)],
        ..Writes::default()
    }))
}

/// A new unlocked `Track` (mm, `BoardLayer`).
#[must_use]
pub fn track_item(
    id: &str,
    a: (f64, f64),
    b: (f64, f64),
    width: f64,
    layer: u64,
    net: &str,
) -> Item {
    let mut t = Msg::default();
    t.set_msg(1, &kiid_msg(id));
    t.set_msg(2, &vec2(a.0, a.1));
    t.set_msg(3, &vec2(b.0, b.1));
    let mut wd = Msg::default();
    wd.set_int64(1, nm(width));
    t.set_msg(4, &wd);
    t.set(5, Val::Varint(board::LS_UNLOCKED));
    t.set(6, Val::Varint(layer));
    t.set_msg(7, &net_msg(net));
    Item {
        type_name: types::TRACK.into(),
        msg: t,
    }
}

/// A new unlocked through `Via` (mm).
#[must_use]
pub fn via_item(id: &str, (x, y): (f64, f64), d: f64, drill: f64, net: &str) -> Item {
    let mut dr = Msg::default();
    dr.set(1, Val::Varint(3));
    dr.set(2, Val::Varint(34));
    dr.set_msg(3, &vec2(drill, drill));
    dr.set(4, Val::Varint(1));
    let mut cl = Msg::default();
    cl.set(1, Val::Varint(3));
    cl.set(2, Val::Varint(1));
    cl.set_msg(3, &vec2(d, d));
    let mut ps = Msg::default();
    ps.set(1, Val::Varint(1));
    ps.set_msg(3, &dr);
    ps.set(4, Val::Varint(1));
    ps.set_msg(5, &cl);
    let mut v = Msg::default();
    v.set_msg(1, &kiid_msg(id));
    v.set_msg(2, &vec2(x, y));
    v.set_msg(3, &ps);
    v.set(4, Val::Varint(board::LS_UNLOCKED));
    v.set_msg(5, &net_msg(net));
    v.set(6, Val::Varint(1));
    Item {
        type_name: types::VIA.into(),
        msg: v,
    }
}

fn plan_delete(pcb: &Pcb<'_>, b: &Board, args: &Map<String, Value>) -> R<Plan> {
    let mut ids: Vec<String> = Vec::new();
    for v in args
        .get("uuids")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let s = v.as_str().unwrap_or_default().to_owned();
        if !ids.contains(&s) {
            ids.push(s);
        }
    }
    if ids.is_empty() {
        return Err(McpError::invalid_params(
            "argument 'uuids' must not be empty",
        ));
    }
    for item in pcb.items_by_id(b, &ids)? {
        let uuid = item.uuid();
        match item.type_name.as_str() {
            types::PAD | types::FIELD => {
                return Err(McpError::edit_refused(format!(
                    "item {uuid} is a {} of a footprint; edit or delete the footprint",
                    board::kind_name(&item.type_name)
                )))
            }
            t if board::lock_field(t).is_none() => {
                return Err(McpError::edit_refused(format!(
                    "pcb_delete_items cannot delete a {}",
                    board::kind_name(t)
                )))
            }
            _ => {}
        }
        if item.locked() {
            return Err(locked(&uuid));
        }
    }
    Ok(plan(Writes {
        delete: ids,
        ..Writes::default()
    }))
}

/// Field number of a mandatory footprint field in `FootprintInstance`.
fn mandatory(name: &str) -> Option<u32> {
    Some(match name {
        "Reference" => 7,
        "Value" => 8,
        "Datasheet" => 9,
        "Description" => 10,
        _ => return None,
    })
}

fn plan_field(pcb: &Pcb<'_>, b: &Board, args: &Map<String, Value>) -> R<Plan> {
    let uuid = text(args, "uuid");
    let name = text(args, "name");
    let value = text(args, "value");
    if name.trim().is_empty() {
        return Err(McpError::invalid_params(
            "argument 'name' must not be empty",
        ));
    }
    let mut fp = unlocked(pcb, b, uuid)?;
    if fp.type_name != types::FOOTPRINT {
        return Err(McpError::edit_refused(format!(
            "item {uuid} is a {}; pcb_set_field changes fields of footprints",
            board::kind_name(&fp.type_name)
        )));
    }
    let before;
    if let Some(n) = mandatory(name) {
        if n == 7 {
            if value.trim().is_empty() {
                return Err(McpError::invalid_params(
                    "argument 'value' must not be empty for the field Reference",
                ));
            }
            check_reference(pcb, b, value, uuid)?;
        }
        before = fp.msg.msg(n)?.and_then(|f| board::field_value(&f));
        footprint::set_field_text(&mut fp, n, value)?;
    } else {
        let mut def = fp.msg.msg(6)?.unwrap_or_default();
        let mut items = def.msgs(11)?;
        let mut found = None;
        for a in &mut items {
            let mut it = Item::from_any(&a.encode())?;
            if it.type_name == types::FIELD && it.msg.string(2) == name {
                found = board::field_value(&it.msg);
                it.msg.edit(3, |bt: &mut Msg| {
                    bt.edit(2, |t: &mut Msg| {
                        t.set_string(5, value);
                        Ok::<(), McpError>(())
                    })
                })?;
                *a = Msg::parse(&it.to_any().into_bytes())?;
                break;
            }
        }
        if found.is_none() {
            items.push(Msg::parse(
                &new_user_field(&fp, name, value)?.to_any().into_bytes(),
            )?);
        }
        before = found;
        def.set_msgs(11, &items);
        fp.msg.set_msg(6, &def);
    }
    let mut p = plan(Writes {
        update: vec![fp.clone()],
        ..Writes::default()
    });
    p.changed.push((
        uuid.to_owned(),
        fp.type_name,
        json!({"name": name, "value": before}),
    ));
    Ok(p)
}

/// A new hidden user field on the fabrication layer of the footprint's side.
fn new_user_field(fp: &Item, name: &str, value: &str) -> R<Item> {
    let pos = fp.msg.msg(2)?.unwrap_or_default();
    let mut size = Msg::default();
    size.set_int64(1, 1_000_000);
    size.set_int64(2, 1_000_000);
    let mut stroke = Msg::default();
    stroke.set_int64(1, 150_000);
    let mut a = Msg::default();
    a.set(2, Val::Varint(2));
    a.set(3, Val::Varint(2));
    a.set_double(5, 1.0);
    a.set_msg(6, &stroke);
    a.set(13, Val::Varint(1));
    a.set_msg(14, &size);
    let mut t = Msg::default();
    t.set_msg(2, &pos);
    t.set_msg(3, &a);
    t.set_string(5, value);
    let mut bt = Msg::default();
    bt.set_msg(1, &kiid_msg(&board::new_uuid()?));
    bt.set_msg(2, &t);
    bt.set(3, Val::Varint(if fp.msg.uint(4) == 34 { 51 } else { 52 }));
    let mut f = Msg::default();
    f.set_string(2, name);
    f.set_msg(3, &bt);
    Ok(Item {
        type_name: types::FIELD.into(),
        msg: f,
    })
}

fn after_of(
    uuid: &str,
    kind: &str,
    before: &Value,
    updated: &[Item],
    args: &Map<String, Value>,
) -> Value {
    if before.get("name").is_some() {
        return json!({"name": text(args, "name"), "value": text(args, "value")});
    }
    updated
        .iter()
        .find(|i| i.uuid().eq_ignore_ascii_case(uuid) && i.type_name == kind)
        .map_or(Value::Null, where_is)
}

fn run(
    shared: &Shared,
    tool: &str,
    planner: &Planner,
    ctx: &Context,
    args: &Map<String, Value>,
) -> R<Value> {
    let lock = || {
        shared
            .busy
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    let pcb = Pcb { kicad: &ctx.kicad };
    if let Some(c) = &shared.cfg.confirm {
        {
            let _g = lock();
            let b = pcb.open_board()?;
            planner(&pcb, &b, args)?;
        }
        c.wait(tool, &Value::Object(args.clone()), &shared.cfg.log)?;
    }
    let _g = lock();
    let b = pcb.open_board()?;
    let plan = planner(&pcb, &b, args)?;
    let done = pcb.commit(&b, &format!("lohuwika-mcp: {tool}"), &plan.writes)?;
    let mut created = done.created.clone();
    if created.is_empty() || created.iter().any(String::is_empty) {
        created = plan.writes.create.iter().map(Item::uuid).collect();
    }
    let changed: Vec<Value> = plan
        .changed
        .iter()
        .map(|(uuid, kind, before)| {
            json!({
                "uuid": uuid,
                "type": board::kind_name(kind),
                "before": before,
                "after": after_of(uuid, kind, before, &done.updated, args),
            })
        })
        .collect();
    let mut out = json!({
        "commit_id": done.commit_id,
        "created": created,
        "changed": changed,
        "deleted": plan.writes.delete,
    });
    if let Some(o) = out.as_object_mut() {
        o.extend(plan.extra);
    }
    Ok(out)
}

fn tool(
    shared: &Arc<Shared>,
    name: &'static str,
    description: &'static str,
    params: Vec<Param>,
    planner: fn(&Pcb<'_>, &Board, &Map<String, Value>) -> R<Plan>,
) -> Tool {
    let s = Arc::clone(shared);
    Tool {
        name,
        description,
        level: Level::Edit,
        needs: &[Component::Kicad],
        params,
        handler: Arc::new(move |ctx, args| run(&s, name, &planner, ctx, args)),
    }
}

/// The PCB edit tools of LoHuWiKa#022.
#[must_use]
pub fn tools(cfg: EditConfig) -> Vec<Tool> {
    let s = Arc::new(Shared {
        cfg,
        busy: Mutex::new(()),
    });
    vec![
        tool(
            &s,
            "pcb_place_footprint",
            "Place a footprint from a KiCad library (project or global fp-lib-table) on the \
             open board. One undoable KiCad commit; the answer has commit_id and the UUID in \
             created.",
            vec![
                p(
                    "lib_id",
                    Kind::Str,
                    true,
                    "<library>:<footprint>, e.g. Resistor_SMD:R_0603_1608Metric.",
                ),
                p(
                    "ref",
                    Kind::Str,
                    true,
                    "Reference designator, e.g. R99. Must be new on the board.",
                ),
                p("x_mm", Kind::Num, true, "X of the footprint origin in mm."),
                p(
                    "y_mm",
                    Kind::Num,
                    true,
                    "Y of the footprint origin in mm (KiCad: y grows downwards).",
                ),
                p(
                    "rotation",
                    Kind::Num,
                    false,
                    "Orientation in degrees, counter-clockwise. Default 0.",
                ),
                p("layer", Kind::Str, false, "F.Cu (default) or B.Cu."),
            ],
            plan_place,
        ),
        tool(
            &s,
            "pcb_move_item",
            "Move a footprint, track, arc or via. A footprint moves with all its pads, \
             shapes and texts; rotation sets its orientation. Tracks and vias move so that \
             their start point lands on (x_mm, y_mm). The answer has before and after.",
            vec![
                p("uuid", Kind::Str, true, "UUID of the item."),
                p("x_mm", Kind::Num, true, "New X in mm."),
                p("y_mm", Kind::Num, true, "New Y in mm."),
                p(
                    "rotation",
                    Kind::Num,
                    false,
                    "New orientation in degrees (footprints only). Default: unchanged.",
                ),
            ],
            plan_move,
        ),
        tool(
            &s,
            "pcb_add_track",
            "Add a track along the given points (one straight segment between two points) \
             on a copper layer, in an existing net.",
            vec![
                p("net", Kind::Str, true, "Name of an existing net, e.g. GND."),
                p(
                    "layer",
                    Kind::Str,
                    true,
                    "Copper layer: F.Cu, In1.Cu to In30.Cu, B.Cu.",
                ),
                p("width_mm", Kind::Num, true, "Track width in mm."),
                p(
                    "points",
                    Kind::Points,
                    true,
                    "At least 2 points [[x_mm, y_mm], ...].",
                ),
            ],
            plan_track,
        ),
        tool(
            &s,
            "pcb_add_via",
            "Add a through via (F.Cu to B.Cu) in an existing net.",
            vec![
                p("net", Kind::Str, true, "Name of an existing net."),
                p("x_mm", Kind::Num, true, "X in mm."),
                p("y_mm", Kind::Num, true, "Y in mm."),
                p("diameter_mm", Kind::Num, true, "Pad diameter in mm."),
                p(
                    "drill_mm",
                    Kind::Num,
                    true,
                    "Drill diameter in mm, smaller than diameter_mm.",
                ),
            ],
            plan_via,
        ),
        tool(
            &s,
            "pcb_delete_items",
            "Delete board items by UUID (footprints, tracks, vias, shapes, texts, zones, \
             dimensions, groups). Locked items are refused.",
            vec![p("uuids", Kind::StrList, true, "UUIDs of the items.")],
            plan_delete,
        ),
        tool(
            &s,
            "pcb_set_field",
            "Set a field of a footprint: Reference, Value, Datasheet, Description or a user \
             field (created hidden when missing). The answer has the value before and after.",
            vec![
                p("uuid", Kind::Str, true, "UUID of the footprint."),
                p("name", Kind::Str, true, "Field name."),
                p("value", Kind::Str, true, "New text."),
            ],
            plan_field,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn args(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn coordinates_end_at_2000_mm() {
        for v in [2000.0, -2000.0] {
            assert_eq!(coord(&args(json!({"x": v})), "x"), Ok(v));
        }
        for v in [2000.001, -2000.001] {
            assert_eq!(
                coord(&args(json!({"x": v})), "x").unwrap_err().message,
                "argument 'x' is out of range (-2000 to 2000 mm)",
                "{v}"
            );
        }
    }

    #[test]
    fn a_size_is_above_0_and_at_most_2000_mm() {
        assert_eq!(positive(&args(json!({"w": 2000})), "w"), Ok(2000.0));
        for bad in [json!({"w": 0}), json!({"w": 2000.001}), json!({})] {
            assert_eq!(
                positive(&args(bad.clone()), "w").unwrap_err().message,
                "argument 'w' must be greater than 0 and at most 2000 mm",
                "{bad}"
            );
        }
    }

    #[test]
    fn only_copper_layers_are_taken() {
        // KiCad BoardLayer: F.Cu = 3, B.Cu = 34.
        let none = Map::new();
        assert_eq!(
            layer_arg(&none, "layer", "F.Cu"),
            Ok(("F.Cu".to_owned(), 3))
        );
        let b = args(json!({"layer": "B.Cu"}));
        assert_eq!(layer_arg(&b, "layer", "F.Cu"), Ok(("B.Cu".to_owned(), 34)));
        for bad in ["In31.Cu", "F.SilkS", ""] {
            let e = layer_arg(&args(json!({"layer": bad})), "layer", "F.Cu").unwrap_err();
            assert_eq!(
                e.message,
                "argument 'layer' must be a copper layer (F.Cu, In1.Cu to In30.Cu, B.Cu)",
                "{bad}"
            );
        }
    }

    #[test]
    fn the_position_of_a_new_via_and_track_reads_back() {
        let via = via_item("v", (1.5, -2.0), 0.6, 0.3, "GND");
        assert_eq!(where_is(&via), json!({"x_mm": 1.5, "y_mm": -2.0}));
        let track = track_item("t", (0.0, 1.0), (2.5, 3.0), 0.2, 3, "GND");
        assert_eq!(
            where_is(&track),
            json!({"x_mm": 0.0, "y_mm": 1.0, "end_x_mm": 2.5, "end_y_mm": 3.0})
        );
        let other = Item {
            type_name: "kiapi.board.types.Zone".to_owned(),
            ..track
        };
        assert_eq!(where_is(&other), Value::Null);
    }
}
