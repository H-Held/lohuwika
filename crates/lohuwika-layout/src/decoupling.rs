// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `decoupling` (LoHuWiKa#034): distance of a decoupling capacitor to the supply pin of its IC
//! and the loop capacitor, supply pin, ground pin, capacitor, rated `good`, `ok` or `bad`.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::board::{Board, Footprint, Pad};
use crate::config::{Decoupling, DecouplingRules, DEFAULT_WIDTH_MM};
use crate::copper::Graph;
use crate::geom;
use crate::info::natural_cmp;
use crate::json::J;
use crate::loops::{self, address, Place};
use crate::{Direction, LayoutError, ToolOutput};

/// Entries in `worst`.
const WORST: usize = 5;

/// The entries of `--assign C5:U3,C6:U3`, each once.
pub fn assigned(list: &str) -> Result<Vec<Decoupling>, LayoutError> {
    let mut out: Vec<Decoupling> = Vec::new();
    for v in list.split(',').map(str::trim) {
        let parts = v.split_once(':').map(|(c, i)| (c.trim(), i.trim()));
        let valid =
            |(c, i): &(&str, &str)| !c.is_empty() && !i.is_empty() && !i.contains(':') && c != i;
        let (cap, ic) = parts.filter(valid).ok_or_else(|| {
            let what = format!("bad --assign value '{v}'; use CAP:IC");
            LayoutError::input("E0721", what)
        })?;
        let d = Decoupling::new(cap, ic);
        if !out.contains(&d) {
            out.push(d);
        }
    }
    Ok(out)
}

/// Smaller is better for distance and loop, and fewer capacitors rated `bad`.
pub fn direction(key: &str) -> Direction {
    match key {
        "distance_mm" | "bad" | "deviation_mm" | "deviation_deg" => Direction::Lower,
        "good" => Direction::Higher,
        other => loops::direction(other),
    }
}

/// Whether the name of a net says ground: `GND`, `AGND`, `/PGND`, `VSS`, `VSSA`, `0`.
pub(crate) fn is_ground(net: &str) -> bool {
    let name = net.rsplit('/').next().unwrap_or(net).to_ascii_uppercase();
    name.contains("GND") || name.contains("VSS") || name == "0"
}

/// Pad of `ic` on the net of `pad` with the shortest distance; `pin`: only pads with this address.
pub(crate) fn nearest<'a>(ic: &'a Footprint, pad: &Pad, pin: Option<&str>) -> Option<Place<'a>> {
    let fits = |p: &&Pad| {
        p.is_copper() && p.net == pad.net && pin.map_or(true, |pin| address((ic, p)) == pin)
    };
    let mut best: Option<(&Pad, f64)> = None;
    for p in ic.pads.iter().filter(fits) {
        let d = geom::dist(p.pos, pad.pos);
        let nearer = |(b, old): (&Pad, f64)| {
            d.total_cmp(&old).then(natural_cmp(&p.number, &b.number)) == Ordering::Less
        };
        if best.map_or(true, nearer) {
            best = Some((p, d));
        }
    }
    best.map(|(p, _)| (ic, p))
}

/// Which of the two pads is on the supply net: as the pins of the entry say, else the pad whose
/// net is no ground by its name, else the one whose net has fewer pads on the board.
fn power_pad(board: &Board, d: &Decoupling, pads: [&Pad; 2]) -> usize {
    let of = |pin: &Option<String>| {
        let net = &board.pad(pin.as_deref()?)?.1.net;
        pads.iter().position(|p| net.is_some() && p.net == *net)
    };
    if let Some(k) = of(&d.power_pin).or_else(|| of(&d.gnd_pin).map(|k| 1 - k)) {
        return k;
    }
    let ground = pads.map(|p| p.net.as_deref().is_some_and(is_ground));
    if ground[0] != ground[1] {
        return usize::from(ground[0]);
    }
    let by_net = board.pads_by_net();
    let count = pads.map(|p| {
        p.net
            .as_deref()
            .map_or(0, |n| by_net.get(n).map_or(0, Vec::len))
    });
    usize::from(count[0] > count[1])
}

/// The loop of an entry: capacitor pad and IC pin of the supply, then of the ground.
/// `Err`: why there is none.
fn pads_of_loop<'a>(
    board: &'a Board,
    d: &Decoupling,
    (cap, pads): (&'a Footprint, [&'a Pad; 2]),
    ic: &'a Footprint,
) -> Result<[Place<'a>; 4], String> {
    let shared = |p: &Pad| p.net.is_some() && nearest(ic, p, None).is_some();
    if !pads.iter().any(|p| shared(p)) {
        return Err(format!("{} shares no net with {}", cap.reference, d.ic));
    }
    if pads[0].net == pads[1].net {
        let net = pads[0].net.as_deref().unwrap_or_default();
        return Err(format!("{} has both pads on net '{net}'", cap.reference));
    }
    let power = power_pad(board, d, pads);
    let pin = |pad: &'a Pad, wanted: &Option<String>| {
        let own = address((cap, pad));
        if !shared(pad) {
            return Err(format!("{} has no pin on the net of {own}", d.ic));
        }
        let wanted = wanted.as_deref();
        nearest(ic, pad, wanted).ok_or_else(|| {
            let wanted = wanted.unwrap_or_default();
            format!("pin {wanted} is not on the net of {own}")
        })
    };
    let (p, g) = (pads[power], pads[1 - power]);
    Ok([
        (cap, p),
        pin(p, &d.power_pin)?,
        pin(g, &d.gnd_pin)?,
        (cap, g),
    ])
}

/// The two copper pads of `part` (E0720).
pub(crate) fn two_pads(part: &Footprint) -> Result<[&Pad; 2], LayoutError> {
    let pads: Vec<&Pad> = part.pads.iter().filter(|p| p.is_copper()).collect();
    <[&Pad; 2]>::try_from(pads).map_err(|_| {
        let what = format!("'{}' is not a two-pad part", part.reference);
        LayoutError::input("E0720", what)
    })
}

/// The capacitor of an entry; of a shared list the nearest one to the pin, the first one when none
/// is on its net. `None`: it is not on the board.
pub(crate) fn chosen<'a>(board: &'a Board, d: &Decoupling) -> Option<&'a Footprint> {
    let mut best: Option<(&Footprint, f64)> = None;
    if let Some((_, pin)) = d.power_pin.as_deref().and_then(|p| board.pad(p)) {
        for cap in d.shared.iter().filter_map(|c| board.footprint(c)) {
            let on = |p: &&Pad| p.is_copper() && p.net.is_some() && p.net == pin.net;
            for pad in cap.pads.iter().filter(on) {
                let mm = geom::dist(pad.pos, pin.pos);
                if best.map_or(true, |(_, old)| mm < old) {
                    best = Some((cap, mm));
                }
            }
        }
    }
    best.map(|(cap, _)| cap).or_else(|| board.footprint(&d.cap))
}

/// A value as it is written in the answer, so that both agree at a limit.
pub(crate) fn written(v: f64) -> f64 {
    J::Num(v).as_written().as_f64().unwrap_or(v)
}

/// A closed loop through pads.
pub(crate) struct Measured<'a> {
    pub way: Vec<(String, Place<'a>)>,
    /// Along the copper, without a complete way through the pad centres.
    pub area: f64,
    /// `placement`, `routed`, `open` and `rated_by` for the answer.
    pub values: BTreeMap<String, J>,
}

/// Measure the loop through `places`. `nets`: graphs of the nets seen so far.
pub(crate) fn measure<'a>(
    board: &'a Board,
    places: &[Place<'a>],
    nets: &mut BTreeMap<&'a str, Graph<'a>>,
) -> Measured<'a> {
    let way: Vec<_> = places.iter().map(|p| (address(*p), *p)).collect();
    let values = |way: &loops::Way, key: &str| loops::values(way, key, DEFAULT_WIDTH_MM, None);
    let (mut area, _, placement) = values(&loops::placement(&way), "perimeter_mm");
    let (routed, open, rated_by) = match loops::routed(board, &way, nets) {
        Ok(copper) => {
            let (routed, _, mut v) = values(&copper, "length_mm");
            v.insert("vias".to_owned(), J::count(copper.vias));
            area = routed;
            (J::Obj(v), J::Null, "routed")
        }
        Err((a, b)) => (J::Null, J::Str(format!("{a} to {b}")), "placement only"),
    };
    let values = [
        ("placement", J::Obj(placement)),
        ("routed", routed),
        ("open", open),
        ("rated_by", J::str(rated_by)),
    ];
    Measured {
        way,
        area,
        values: values.map(|(k, v)| (k.to_owned(), v)).into(),
    }
}

/// Values and rating of one entry.
struct Rated {
    name: String,
    rating: &'static str,
    /// 0 `good`, 1 `ok`, 2 `bad`.
    level: usize,
    /// Distance and area against the limits of `ok`, the larger one; for the order.
    size: f64,
    distance: Option<f64>,
    area: Option<f64>,
    json: J,
}

/// Rate the capacitors `list`.
pub fn run(
    board: &Board,
    list: &[&Decoupling],
    rules: &DecouplingRules,
) -> Result<ToolOutput, LayoutError> {
    let mut nets: BTreeMap<&str, Graph<'_>> = BTreeMap::new();
    let mut all = Vec::new();
    let (mut findings, mut warnings) = (Vec::new(), Vec::new());
    if list.is_empty() {
        warnings.push("no decoupling entries in config; use --assign <CAP:IC,...>".to_owned());
    }
    for d in list {
        // Checked by `Config::check_names`.
        for other in d.shared.iter().filter_map(|c| board.footprint(c)) {
            two_pads(other)?;
        }
        let Some((cap, ic)) = chosen(board, d).zip(board.footprint(&d.ic)) else {
            continue;
        };
        let pads = two_pads(cap)?;
        let mut row = BTreeMap::from([
            ("name".to_owned(), J::str(&d.name)),
            ("cap".to_owned(), J::str(&cap.reference)),
            ("ic".to_owned(), J::str(&d.ic)),
        ]);
        for key in [
            "power_pin",
            "gnd_pin",
            "distance_mm",
            "placement",
            "routed",
            "open",
            "rated_by",
        ] {
            row.insert(key.to_owned(), J::Null);
        }
        let (mut level, mut size) = (2, f64::INFINITY);
        let (mut distance, mut decisive) = (None, None);
        match pads_of_loop(board, d, (cap, pads), ic) {
            Err(message) => findings.push(J::finding("decoupling_net", &d.name, message)),
            Ok(places) => {
                let mm = written(geom::dist(places[0].1.pos, places[1].1.pos));
                let m = measure(board, &places, &mut nets);
                if loops::both_sides(&m.way) {
                    warnings.push(format!(
                        "'{}' uses both sides; distance and area are the projection",
                        d.name
                    ));
                }
                let area = written(m.area);
                level = if mm <= rules.good_distance_mm && area <= rules.good_area_mm2 {
                    0
                } else if mm <= rules.ok_distance_mm && area <= rules.ok_area_mm2 {
                    1
                } else {
                    2
                };
                size = (mm / rules.ok_distance_mm).max(area / rules.ok_area_mm2);
                (distance, decisive) = (Some(mm), Some(area));
                row.insert("power_pin".to_owned(), J::str(&m.way[1].0));
                row.insert("gnd_pin".to_owned(), J::str(&m.way[2].0));
                row.insert("distance_mm".to_owned(), J::Num(mm));
                row.extend(m.values);
            }
        }
        let rating = ["good", "ok", "bad"][level];
        row.insert("rating".to_owned(), J::str(rating));
        all.push(Rated {
            name: d.name.clone(),
            rating,
            level,
            size,
            distance,
            area: decisive,
            json: J::Obj(row),
        });
    }
    all.sort_by(|a, b| {
        let order = b.level.cmp(&a.level).then(b.size.total_cmp(&a.size));
        order.then_with(|| natural_cmp(&a.name, &b.name))
    });
    let count = |level| J::count(all.iter().filter(|r| r.level == level).count());
    let summary = J::obj([("good", count(0)), ("ok", count(1)), ("bad", count(2))]);
    let worst = all.iter().take(WORST).map(|r| {
        J::obj([
            ("name", J::str(&r.name)),
            ("rating", J::str(r.rating)),
            ("distance_mm", J::opt_num(r.distance)),
            ("area_mm2", J::opt_num(r.area)),
        ])
    });
    let custom = *rules != DecouplingRules::default();
    let limits = J::obj([
        ("good_distance_mm", J::Num(rules.good_distance_mm)),
        ("good_area_mm2", J::Num(rules.good_area_mm2)),
        ("ok_distance_mm", J::Num(rules.ok_distance_mm)),
        ("ok_area_mm2", J::Num(rules.ok_area_mm2)),
    ]);
    let results = J::obj([
        ("summary", summary),
        ("worst", J::Arr(worst.collect())),
        ("rules", J::str(if custom { "custom" } else { "default" })),
        ("limits", limits),
        ("caps", J::Arr(all.into_iter().map(|r| r.json).collect())),
    ]);
    Ok(ToolOutput {
        results,
        findings,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_by_its_name() {
        for net in ["GND", "/power/GND", "AGND", "GNDA", "vssa", "0"] {
            assert!(is_ground(net), "{net}");
        }
        for net in ["VCC", "/GND/VCC", "+3V3", "10", ""] {
            assert!(!is_ground(net), "{net}");
        }
    }

    #[test]
    fn an_assignment_is_trimmed_and_a_repeated_one_counts_once() {
        let got = assigned(" C1 : U1 ,C2:U1,C1:U1").expect("valid");
        let names: Vec<&str> = got.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["C1:U1", "C2:U1"]);
    }

    #[test]
    fn an_assignment_without_two_different_parts_is_refused() {
        for (list, bad) in [
            ("C1", "C1"),
            ("C1:", "C1:"),
            (":U1", ":U1"),
            ("C1:U1:2", "C1:U1:2"),
            ("U1:U1", "U1:U1"),
            ("C1:U1,", ""),
        ] {
            let e = assigned(list).expect_err("refused");
            let want = format!("bad --assign value '{bad}'; use CAP:IC");
            assert_eq!((e.code, e.message), ("E0721", want), "{list}");
        }
    }
}
