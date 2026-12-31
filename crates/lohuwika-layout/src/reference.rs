// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `--reference` of the tool `decoupling` (LoHuWiKa#101): the capacitors against the reference
//! layout in the library part of their IC, and the hint that there is one.

use lohuwika_libformat::part::{ReferenceLayout, ReferenceRole};

use crate::board::{Board, Footprint, Side};
use crate::config::{Config, Decoupling};
use crate::decoupling::{chosen, written};
use crate::geom::{self, Pt};
use crate::info::natural_cmp;
use crate::json::{fmt4, J};
use crate::{LayoutError, ToolOutput};

/// Position and rotation of a capacitor of the reference layout on the board. The offset is as in
/// the footprint on the front; KiCad mirrors y of a footprint on the back, and angles there run
/// the other way round.
fn target(ic: &Footprint, r: &ReferenceRole) -> Target {
    let (x, y) = r.offset_mm;
    let sign = match ic.side {
        Side::Front => 1.0,
        Side::Back => -1.0,
    };
    let turn = |deg: f64| (ic.rotation + sign * deg).rem_euclid(360.0);
    let place = geom::to_board((x, sign * y), ic.pos, ic.rotation);
    (place, r.rotation_deg.map(turn))
}

/// Smallest angle between two directions, 0 to 180 degrees.
pub(crate) fn angle(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Whether an entry without a role fits: its supply pin, or without one a net of the capacitor.
fn fits(board: &Board, d: &Decoupling, cap: &Footprint, r: &ReferenceRole) -> bool {
    let address = format!("{}.{}", d.ic, r.pin);
    if let Some(pin) = &d.power_pin {
        return *pin == address;
    }
    let net = board.pad(&address).and_then(|(_, p)| p.net.as_ref());
    net.is_some() && cap.pads.iter().any(|p| p.net.as_ref() == net)
}

/// The capacitor of every role of `layout`. `Err`: why there is none.
fn assign<'a>(
    board: &'a Board,
    ic: &str,
    layout: &ReferenceLayout,
    entries: &[&Decoupling],
) -> Vec<Result<&'a Footprint, String>> {
    let named = |role: &str| entries.iter().find(|d| d.role.as_deref() == Some(role));
    // Which capacitor without a role fits which free role, each pair once.
    let mut pairs: Vec<(&str, &str)> = Vec::new();
    for d in entries.iter().filter(|d| d.role.is_none()) {
        let Some(cap) = chosen(board, d) else {
            continue;
        };
        for r in layout.roles.iter().filter(|r| named(&r.role).is_none()) {
            let pair = (cap.reference.as_str(), r.role.as_str());
            if fits(board, d, cap, r) && !pairs.contains(&pair) {
                pairs.push(pair);
            }
        }
    }
    let one = |r: &ReferenceRole| {
        if let Some(cap) = named(&r.role).and_then(|d| chosen(board, d)) {
            return Ok(cap);
        }
        let caps: Vec<&str> = pairs
            .iter()
            .filter(|p| p.1 == r.role)
            .map(|p| p.0)
            .collect();
        let roles = |cap: &str| pairs.iter().filter(|p| p.0 == cap).count();
        let found = match caps[..] {
            [] => "has no capacitor in the config",
            [cap] if roles(cap) == 1 => return board.footprint(cap).ok_or_else(String::new),
            _ => "fits several entries; set role or power_pin in [[decoupling]]",
        };
        Err(format!("{ic}: role '{}' at pin {} {found}", r.role, r.pin))
    };
    layout.roles.iter().map(one).collect()
}

/// Position and rotation of the reference layout.
type Target = (Pt, Option<f64>);

/// Name `<IC>:<role>`, IC, capacitor and target of every role that has a capacitor in `list`.
pub(crate) fn targets<'a>(
    board: &'a Board,
    cfg: &Config,
    list: &[&Decoupling],
) -> Result<Vec<(String, &'a Footprint, &'a Footprint, Target)>, LayoutError> {
    let mut found = Vec::new();
    for part in &cfg.ics {
        let name = &part.reference;
        let layout = cfg.part_file(&part.part, name, "E1321")?.reference_layout;
        let Some((ic, layout)) = board.footprint(name).zip(layout) else {
            continue;
        };
        let entries: Vec<&Decoupling> = cfg.decoupling.iter().filter(|d| d.ic == *name).collect();
        let caps = assign(board, name, &layout, &entries);
        for (r, cap) in layout.roles.iter().zip(caps) {
            let Ok(cap) = cap else { continue };
            if in_run(board, list, name, cap) {
                found.push((format!("{name}:{}", r.role), ic, cap, target(ic, r)));
            }
        }
    }
    Ok(found)
}

/// Whether `cap` at the IC `ic` is one of the entries `list` of the run.
fn in_run(board: &Board, list: &[&Decoupling], ic: &str, cap: &Footprint) -> bool {
    let same = |c: &Footprint| std::ptr::eq(c, cap);
    let mut list = list.iter();
    list.any(|d| d.ic == ic && chosen(board, d).is_some_and(same))
}

/// One role on the board; second: distance as a part of its limit, for the order.
fn compare(
    ic: &Footprint,
    cap: &Footprint,
    r: &ReferenceRole,
    findings: &mut Vec<J>,
) -> (f64, String, J) {
    let name = format!("{}:{}", ic.reference, r.role);
    let ((x, y), rotation) = target(ic, r);
    let mm = written(geom::dist(cap.pos, (x, y)));
    let same_side = cap.side == ic.side;
    // On the other side an angle has no meaning.
    let deg = rotation
        .filter(|_| same_side)
        .map(|a| angle(cap.rotation, a));
    let what = format!("{}: {} (role '{}')", ic.reference, cap.reference, r.role);
    let mut finding = |message: String| {
        findings.push(J::finding("reference_deviation", &name, message));
    };
    if mm > r.max_distance_mm {
        finding(format!(
            "{what} is {} mm from its reference position, limit {} mm",
            fmt4(mm),
            fmt4(r.max_distance_mm)
        ));
    }
    if !same_side {
        finding(format!(
            "{what} is on the other side of the board than the IC"
        ));
    }
    let row = J::obj([
        ("name", J::str(&name)),
        ("ic", J::str(&ic.reference)),
        ("role", J::str(&r.role)),
        ("pin", J::Str(format!("{}.{}", ic.reference, r.pin))),
        ("cap", J::str(&cap.reference)),
        ("x_mm", J::Num(x)),
        ("y_mm", J::Num(y)),
        ("rotation_deg", J::opt_num(rotation)),
        ("deviation_mm", J::Num(mm)),
        ("deviation_deg", J::opt_num(deg)),
        ("max_distance_mm", J::Num(r.max_distance_mm)),
        ("same_side", J::Bool(same_side)),
    ]);
    (mm / r.max_distance_mm, name, row)
}

/// Add the hints, or with `wanted` (`--reference`) the comparison, to the answer `out` of the tool.
/// `list`: the entries of the run; `group`: they are only those of a group.
pub(crate) fn add(
    board: &Board,
    cfg: &Config,
    (list, group): (&[&Decoupling], bool),
    wanted: bool,
    out: &mut ToolOutput,
) -> Result<(), LayoutError> {
    let mut rows = Vec::new();
    for part in &cfg.ics {
        let name = &part.reference;
        if group && !list.iter().any(|d| d.ic == *name) {
            continue;
        }
        // Checked by `Config::check_names`.
        let Some(ic) = board.footprint(name) else {
            continue;
        };
        let Some(layout) = cfg
            .part_file(&part.part, &part.reference, "E1321")?
            .reference_layout
        else {
            if wanted {
                let text = format!("{name}: '{}' has no [reference_layout]", part.part);
                out.warnings.push(text);
            }
            continue;
        };
        if !wanted {
            let text = format!(
                "{name}: manufacturer reference layout available ({}, {}, {}); compare with \
                 --reference",
                layout.title, layout.revision, layout.section
            );
            out.findings
                .push(J::finding("hint_reference_layout", name, text));
            continue;
        }
        // All entries of the IC, also with a group: else a role could look clear.
        let entries: Vec<&Decoupling> = cfg.decoupling.iter().filter(|d| d.ic == *name).collect();
        for d in &entries {
            let Some(role) = &d.role else { continue };
            if !layout.roles.iter().any(|r| r.role == *role) {
                let text = format!(
                    "{name}: role '{role}' of {} is not in the reference layout",
                    d.cap
                );
                out.findings.push(J::finding("reference_role", name, text));
            }
        }
        let caps = assign(board, name, &layout, &entries);
        for (r, cap) in layout.roles.iter().zip(caps) {
            match cap {
                Ok(cap) => {
                    if in_run(board, list, name, cap) {
                        rows.push(compare(ic, cap, r, &mut out.findings));
                    }
                }
                Err(text) if !group => {
                    out.findings.push(J::finding("reference_role", name, text));
                }
                Err(_) => {}
            }
        }
    }
    if !wanted {
        return Ok(());
    }
    if cfg.ics.is_empty() {
        let text = "--reference needs [[ic]] entries with ref and part in the config";
        out.warnings.push(text.to_owned());
    }
    // Worst first.
    rows.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| natural_cmp(&a.1, &b.1)));
    if let J::Obj(results) = &mut out.results {
        let rows = rows.into_iter().map(|r| r.2).collect();
        results.insert("reference".to_owned(), J::Arr(rows));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_are_the_smaller_way() {
        assert_eq!(angle(350.0, 10.0), 20.0);
        assert_eq!(angle(-90.0, 90.0), 180.0);
        assert_eq!(angle(0.0, 360.0), 0.0);
    }

    fn ic(side: Side, rotation: f64) -> Footprint {
        Footprint {
            reference: "U1".to_owned(),
            value: String::new(),
            lib_id: String::new(),
            pos: (10.0, 20.0),
            rotation,
            side,
            pads: Vec::new(),
            net_ties: Vec::new(),
        }
    }

    #[test]
    fn the_reference_place_of_an_ic_on_the_back_is_mirrored() {
        let role = ReferenceRole {
            role: "cin".to_owned(),
            pin: "1".to_owned(),
            offset_mm: (1.0, 2.0),
            rotation_deg: Some(30.0),
            max_distance_mm: 1.0,
        };
        assert_eq!(
            target(&ic(Side::Front, 0.0), &role),
            ((11.0, 22.0), Some(30.0))
        );
        assert_eq!(
            target(&ic(Side::Back, 0.0), &role),
            ((11.0, 18.0), Some(330.0))
        );
    }
}
