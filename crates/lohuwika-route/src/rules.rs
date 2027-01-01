// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Design rules (R2): net classes and board rules from `<board>.kicad_pro`, custom rules from
//! `<board>.kicad_dru`. Without project file: KiCad 10 defaults (checked 2026-12-11 with
//! `pcbnew` 10.0.8: clearance 0.2, track 0.2, via 0.6/0.3, edge 0.5, hole clearance 0.25,
//! hole to hole 0.25).
//!
//! Custom rule conditions: `A.NetClass == 'x'`, `A.NetName == 'x'`, `A.hasNetclass('x')`
//! (also with `B.`), joined by `||`. A rule with any other condition is applied to every net:
//! stricter is safe; a warning names it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lohuwika_layout::sexpr;
use serde_json::Value;

use crate::RouteError;

/// Track, via and clearance values of one net class, mm.
#[derive(Clone, Debug, PartialEq)]
pub struct NetClass {
    pub name: String,
    pub clearance: f64,
    pub track_width: f64,
    pub via_diameter: f64,
    pub via_drill: f64,
    /// Track width and gap of a differential pair (LoHuWiKa#108).
    pub pair_width: f64,
    pub pair_gap: f64,
}

impl NetClass {
    fn default_class() -> Self {
        NetClass {
            name: "Default".to_owned(),
            clearance: 0.2,
            track_width: 0.2,
            via_diameter: 0.6,
            via_drill: 0.3,
            pair_width: 0.2,
            pair_gap: 0.25,
        }
    }
}

/// Effective values for one net after classes and custom rules.
#[derive(Clone, Debug, PartialEq)]
pub struct NetRule {
    pub class: String,
    pub clearance: f64,
    pub track_width: f64,
    pub via_diameter: f64,
    pub via_drill: f64,
    /// Track width and gap of a differential pair (LoHuWiKa#108).
    pub pair_width: f64,
    pub pair_gap: f64,
}

#[derive(Clone, Debug, PartialEq)]
enum Cond {
    All,
    /// Alternatives: (is net class, name).
    Any(Vec<(bool, String)>),
}

#[derive(Clone, Debug, PartialEq)]
struct DruRule {
    cond: Cond,
    clearance: Option<f64>,
    track_width: Option<f64>,
    via_diameter: Option<f64>,
    via_drill: Option<f64>,
    pair_gap: Option<f64>,
}

/// All rules of a board.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub classes: Vec<NetClass>,
    patterns: Vec<(String, usize)>,
    assignments: BTreeMap<String, usize>,
    dru: Vec<DruRule>,
    pub edge_clearance: f64,
    pub hole_clearance: f64,
    pub hole_to_hole: f64,
    pub min_track_width: f64,
    pub min_clearance: f64,
    /// Files read (project, custom rules) for the result and the state check.
    pub files: Vec<PathBuf>,
    /// Bytes of the files read, for the state fingerprint.
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            classes: vec![NetClass::default_class()],
            patterns: Vec::new(),
            assignments: BTreeMap::new(),
            dru: Vec::new(),
            edge_clearance: 0.5,
            hole_clearance: 0.25,
            hole_to_hole: 0.25,
            min_track_width: 0.2,
            min_clearance: 0.0,
            files: Vec::new(),
            bytes: Vec::new(),
            warnings: Vec::new(),
        }
    }
}

/// `*` and `?` wildcards, as KiCad net class patterns.
pub fn wildcard(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut i, mut j) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);
    while j < t.len() {
        if i < p.len() && (p[i] == '?' || p[i] == t[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            mark = j;
            i += 1;
        } else if let Some(s) = star {
            i = s + 1;
            mark += 1;
            j = mark;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == '*' {
        i += 1;
    }
    i == p.len()
}

/// `0.2mm`, `0.2`, `8mil`, `0.01in`, `200um` in mm.
fn length(text: &str) -> Option<f64> {
    let t = text.trim();
    let split = t.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(t.len());
    let (num, unit) = t.split_at(split);
    let v: f64 = num.trim().parse().ok().filter(|v: &f64| v.is_finite())?;
    let f = match unit.trim() {
        "" | "mm" => 1.0,
        "mil" | "mils" => 0.0254,
        "in" => 25.4,
        "um" => 0.001,
        _ => return None,
    };
    Some(v * f)
}

fn invalid(path: &Path, why: &str) -> RouteError {
    RouteError::input("E1367", format!("invalid rules {}: {why}", path.display()))
}

impl Rules {
    /// Read `<board>.kicad_pro` and `<board>.kicad_dru` next to `board`, if they exist.
    pub fn load(board: &Path) -> Result<Rules, RouteError> {
        let mut r = Rules::default();
        let pro = board.with_extension("kicad_pro");
        if pro.is_file() {
            let bytes = std::fs::read(&pro).map_err(|e| invalid(&pro, &e.to_string()))?;
            let v: Value =
                serde_json::from_slice(&bytes).map_err(|e| invalid(&pro, &e.to_string()))?;
            r.read_project(&v);
            r.files.push(pro);
            r.bytes.extend_from_slice(&bytes);
        }
        let dru = board.with_extension("kicad_dru");
        if dru.is_file() {
            let bytes = std::fs::read(&dru).map_err(|e| invalid(&dru, &e.to_string()))?;
            let text = String::from_utf8_lossy(&bytes);
            r.read_dru(&text).map_err(|e| invalid(&dru, &e))?;
            r.files.push(dru);
            r.bytes.extend_from_slice(&bytes);
        }
        Ok(r)
    }

    fn read_project(&mut self, v: &Value) {
        let num = |x: &Value, k: &str| x.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
        if let Some(rules) = v.pointer("/board/design_settings/rules") {
            if let Some(x) = num(rules, "min_copper_edge_clearance") {
                self.edge_clearance = x;
            }
            if let Some(x) = num(rules, "min_hole_clearance") {
                self.hole_clearance = x;
            }
            if let Some(x) = num(rules, "min_hole_to_hole") {
                self.hole_to_hole = x;
            }
            if let Some(x) = num(rules, "min_track_width") {
                self.min_track_width = x;
            }
            if let Some(x) = num(rules, "min_clearance") {
                self.min_clearance = x;
            }
        }
        let Some(ns) = v.get("net_settings") else {
            return;
        };
        if let Some(classes) = ns.get("classes").and_then(Value::as_array) {
            for c in classes {
                let Some(name) = c.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let base = self.classes[0].clone();
                let class = NetClass {
                    name: name.to_owned(),
                    clearance: num(c, "clearance").unwrap_or(base.clearance),
                    track_width: num(c, "track_width").unwrap_or(base.track_width),
                    via_diameter: num(c, "via_diameter").unwrap_or(base.via_diameter),
                    via_drill: num(c, "via_drill").unwrap_or(base.via_drill),
                    pair_width: num(c, "diff_pair_width").unwrap_or(base.pair_width),
                    pair_gap: num(c, "diff_pair_gap").unwrap_or(base.pair_gap),
                };
                if name == "Default" {
                    self.classes[0] = class;
                } else {
                    self.classes.push(class);
                }
            }
        }
        let class_index = |name: &str, classes: &[NetClass]| -> Option<usize> {
            classes.iter().position(|c| c.name == name)
        };
        if let Some(pats) = ns.get("netclass_patterns").and_then(Value::as_array) {
            for p in pats {
                if let (Some(c), Some(pat)) = (
                    p.get("netclass").and_then(Value::as_str),
                    p.get("pattern").and_then(Value::as_str),
                ) {
                    if let Some(k) = class_index(c, &self.classes) {
                        self.patterns.push((pat.to_owned(), k));
                    }
                }
            }
        }
        if let Some(map) = ns.get("netclass_assignments").and_then(Value::as_object) {
            for (net, c) in map {
                // KiCad 7: "class"; KiCad 8 and later: ["class", ...] (first wins here).
                let name = match c {
                    Value::String(s) => Some(s.as_str()),
                    Value::Array(a) => a.first().and_then(Value::as_str),
                    _ => None,
                };
                if let Some(k) = name.and_then(|n| class_index(n, &self.classes)) {
                    self.assignments.insert(net.clone(), k);
                }
            }
        }
    }

    fn read_dru(&mut self, text: &str) -> Result<(), String> {
        let body: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        // Wrapped in one list for the reader; line numbers back to the file's.
        let root = sexpr::parse(&format!("(dru\n{body}\n)")).map_err(|e| {
            let n = e
                .strip_prefix("line ")
                .and_then(|r| r.split_once(':'))
                .and_then(|(n, rest)| Some((n.parse::<usize>().ok()?, rest)));
            match n {
                Some((n, rest)) => format!("line {}:{rest}", n.saturating_sub(1).max(1)),
                None => e,
            }
        })?;
        for rule in root.children("rule") {
            let name = rule.str_arg(0).unwrap_or("").to_owned();
            let cond = match rule.child("condition").and_then(|c| c.str_arg(0)) {
                None => Cond::All,
                Some(c) => match parse_condition(c) {
                    Some(alts) => Cond::Any(alts),
                    None => {
                        self.warnings.push(format!(
                            "rule '{name}': condition not understood, applied to all nets"
                        ));
                        Cond::All
                    }
                },
            };
            let mut d = DruRule {
                cond,
                clearance: None,
                track_width: None,
                via_diameter: None,
                via_drill: None,
                pair_gap: None,
            };
            for c in rule.children("constraint") {
                let kind = c.str_arg(0).unwrap_or("");
                let val = |key: &str| -> Result<Option<f64>, String> {
                    match c.child(key).and_then(|m| m.str_arg(0)) {
                        None => Ok(None),
                        Some(t) => length(t)
                            .map(Some)
                            .ok_or_else(|| format!("rule '{name}': bad length '{t}'")),
                    }
                };
                let (min, opt) = (val("min")?, val("opt")?);
                let strictest = match (min, opt) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
                match kind {
                    "clearance" => d.clearance = min,
                    "track_width" => d.track_width = strictest,
                    "via_diameter" => d.via_diameter = strictest,
                    "hole_size" => d.via_drill = strictest,
                    "diff_pair_gap" => d.pair_gap = strictest,
                    "edge_clearance" => {
                        if let Some(m) = min {
                            self.edge_clearance = self.edge_clearance.max(m);
                        }
                    }
                    "hole_clearance" => {
                        if let Some(m) = min {
                            self.hole_clearance = self.hole_clearance.max(m);
                        }
                    }
                    "hole_to_hole" => {
                        if let Some(m) = min {
                            self.hole_to_hole = self.hole_to_hole.max(m);
                        }
                    }
                    other => self.warnings.push(format!(
                        "rule '{name}': constraint '{other}' is not used by the router"
                    )),
                }
            }
            self.dru.push(d);
        }
        Ok(())
    }

    /// Net class index of a net: explicit assignment, then the first matching pattern, then
    /// `Default`.
    pub fn class_of(&self, net: &str) -> usize {
        if let Some(k) = self.assignments.get(net) {
            return *k;
        }
        self.patterns
            .iter()
            .find(|(p, _)| wildcard(p, net))
            .map_or(0, |(_, k)| *k)
    }

    /// Effective values of a net.
    pub fn for_net(&self, net: &str) -> NetRule {
        let class = &self.classes[self.class_of(net)];
        let mut r = NetRule {
            class: class.name.clone(),
            clearance: class.clearance.max(self.min_clearance),
            track_width: class.track_width.max(self.min_track_width),
            via_diameter: class.via_diameter,
            via_drill: class.via_drill,
            pair_width: class.pair_width.max(self.min_track_width),
            pair_gap: class.pair_gap.max(self.min_clearance),
        };
        for d in &self.dru {
            let hit = match &d.cond {
                Cond::All => true,
                Cond::Any(alts) => alts.iter().any(|(is_class, name)| {
                    if *is_class {
                        *name == class.name
                    } else {
                        name == net
                    }
                }),
            };
            if !hit {
                continue;
            }
            if let Some(v) = d.clearance {
                r.clearance = r.clearance.max(v);
                // KiCad: a clearance of the custom rules also counts inside of a pair.
                r.pair_gap = r.pair_gap.max(v);
            }
            if let Some(v) = d.track_width {
                r.track_width = r.track_width.max(v);
                r.pair_width = r.pair_width.max(v);
            }
            if let Some(v) = d.via_diameter {
                r.via_diameter = r.via_diameter.max(v);
            }
            if let Some(v) = d.via_drill {
                r.via_drill = r.via_drill.max(v);
            }
            if let Some(v) = d.pair_gap {
                r.pair_gap = r.pair_gap.max(v);
            }
        }
        r
    }

    /// Clearance for copper without net (mechanical pads, graphics): the default class.
    pub fn default_clearance(&self) -> f64 {
        self.for_net("").clearance
    }
}

/// `A.NetClass == 'x' || B.NetName == "y" || A.hasNetclass('z')`. `None`: anything else.
fn parse_condition(c: &str) -> Option<Vec<(bool, String)>> {
    let mut out = Vec::new();
    for alt in c.split("||") {
        let a = alt.trim();
        let a = a.strip_prefix("A.").or_else(|| a.strip_prefix("B."))?;
        let quoted = |s: &str| -> Option<String> {
            let s = s.trim();
            let q = s.chars().next().filter(|q| *q == '\'' || *q == '"')?;
            let inner = s.strip_prefix(q)?.strip_suffix(q)?;
            (!inner.contains(q)).then(|| inner.to_owned())
        };
        if let Some(rest) = a.strip_prefix("hasNetclass(") {
            out.push((true, quoted(rest.strip_suffix(')')?)?));
            continue;
        }
        let (lhs, rhs) = a.split_once("==")?;
        let is_class = match lhs.trim() {
            "NetClass" => true,
            "NetName" => false,
            _ => return None,
        };
        out.push((is_class, quoted(rhs)?));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards() {
        assert!(wildcard("VCC*", "VCC_3V3"));
        assert!(wildcard("?ND", "GND"));
        assert!(wildcard("*", ""));
        assert!(!wildcard("VCC", "VCC1"));
        assert!(!wildcard("A*B", "AxxC"));
    }

    #[test]
    fn lengths_with_units() {
        assert_eq!(length("0.2mm"), Some(0.2));
        assert_eq!(length("0.5"), Some(0.5));
        assert!((length("10mil").unwrap_or(0.0) - 0.254).abs() < 1e-12);
        assert_eq!(length("3furlong"), None);
        assert_eq!(length("x"), None);
    }

    #[test]
    fn project_classes_patterns_and_assignments() {
        let v: Value = serde_json::from_str(
            r#"{"board":{"design_settings":{"rules":{"min_copper_edge_clearance":0.3}}},
                "net_settings":{"classes":[
                  {"name":"Default","clearance":0.15,"track_width":0.25,"via_diameter":0.5,"via_drill":0.25},
                  {"name":"Power","clearance":0.3,"track_width":0.5}],
                "netclass_patterns":[{"netclass":"Power","pattern":"VCC*"}],
                "netclass_assignments":{"GND":["Power"]}}}"#,
        )
        .unwrap_or(Value::Null);
        let mut r = Rules::default();
        r.read_project(&v);
        assert_eq!(r.edge_clearance, 0.3);
        let vcc = r.for_net("VCC_5V");
        assert_eq!(
            (vcc.class.as_str(), vcc.track_width, vcc.clearance),
            ("Power", 0.5, 0.3)
        );
        // Missing values come from Default.
        assert_eq!(vcc.via_diameter, 0.5);
        assert_eq!(r.for_net("GND").class, "Power");
        let s = r.for_net("SIG");
        assert_eq!(
            (s.class.as_str(), s.track_width, s.clearance),
            ("Default", 0.25, 0.15)
        );
    }

    #[test]
    fn custom_rules_and_conditions() {
        let mut r = Rules::default();
        let text = "(version 1)\n# comment\n(rule \"wide\" (condition \"A.NetName == 'CLK' || B.NetClass == 'Fast'\")\n (constraint track_width (min 0.3mm) (opt 0.35mm)) (constraint clearance (min 0.25mm)))\n(rule \"edge\" (constraint edge_clearance (min 0.8mm)))\n(rule \"odd\" (condition \"A.Type == 'Via'\") (constraint hole_size (min 0.4mm)))";
        assert_eq!(r.read_dru(text), Ok(()));
        let clk = r.for_net("CLK");
        assert_eq!((clk.track_width, clk.clearance), (0.35, 0.25));
        let other = r.for_net("X");
        assert_eq!((other.track_width, other.clearance), (0.2, 0.2));
        assert_eq!(r.edge_clearance, 0.8);
        // Unknown condition: applied to all, with a warning.
        assert_eq!(other.via_drill, 0.4);
        assert_eq!(
            r.warnings,
            vec!["rule 'odd': condition not understood, applied to all nets".to_owned()]
        );
    }

    #[test]
    fn broken_custom_rules_are_rejected() {
        let mut r = Rules::default();
        assert_eq!(
            r.read_dru("(rule \"x\" (constraint clearance (min 3furlong)))"),
            Err("rule 'x': bad length '3furlong'".to_owned())
        );
        assert_eq!(
            Rules::default().read_dru("(rule \"x\""),
            Err("line 2: 1 list(s) not closed".to_owned())
        );
    }
}
