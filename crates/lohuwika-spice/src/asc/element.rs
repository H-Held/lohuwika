// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Netlist line of a component.

use super::symbol::Part;
use super::{value, Netlist};
use crate::expr::parse_spice_number;

/// Data of the real component that LTspice shows but does not simulate.
const DESCRIPTION: [&str; 8] = ["v", "irms", "ipk", "mfg", "pn", "type", "tol", "pwr"];

pub(super) fn write(part: &Part, nets: &[String], out: &mut Netlist) {
    let name = &part.name;
    let kind = name.chars().next().unwrap_or(' ').to_ascii_lowercase();
    let mut nets = nets.to_vec();
    // Two letters: a three pin symbol of a device with four nodes. LTspice joins bulk and source.
    if part.get("prefix").len() > 1 && kind == 'm' && nets.len() == 3 {
        nets.push(nets[2].clone());
    }
    let model = part.get("spicemodel");
    let is_file = |s: &str| {
        let end = s.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
        end.is_some_and(|e| ["lib", "sub", "mod", "cir", "inc", "txt"].contains(&e.as_str()))
    };
    let mut words = Vec::new();
    if is_file(model) {
        out.include(model);
    } else {
        words.push(model);
    }
    let file = part.get("modelfile");
    if !file.is_empty() {
        out.include(file);
    }
    words.extend(["value", "value2", "spiceline", "spiceline2"].map(|k| part.get(k)));
    words.retain(|w| !w.is_empty());
    let mut text = words.join(" ");
    if "rclvibeg".contains(kind) {
        text = value::numbers(&text);
    }
    if "vi".contains(kind) {
        text = value::source(name, &text, &mut out.warnings);
    }
    if "rclvi".contains(kind) {
        text = series_and_parallel(name, kind, &mut nets, &text, out);
        if text.eq_ignore_ascii_case(&kind.to_string()) {
            out.warnings.push(format!("{name} has no value"));
        }
    }
    let line = format!("{name} {} {text}", nets.join(" "));
    out.elements.push(line.trim_end().to_owned());
}

/// Take `Rser`, `Lser`, `Rpar` and `Cpar` out of `text` as own elements and drop the
/// description; the first net of the component moves behind the series elements.
fn series_and_parallel(
    name: &str,
    kind: char,
    nets: &mut [String],
    text: &str,
    out: &mut Netlist,
) -> String {
    let (mut kept, pairs) = value::pairs(text);
    let (a, b) = (nets[0].clone(), nets.get(1).cloned().unwrap_or_default());
    for (key, v) in pairs {
        let k = key.to_ascii_lowercase();
        let parasitic = match k.as_str() {
            "rser" => "clv".contains(kind),
            "lser" => kind == 'c',
            "rpar" => "cl".contains(kind),
            "cpar" => "clv".contains(kind),
            _ => false,
        };
        if parasitic {
            if parse_spice_number(&v) == Some(0.0) {
                continue;
            }
            let element = format!("{key}_{name}");
            if k.ends_with("ser") {
                let inner = format!("{name}_{k}");
                out.elements
                    .push(format!("{element} {} {inner} {v}", nets[0]));
                nets[0] = inner;
            } else {
                out.elements.push(format!("{element} {a} {b} {v}"));
            }
        } else if !("rcl".contains(kind) && DESCRIPTION.contains(&k.as_str())) {
            kept = format!("{kept} {key}={v}").trim().to_owned();
        }
    }
    kept
}
