// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[hot_loop]]` of the tool `decoupling` (LoHuWiKa#101): input and output loop of a DC-DC
//! converter (buck) with its switches in the IC, measured as in `loops` and rated by their area.

use std::collections::BTreeMap;

use crate::board::{Board, Footprint, Pad};
use crate::config::{HotLoop, HotLoopRules};
use crate::copper::Graph;
use crate::decoupling::{is_ground, measure, nearest, two_pads, written};
use crate::info::natural_cmp;
use crate::json::J;
use crate::loops::{both_sides, Place};
use crate::{LayoutError, ToolOutput};

/// Whether both pads are on one net.
fn joined(a: &Pad, b: &Pad) -> bool {
    a.net.is_some() && a.net == b.net
}

/// The two pads of a part, the first one is the one that `first` accepts.
fn sorted(pads: [&Pad; 2], first: impl Fn(&Pad) -> bool) -> Option<[&Pad; 2]> {
    let k = pads.iter().position(|p| first(p))?;
    Some([pads[k], pads[1 - k]])
}

/// Supply and ground pad of a capacitor between the pads `supply` and `ground`. A net that does not
/// fit still gives an order, so that the loop can be measured.
fn cap_pads<'a>(pads: [&'a Pad; 2], supply: &Pad, ground: &Pad) -> [&'a Pad; 2] {
    let by_supply = || sorted(pads, |p| joined(p, supply));
    let by_ground = || sorted(pads, |p| joined(p, ground)).map(|[g, s]| [s, g]);
    let by_name = || {
        let named = |p: &Pad| p.net.as_deref().is_some_and(is_ground);
        sorted(pads, named).map(|[g, s]| [s, g])
    };
    by_supply()
        .or_else(by_ground)
        .or_else(by_name)
        .unwrap_or(pads)
}

/// One loop with its values.
struct Rated {
    level: usize,
    area: f64,
    name: String,
    json: J,
}

struct Tool<'a, 'r> {
    board: &'a Board,
    rules: &'r HotLoopRules,
    nets: BTreeMap<&'a str, Graph<'a>>,
    all: Vec<Rated>,
    out: &'r mut ToolOutput,
}

impl<'a> Tool<'a, '_> {
    fn mismatch(&mut self, item: &str, message: String) {
        self.out
            .findings
            .push(J::finding("hot_loop_net_mismatch", item, message));
    }

    /// Measure and rate the loop `kind` of `l` over `places`.
    fn add(&mut self, l: &HotLoop, kind: &str, places: &[Place<'a>]) {
        let name = format!("{}:{kind}", l.name);
        let m = measure(self.board, places, &mut self.nets);
        if both_sides(&m.way) {
            let text = format!("'{name}' uses both sides; area is the projection");
            self.out.warnings.push(text);
        }
        let area = written(m.area);
        let limits = [self.rules.good_area_mm2, self.rules.ok_area_mm2];
        let level = limits.iter().take_while(|limit| area > **limit).count();
        let mut row = m.values;
        let pads = m.way.iter().map(|(pad, _)| J::str(pad)).collect();
        for (key, value) in [
            ("name", J::str(&name)),
            ("loop", J::str(kind)),
            ("ic", J::str(&l.ic)),
            ("pads", J::Arr(pads)),
            ("rating", J::str(["good", "ok", "bad"][level])),
        ] {
            row.insert(key.to_owned(), value);
        }
        self.all.push(Rated {
            level,
            area,
            name,
            json: J::Obj(row),
        });
    }

    fn entry(&mut self, l: &HotLoop) -> Result<(), LayoutError> {
        let board = self.board;
        // All names are checked by `Config::check_names`.
        let (Some(input), Some(vin), Some(gnd)) = (
            board.footprint(&l.input_cap),
            board.pad(&l.vin_pin),
            board.pad(&l.gnd_pin),
        ) else {
            return Ok(());
        };
        let ic = vin.0;
        // Several pads of the IC may have the number of a pin: the nearest to `pad`.
        let pin =
            |name: &str, pad: &Pad, first: Place<'a>| nearest(ic, pad, Some(name)).unwrap_or(first);
        let [plus, minus] = cap_pads(two_pads(input)?, vin.1, gnd.1);
        if !joined(plus, vin.1) {
            let text = format!("vin_pin {} is not on a net of {}", l.vin_pin, l.input_cap);
            self.mismatch(&l.name, text);
        }
        if !joined(minus, gnd.1) {
            let text = format!("gnd_pin {} is not on a net of {}", l.gnd_pin, l.input_cap);
            self.mismatch(&l.name, text);
        }
        let places = [
            (input, plus),
            pin(&l.vin_pin, plus, vin),
            pin(&l.gnd_pin, minus, gnd),
            (input, minus),
        ];
        self.add(l, "input", &places);

        let part = |r: &Option<String>| -> Result<Option<(&'a Footprint, [&'a Pad; 2])>, _> {
            let part = r.as_deref().and_then(|r| board.footprint(r));
            part.map(|f| Ok((f, two_pads(f)?))).transpose()
        };
        let switch = l
            .switch_pin
            .as_deref()
            .and_then(|p| Some((p, board.pad(p)?)));
        let (inductor, output) = (part(&l.inductor)?, part(&l.output_cap)?);
        let coil = switch.zip(inductor).map(|((name, sw), (coil, pads))| {
            let found = sorted(pads, |p| joined(p, sw.1));
            // Without the switch net, the pad on a net of the output capacitor is the output.
            let by_output = || {
                let (_, caps) = output?;
                sorted(pads, |p| caps.iter().any(|c| joined(c, p))).map(|[o, i]| [i, o])
            };
            let sides = found.or_else(by_output).unwrap_or(pads);
            (name, sw, coil, sides, found.is_some())
        });
        if let Some((name, _, coil, _, false)) = coil {
            let text = format!("switch_pin {name} is not on a net of {}", coil.reference);
            self.mismatch(&l.name, text);
        }
        let Some(((name, sw, coil, [from, to], _), (cap, pads))) = coil.zip(output) else {
            if switch.is_some() || inductor.is_some() || output.is_some() {
                let what = "has no output loop; it needs switch_pin, inductor and output_cap";
                self.out.warnings.push(format!("'{}' {what}", l.name));
            }
            return Ok(());
        };
        let [plus, minus] = cap_pads(pads, to, gnd.1);
        if !joined(plus, to) {
            let text = format!(
                "{} is not on the output net of {}",
                cap.reference, coil.reference
            );
            self.mismatch(&l.name, text);
        }
        if !joined(minus, gnd.1) {
            let text = format!("gnd_pin {} is not on a net of {}", l.gnd_pin, cap.reference);
            self.mismatch(&l.name, text);
        }
        let places = [
            pin(name, from, sw),
            (coil, from),
            (coil, to),
            (cap, plus),
            (cap, minus),
            pin(&l.gnd_pin, minus, gnd),
        ];
        self.add(l, "output", &places);
        Ok(())
    }
}

/// Measure the loops of `list` and add them to the answer `out` of the tool.
pub(crate) fn add(
    board: &Board,
    list: &[&HotLoop],
    rules: &HotLoopRules,
    out: &mut ToolOutput,
) -> Result<(), LayoutError> {
    let mut tool = Tool {
        board,
        rules,
        nets: BTreeMap::new(),
        all: Vec::new(),
        out,
    };
    for l in list {
        tool.entry(l)?;
    }
    let mut all = tool.all;
    // Worst first.
    all.sort_by(|a, b| {
        let order = b.level.cmp(&a.level).then(b.area.total_cmp(&a.area));
        order.then_with(|| natural_cmp(&a.name, &b.name))
    });
    let custom = *rules != HotLoopRules::default();
    let limits = J::obj([
        ("good_area_mm2", J::Num(rules.good_area_mm2)),
        ("ok_area_mm2", J::Num(rules.ok_area_mm2)),
    ]);
    if let J::Obj(results) = &mut out.results {
        let rows = all.into_iter().map(|r| r.json).collect();
        results.insert("hot_loops".to_owned(), J::Arr(rows));
        results.insert("hot_loop_limits".to_owned(), limits);
        let name = if custom { "custom" } else { "default" };
        results.insert("hot_loop_rules".to_owned(), J::str(name));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(net: &str) -> Pad {
        Pad {
            number: String::new(),
            net: (!net.is_empty()).then(|| net.to_owned()),
            kind: "smd".to_owned(),
            shape: "rect".to_owned(),
            size: (1.0, 1.0),
            pos: (0.0, 0.0),
            rotation: 0.0,
            layers: Vec::new(),
            drill: None,
        }
    }

    /// Nets of the capacitor pads after sorting, supply side first.
    fn sides(pads: [&str; 2], supply: &str, ground: &str) -> [String; 2] {
        let (a, b) = (pad(pads[0]), pad(pads[1]));
        cap_pads([&a, &b], &pad(supply), &pad(ground)).map(|p| p.net.clone().unwrap_or_default())
    }

    #[test]
    fn the_capacitor_pad_on_the_supply_net_comes_first() {
        assert_eq!(sides(["GND", "VIN"], "VIN", "GND"), ["VIN", "GND"]);
        // Without the supply net the ground pin decides, else the name of the net.
        assert_eq!(sides(["G2", "X"], "VIN", "G2"), ["X", "G2"]);
        assert_eq!(sides(["GND", "X"], "VIN", "OTHER"), ["X", "GND"]);
    }

    #[test]
    fn without_a_hint_the_order_of_the_pads_stays_and_no_net_joins_nothing() {
        assert_eq!(sides(["A", "B"], "VIN", "C"), ["A", "B"]);
        assert!(!joined(&pad(""), &pad("")));
        assert!(joined(&pad("A"), &pad("A")));
    }
}
