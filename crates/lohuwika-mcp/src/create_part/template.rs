// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Input skeletons of `create_part` per category (LoHuWiKa#114).

use serde_json::{json, Value};

/// Short name, category, pins (name, type), parameters (name, unit), model.
struct Template {
    name: &'static str,
    category: &'static str,
    pins: &'static [(&'static str, &'static str)],
    parameters: &'static [(&'static str, &'static str)],
    model: &'static str,
}

const TWO: &[(&str, &str)] = &[("p", "analog"), ("n", "analog")];
const DIODE: &[(&str, &str)] = &[("a", "analog"), ("k", "analog")];

const TEMPLATES: [Template; 11] = [
    Template {
        name: "resistor",
        category: "passive/resistor",
        pins: TWO,
        parameters: &[("resistance", "Ohm")],
        model: r#"{"kind": "primitive", "element": "R", "nodes": ["p", "n"], "params": {"r": "{resistance}"}}"#,
    },
    Template {
        name: "capacitor",
        category: "passive/capacitor",
        pins: TWO,
        parameters: &[("capacitance", "F")],
        model: r#"{"kind": "primitive", "element": "C", "nodes": ["p", "n"], "params": {"c": "{capacitance}"}}"#,
    },
    Template {
        name: "inductor",
        category: "passive/inductor",
        pins: TWO,
        parameters: &[("inductance", "H")],
        model: r#"{"kind": "primitive", "element": "L", "nodes": ["p", "n"], "params": {"l": "{inductance}"}}"#,
    },
    Template {
        name: "diode",
        category: "semiconductor/diode",
        pins: DIODE,
        parameters: &[("i_s", "A"), ("n_ideality", "1"), ("r_series", "Ohm")],
        model: r#"{"kind": "primitive", "element": "D", "nodes": ["a", "k"], "params": {"is": "{i_s}", "n": "{n_ideality}", "rs": "{r_series}"}}"#,
    },
    Template {
        name: "led",
        category: "led/single",
        pins: DIODE,
        parameters: &[("i_s", "A"), ("n_ideality", "1"), ("r_series", "Ohm")],
        model: r#"{"kind": "primitive", "element": "D", "nodes": ["a", "k"], "params": {"is": "{i_s}", "n": "{n_ideality}", "rs": "{r_series}"}}"#,
    },
    Template {
        name: "bjt",
        category: "semiconductor/bjt",
        pins: &[("c", "analog"), ("b", "analog"), ("e", "analog")],
        parameters: &[("i_s", "A"), ("beta", "1")],
        model: r#"{"kind": "primitive", "element": "Q", "polarity": "npn", "nodes": ["c", "b", "e"], "params": {"is": "{i_s}", "bf": "{beta}"}}"#,
    },
    Template {
        name: "mosfet",
        category: "semiconductor/mosfet",
        pins: &[("d", "analog"), ("g", "analog"), ("s", "analog")],
        parameters: &[("v_threshold", "V"), ("k_p", "A/V^2")],
        model: r#"{"kind": "primitive", "element": "M", "polarity": "nmos", "nodes": ["d", "g", "s"], "params": {"vto": "{v_threshold}", "kp": "{k_p}", "w": "1 m", "l": "1 m"}}"#,
    },
    Template {
        name: "opamp",
        category: "analog/opamp",
        pins: &[
            ("inp", "input"),
            ("inn", "input"),
            ("out", "output"),
            ("vpos", "power"),
            ("vneg", "power"),
        ],
        parameters: &[
            ("a_ol", "1"),
            ("gbw", "Hz"),
            ("r_out", "Ohm"),
            ("v_headroom", "V"),
            ("i_supply", "A"),
        ],
        model: r#"{"kind": "behavioral",
            "signals": [{"name": "v_target", "expr": "a_ol * V(inp, inn) + (V(vpos) + V(vneg)) / 2",
                "tau": "{a_ol / (2 * pi * gbw)}", "min": "{V(vneg) + v_headroom}", "max": "{V(vpos) - v_headroom}", "unit": "V"}],
            "outputs": [{"name": "out_stage", "source": "voltage", "nodes": ["out", "0"], "expr": "v_target", "r_out": "{r_out}"}],
            "elements": [{"name": "Bsupply", "type": "B", "source": "current", "nodes": ["vpos", "vneg"], "expr": "i_supply"}]}"#,
    },
    Template {
        name: "comparator",
        category: "analog/comparator",
        pins: &[
            ("inp", "input"),
            ("inn", "input"),
            ("out", "output"),
            ("vpos", "power"),
            ("gnd", "ground"),
        ],
        parameters: &[
            ("v_offset", "V"),
            ("t_response", "s"),
            ("r_on", "Ohm"),
            ("i_supply", "A"),
        ],
        model: r#"{"kind": "behavioral",
            "signals": [{"name": "pull_low", "expr": "V(inp, inn) > v_offset ? 0 : 1", "tau": "{t_response}"}],
            "outputs": [{"name": "out_switch", "source": "switch", "nodes": ["out", "gnd"], "expr": "pull_low > 0.5", "ron": "{r_on}", "roff": "1 GOhm"}],
            "elements": [{"name": "Bsupply", "type": "B", "source": "current", "nodes": ["vpos", "gnd"], "expr": "i_supply"}]}"#,
    },
    Template {
        name: "linear_regulator",
        category: "power/linear_regulator",
        pins: &[("vin", "power"), ("gnd", "ground"), ("vout", "output")],
        parameters: &[
            ("v_out", "V"),
            ("v_dropout", "V"),
            ("r_out", "Ohm"),
            ("i_q", "A"),
        ],
        model: r#"{"kind": "behavioral",
            "outputs": [{"name": "regulated", "source": "voltage", "nodes": ["vout", "gnd"], "expr": "max(0, min(v_out, V(vin, gnd) - v_dropout))", "r_out": "{r_out}"}],
            "elements": [{"name": "Bsupply", "type": "B", "source": "current", "nodes": ["vin", "gnd"], "expr": "i_q - I(regulated)"}]}"#,
    },
    Template {
        name: "switch",
        category: "switch/voltage_controlled",
        pins: &[
            ("p", "analog"),
            ("n", "analog"),
            ("cp", "input"),
            ("cn", "input"),
        ],
        parameters: &[("r_on", "Ohm"), ("r_off", "Ohm"), ("v_threshold", "V")],
        model: r#"{"kind": "primitive", "element": "SW", "nodes": ["p", "n", "cp", "cn"], "params": {"ron": "{r_on}", "roff": "{r_off}", "vt": "{v_threshold}"}}"#,
    },
];

/// Short names of all categories, in order.
pub fn categories() -> Vec<&'static str> {
    TEMPLATES.iter().map(|t| t.name).collect()
}

/// The skeleton of `category`: its short name (`opamp`) or its path (`analog/opamp`). An empty
/// text stands for a value to fill in.
///
/// # Errors
/// `unknown category '<category>'; categories: resistor, ...`
pub fn template(category: &str) -> Result<Value, String> {
    let t = TEMPLATES
        .iter()
        .find(|t| t.name == category || t.category == category)
        .ok_or_else(|| {
            let known = categories().join(", ");
            format!("unknown category '{category}'; categories: {known}")
        })?;
    let model: Value = serde_json::from_str(t.model).unwrap_or(Value::Null);
    let pins: Vec<Value> = t
        .pins
        .iter()
        .map(|(name, kind)| json!({"number": "", "name": name, "type": kind}))
        .collect();
    let parameters: Vec<Value> = t
        .parameters
        .iter()
        .map(|(name, unit)| json!({"name": name, "type": "real", "unit": unit, "default": ""}))
        .collect();
    Ok(json!({
        "id": "generic_",
        "name": "",
        "category": t.category,
        "description": "",
        "compatible": [],
        "source": {"kind": "datasheet", "vendor": "", "title": "", "revision": "", "section": ""},
        "package": "",
        "pins": pins,
        "model": model,
        "data": {"parameters": parameters},
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_category_path_gives_the_same_skeleton_as_the_short_name() {
        assert_eq!(template("opamp"), template("analog/opamp"));
        assert!(template("opamp").is_ok());
        // Only the whole path counts.
        let want = format!(
            "unknown category 'analog'; categories: {}",
            categories().join(", ")
        );
        assert_eq!(template("analog"), Err(want));
    }
}
