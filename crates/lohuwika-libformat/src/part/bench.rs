// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[tests]]` (SPEC section 14): analysis settings, instance parameters,
//! test bench elements, stimuli, sweeps and expectations.

use std::collections::{BTreeMap, BTreeSet};

use crate::csv::{load_csv, report_not_utf8};
use crate::ctx::{matches, opt, req, VT};
use crate::measurement::{self, is_measurement, Axis};
use crate::toml::{Node, Table};
use crate::units::{is_known_unit, known_units};
use crate::util::{fmt_g, is_element_name, join_quoted, suggestion_hint};

use super::checker::{ExprKind, PartChecker, PendingExpr};
use super::resolve::Scope;

/// Waveform keys: (required, optional) per waveform name.
fn waveform_keys(wf: &str) -> (Vec<&'static str>, Vec<&'static str>) {
    match wf {
        "dc" => (vec!["value"], vec![]),
        "pulse" => (
            vec!["v1", "v2", "delay", "rise", "fall", "width", "period"],
            vec![],
        ),
        "sin" => (vec!["offset", "amplitude", "frequency"], vec!["delay"]),
        _ => (vec!["points"], vec![]),
    }
}

/// Largest number of steps of a `dc` sweep in the engine.
const MAX_SWEEP: f64 = 100_000.0;

/// The points of a valid `sweep`: `from`, `to` and the last point, which is below `to` when the step
/// does not fit.
#[derive(Clone, Copy)]
struct Sweep {
    from: f64,
    to: f64,
    last: f64,
}

impl PartChecker<'_> {
    pub(crate) fn check_tests(&mut self, node: &Node) {
        let Some(a) = node.as_array() else { return };
        let mut test_names: BTreeSet<String> = BTreeSet::new();
        for (i, n) in a.iter().enumerate() {
            let Some(t) = n.as_table() else { continue };
            self.test_count += 1;
            let mut where_ = format!("[[tests]] entry {}", i + 1);
            self.ctx.keys(
                t,
                &where_,
                &[
                    req("name", VT::String),
                    opt("description", VT::String),
                    req("analysis", VT::String),
                    opt("stop", VT::Value),
                    opt("step", VT::Value),
                    opt("sweep", VT::Table),
                    opt("params", VT::Table),
                    opt("features", VT::Table),
                    opt("stim", VT::Table),
                    opt("stimulus", VT::ArrayOfTables),
                    opt("elements", VT::ArrayOfTables),
                    req("expect", VT::ArrayOfTables),
                ],
                &[],
            );
            if let Some(name) = self.check_lower_name(t, &where_, false) {
                where_ = format!("test `{name}`");
                if !test_names.insert(name.clone()) {
                    if let Some(nn) = t.get("name") {
                        let loc = self.ctx.at(nn);
                        let len = self.ctx.value_len(nn);
                        self.ctx.report(
                            "E0013",
                            loc,
                            format!("test `{name}` is defined twice"),
                            "test names must be unique",
                            len,
                        );
                    }
                }
            }
            let analysis = self
                .ctx
                .choice(t, "analysis", &["op", "dc", "tran"], &where_);
            let mut t_stop = -1.0f64;
            let mut sweep = None;
            let mut have_range = false;
            let mut sweep_unit = None;
            if let Some(an) = analysis.as_deref() {
                if an == "tran" && !t.contains("stop") {
                    let loc = self.ctx.at_table(t);
                    self.ctx.report1(
                        "E0005",
                        loc,
                        format!("missing required key `stop` in {where_} (analysis `tran`)"),
                        "add stop = \"1 ms\" (end time of the transient analysis)",
                    );
                }
                if an == "dc" && !t.contains("sweep") {
                    let loc = self.ctx.at_table(t);
                    self.ctx.report1(
                        "E0005",
                        loc,
                        format!("missing required key `sweep` in {where_} (analysis `dc`)"),
                        "add sweep = { stimulus = \"v1\", from = 0, to = 5, step = 0.1 }",
                    );
                }
                for k in ["stop", "step"] {
                    if an != "tran" && t.contains(k) {
                        let loc = self.ctx.key_at(t, k);
                        self.ctx.report(
                            "E0004",
                            loc,
                            format!("key `{k}` is not used with analysis `{an}` in {where_}"),
                            "`stop` and `step` belong to analysis = \"tran\"",
                            k.len(),
                        );
                    }
                }
                if an != "dc" && t.contains("sweep") {
                    let loc = self.ctx.key_at(t, "sweep");
                    self.ctx.report(
                        "E0004",
                        loc,
                        format!("key `sweep` is not used with analysis `{an}` in {where_}"),
                        "`sweep` belongs to analysis = \"dc\"",
                        5,
                    );
                }
            }
            let stop = self.value(t, "stop", "s", false, &where_, ExprKind::Normal);
            let step = self.value(t, "step", "s", false, &where_, ExprKind::Normal);
            if stop.ok {
                if stop.num <= 0.0 {
                    self.report_value_node(
                        t,
                        "stop",
                        "E0033",
                        format!("`stop` of {where_} must be positive"),
                        "",
                    );
                } else {
                    t_stop = stop.num;
                    have_range = true;
                }
            }
            if step.ok && step.num <= 0.0 {
                self.report_value_node(
                    t,
                    "step",
                    "E0033",
                    format!("`step` of {where_} must be positive"),
                    "",
                );
            }

            self.check_test_params(t, &where_);
            self.check_test_features(t, &where_);
            self.check_test_stim(t);

            // test bench: elements first (they define extra nodes), then stimuli
            let mut tnodes: BTreeSet<String> = self.pin_set.clone();
            tnodes.insert("0".to_string());
            let mut tnames: BTreeSet<String> = BTreeSet::new();
            let mut elem_nodes: BTreeSet<String> = BTreeSet::new();
            if let Some(ea) = t.get("elements").filter(|n| matches(n, VT::ArrayOfTables)) {
                for (ei, e) in ea.as_array().unwrap_or_default().iter().enumerate() {
                    if let Some(et) = e.as_table() {
                        let w = format!("[[tests.elements]] entry {} of {where_}", ei + 1);
                        self.check_element(et, &w, true, Some(&mut elem_nodes), &mut tnames);
                    }
                }
            }
            tnodes.extend(elem_nodes.iter().cloned());
            let (stim_names, stim_source) = self.check_stimuli(t, &where_, &tnodes, &mut tnames);

            if let Some(sw) = t.get("sweep").and_then(Node::as_table) {
                sweep = {
                    let name = t.get("name").and_then(Node::as_str).unwrap_or_default();
                    self.check_sweep(sw, name, &where_, &stim_names, &stim_source)
                };
                let source = sw.get("stimulus").and_then(Node::as_str);
                sweep_unit = source.and_then(|s| source_unit(stim_source.get(s)?));
            }

            self.check_expectations(
                t,
                &where_,
                analysis.as_deref(),
                &tnodes,
                &tnames,
                have_range,
                t_stop,
                sweep,
                sweep_unit,
            );
        }
    }

    /// Reports E0033 (or another code) at a value of a key of `t`.
    fn report_value_node(&mut self, t: &Table, key: &str, code: &str, msg: String, hint: &str) {
        if let Some(n) = t.get(key) {
            let loc = self.ctx.at(n);
            let len = self.ctx.value_len(n);
            self.ctx.report(code, loc, msg, hint, len);
        }
    }

    /// Instance parameters of a test (`params`).
    fn check_test_params(&mut self, t: &Table, where_: &str) {
        let Some(pt) = t.get("params").and_then(Node::as_table) else {
            return;
        };
        let pnames: Vec<String> = self.info.params.keys().cloned().collect();
        let pnames_ref: Vec<&str> = pnames.iter().map(String::as_str).collect();
        for e in &pt.entries {
            let key = e.key.clone();
            let v = &e.value;
            let Some(def) = self.info.params.get(&key).cloned() else {
                let loc = self.ctx.at_pos(e.key_span.start);
                let hint = suggestion_hint(&key, &pnames_ref, "parameters", 12);
                self.ctx.report(
                    "E0075",
                    loc,
                    format!("unknown parameter `{key}` in `params` of {where_}"),
                    hint,
                    key.len(),
                );
                continue;
            };
            if !def.adjustable {
                let loc = self.ctx.at_pos(e.key_span.start);
                self.ctx.report(
                    "E0050",
                    loc,
                    format!("parameter `{key}` is not adjustable and cannot be set in {where_}"),
                    "remove it, or set adjustable = true in the parameter if instances may change it",
                    key.len(),
                );
                continue;
            }
            let ty = def.ty.as_str();
            if ty == "real" || ty == "integer" {
                if matches(v, VT::Value) {
                    let unit = if def.unit.is_empty() {
                        "*".to_string()
                    } else {
                        def.unit.clone()
                    };
                    let given = self.value(pt, &key, &unit, false, where_, ExprKind::Normal);
                    let (min, max) = (def.min, def.max);
                    if given.ok
                        && (min.is_some_and(|m| given.num < m)
                            || max.is_some_and(|m| given.num > m))
                    {
                        let limit =
                            |m: Option<f64>, none: &str| m.map_or_else(|| none.to_owned(), fmt_g);
                        let msg = format!(
                            "parameter `{key}` ({}) of {where_} is outside [{}, {}]",
                            fmt_g(given.num),
                            limit(min, "-inf"),
                            limit(max, "inf")
                        );
                        let hint = "use a value inside of the limits of the parameter";
                        self.report_value_node(pt, &key, "E0033", msg, hint);
                    }
                } else {
                    let loc = self.ctx.at(v);
                    let len = self.ctx.value_len(v);
                    let msg = format!(
                        "`{key}` must be a number or quantity, found {}",
                        v.type_name()
                    );
                    self.ctx.report("E0006", loc, msg, "", len);
                }
            } else if ty == "boolean" && !v.is_bool() {
                let loc = self.ctx.at(v);
                let len = self.ctx.value_len(v);
                self.ctx.report(
                    "E0006",
                    loc,
                    format!("`{key}` must be true or false, found {}", v.type_name()),
                    "",
                    len,
                );
            } else if (ty == "string" || ty == "enum") && !v.is_string() {
                let loc = self.ctx.at(v);
                let len = self.ctx.value_len(v);
                self.ctx.report(
                    "E0006",
                    loc,
                    format!("`{key}` must be a string, found {}", v.type_name()),
                    "",
                    len,
                );
            } else if ty == "enum" {
                let choices = def.choices.clone();
                let refs: Vec<&str> = choices.iter().map(String::as_str).collect();
                self.ctx.choice(pt, &key, &refs, where_);
            }
        }
    }

    /// Feature switches of a test (`features`).
    fn check_test_features(&mut self, t: &Table, where_: &str) {
        let Some(ft) = t.get("features").and_then(Node::as_table) else {
            return;
        };
        for e in &ft.entries {
            let key = e.key.clone();
            if !self.features.contains(&key) {
                let loc = self.ctx.at_pos(e.key_span.start);
                let c: Vec<String> = self.features.iter().cloned().collect();
                let hint = suggestion_hint(&key, &c, "features", 12);
                self.ctx.report(
                    "E0060",
                    loc,
                    format!("unknown feature `{key}` in {where_}"),
                    hint,
                    key.len(),
                );
            } else if !e.value.is_bool() {
                let loc = self.ctx.at(&e.value);
                let len = self.ctx.value_len(&e.value);
                self.ctx.report(
                    "E0006",
                    loc,
                    format!("feature switch `{key}` must be true or false"),
                    "",
                    len,
                );
            }
        }
    }

    /// Stimuli of a test. Returns the stimulus names and their sources.
    fn check_stimuli(
        &mut self,
        t: &Table,
        where_: &str,
        tnodes: &BTreeSet<String>,
        tnames: &mut BTreeSet<String>,
    ) -> (BTreeSet<String>, BTreeMap<String, String>) {
        let mut stim_names: BTreeSet<String> = BTreeSet::new();
        let mut stim_source: BTreeMap<String, String> = BTreeMap::new();
        let Some(sa) = t.get("stimulus").filter(|n| matches(n, VT::ArrayOfTables)) else {
            return (stim_names, stim_source);
        };
        for (si, sn) in sa.as_array().unwrap_or_default().iter().enumerate() {
            let Some(s) = sn.as_table() else { continue };
            let mut sw = format!("[[tests.stimulus]] entry {} of {where_}", si + 1);
            self.ctx.keys(
                s,
                &sw,
                &[
                    req("name", VT::String),
                    req("nodes", VT::Array),
                    req("source", VT::String),
                    req("waveform", VT::String),
                    opt("value", VT::Value),
                    opt("v1", VT::Value),
                    opt("v2", VT::Value),
                    opt("delay", VT::Value),
                    opt("rise", VT::Value),
                    opt("fall", VT::Value),
                    opt("width", VT::Value),
                    opt("period", VT::Value),
                    opt("offset", VT::Value),
                    opt("amplitude", VT::Value),
                    opt("frequency", VT::Value),
                    opt("points", VT::Array),
                ],
                &[],
            );
            let mut sname = String::new();
            if let Some(n) = s.get("name").filter(|n| n.is_string()) {
                sname = n.as_str().unwrap_or_default().to_string();
                if !is_element_name(&sname) {
                    let loc = self.ctx.at(n);
                    let len = self.ctx.value_len(n);
                    self.ctx.report(
                        "E0012",
                        loc,
                        format!("stimulus name `{sname}` is not valid"),
                        "start with a letter, then letters, digits and `_`, e.g. `v1`",
                        len,
                    );
                }
                if !tnames.insert(sname.clone()) {
                    let loc = self.ctx.at(n);
                    let len = self.ctx.value_len(n);
                    self.ctx.report(
                        "E0013",
                        loc,
                        format!("name `{sname}` is used twice in {where_}"),
                        "names of test elements and stimuli must be unique within a test",
                        len,
                    );
                }
                stim_names.insert(sname.clone());
                sw = format!("stimulus `{sname}` of {where_}");
            }
            if let Some(na) = s.get("nodes").and_then(Node::as_array) {
                for x in na {
                    let Some(xs) = x.as_str() else {
                        let loc = self.ctx.at(x);
                        let len = self.ctx.value_len(x);
                        self.ctx
                            .report("E0006", loc, "node names must be strings", "", len);
                        continue;
                    };
                    if !tnodes.contains(xs) {
                        let c: Vec<String> = tnodes.iter().cloned().collect();
                        let loc = self.ctx.at(x);
                        let len = self.ctx.value_len(x);
                        let hint =
                            suggestion_hint(xs, &c, "nodes (pins, test element nodes, `0`)", 12);
                        self.ctx.report(
                            "E0040",
                            loc,
                            format!("unknown node `{xs}` in {sw}"),
                            hint,
                            len,
                        );
                    }
                }
                if na.len() != 2 {
                    let loc = self.ctx.at(s.get("nodes").unwrap_or(sn));
                    let len = self.ctx.value_len(s.get("nodes").unwrap_or(sn));
                    let msg = format!("{sw} needs 2 nodes, found {}", na.len());
                    self.ctx
                        .report("E0042", loc, msg, "node order: positive negative", len);
                }
            }
            let src = self.ctx.choice(s, "source", &["voltage", "current"], &sw);
            if let Some(src) = &src {
                if !sname.is_empty() {
                    stim_source.insert(sname.clone(), src.clone());
                }
            }
            let lvl = match src.as_deref() {
                Some("voltage") => "V",
                Some(_) => "A",
                None => "*",
            };
            let Some(wf) = self
                .ctx
                .choice(s, "waveform", &["dc", "pulse", "sin", "pwl"], &sw)
            else {
                continue;
            };
            let (req_keys, opt_keys) = waveform_keys(&wf);
            for k in [
                "value",
                "v1",
                "v2",
                "delay",
                "rise",
                "fall",
                "width",
                "period",
                "offset",
                "amplitude",
                "frequency",
                "points",
            ] {
                if !s.contains(k) {
                    continue;
                }
                if !req_keys.contains(&k) && !opt_keys.contains(&k) {
                    let loc = self.ctx.key_at(s, k);
                    let hint = format!("keys of waveform {wf}: {}", join_quoted(&req_keys, 0));
                    let msg = format!("key `{k}` is not used with waveform `{wf}` in {sw}");
                    self.ctx.report("E0004", loc, msg, hint, k.len());
                }
            }
            for k in &req_keys {
                if !s.contains(k) {
                    let loc = self.ctx.at_table(s);
                    let msg = format!("missing required key `{k}` in {sw} (waveform `{wf}`)");
                    let hint = format!("keys of waveform {wf}: {}", join_quoted(&req_keys, 0));
                    self.ctx.report1("E0005", loc, msg, hint);
                }
            }
            for k in ["value", "v1", "v2", "offset", "amplitude"] {
                self.value(s, k, lvl, false, &sw, ExprKind::Normal);
            }
            for k in ["delay", "rise", "fall", "width", "period"] {
                let v = self.value(s, k, "s", false, &sw, ExprKind::Normal);
                if v.ok && v.num < 0.0 {
                    self.report_value_node(s, k, "E0033", format!("`{k}` in {sw} is negative"), "");
                }
            }
            let fq = self.value(s, "frequency", "Hz", false, &sw, ExprKind::Normal);
            if fq.ok && fq.num <= 0.0 {
                self.report_value_node(
                    s,
                    "frequency",
                    "E0033",
                    format!("`frequency` in {sw} must be positive"),
                    "",
                );
            }
            if let Some(pts) = s.get("points").and_then(Node::as_array) {
                self.check_points(pts, &sw);
            }
        }
        (stim_names, stim_source)
    }

    /// `points = [[time, value], ...]` with strictly increasing times.
    fn check_points(&mut self, pts: &[Node], sw: &str) {
        let mut last = -1e300f64;
        for pt in pts {
            let pa = pt.as_array();
            let good = pa.is_some_and(|a| {
                a.len() == 2 && matches(&a[0], VT::Number) && matches(&a[1], VT::Number)
            });
            if !good {
                let loc = self.ctx.at(pt);
                let len = self.ctx.value_len(pt);
                let msg = format!(
                    "each entry of `points` in {sw} must be [time, value] with two numbers"
                );
                self.ctx
                    .report("E0006", loc, msg, "e.g. points = [[0, 0], [1e-3, 5]]", len);
                break;
            }
            let bad = pa
                .unwrap_or_default()
                .iter()
                .find(|v| v.as_f64().is_some_and(|v| !v.is_finite()));
            if let Some(bad) = bad {
                self.not_finite(bad, "points", sw);
                break;
            }
            let tv = pa.and_then(|a| a[0].as_f64()).unwrap_or(0.0);
            if tv.partial_cmp(&last) != Some(std::cmp::Ordering::Greater) {
                let loc = self.ctx.at(pt);
                let len = self.ctx.value_len(pt);
                let msg = format!("time points of `points` in {sw} are not strictly increasing");
                self.ctx.report(
                    "E0092",
                    loc,
                    msg,
                    "sort the points by time and remove duplicates",
                    len,
                );
                break;
            }
            last = tv;
        }
    }

    /// The `sweep` table of a DC test. `None` if it has no valid range.
    fn check_sweep(
        &mut self,
        sw: &Table,
        name: &str,
        where_: &str,
        stim_names: &BTreeSet<String>,
        stim_source: &BTreeMap<String, String>,
    ) -> Option<Sweep> {
        let sww = format!("`sweep` of {where_}");
        self.ctx.keys(
            sw,
            &sww,
            &[
                req("stimulus", VT::String),
                req("from", VT::Value),
                req("to", VT::Value),
                req("step", VT::Value),
            ],
            &[],
        );
        let mut unit = "*".to_string();
        if let Some(sn) = sw.get("stimulus").filter(|n| n.is_string()) {
            let st = sn.as_str().unwrap_or_default().to_string();
            if !stim_names.contains(&st) {
                let c: Vec<String> = stim_names.iter().cloned().collect();
                let hint = if c.is_empty() {
                    "add a [[tests.stimulus]] with this name".to_string()
                } else {
                    suggestion_hint(&st, &c, "stimuli", 12)
                };
                let loc = self.ctx.at(sn);
                let len = self.ctx.value_len(sn);
                self.ctx.report(
                    "E0113",
                    loc,
                    format!("unknown stimulus `{st}` in {sww}"),
                    hint,
                    len,
                );
            } else {
                let known = stim_source.get(&st).and_then(|s| source_unit(s));
                unit = known.unwrap_or("*").to_string();
            }
        }
        let f = self.value(sw, "from", &unit, false, &sww, ExprKind::Normal);
        let to = self.value(sw, "to", &unit, false, &sww, ExprKind::Normal);
        let st = self.value(sw, "step", &unit, false, &sww, ExprKind::Normal);
        if st.ok && st.num <= 0.0 {
            self.report_value_node(
                sw,
                "step",
                "E0033",
                format!("`step` of {sww} must be positive"),
                "",
            );
        }
        if !f.ok || !to.ok {
            return None;
        }
        let (from, to) = (f.num, to.num);
        let step = (st.ok && st.num > 0.0).then_some(st.num);
        // The condition and the text of the engine (`parts/bench.rs` of lohuwika-spice), which has a test
        // that compares both. A wrong step has its own message.
        if let Some(step) = step.filter(|s| !(0.0..=MAX_SWEEP).contains(&((to - from) / s))) {
            let loc = self.ctx.at_table(sw);
            let msg = format!(
                "part {} test {name}: sweep from {} to {} with step {} has no points or more than \
                 {MAX_SWEEP}",
                self.info.id,
                fmt_g(from),
                fmt_g(to),
                fmt_g(step)
            );
            let hint =
                "a sweep goes upwards from `from` to `to`; use a larger `step` for fewer points";
            self.ctx.report1("E0206", loc, msg, hint);
            return None;
        }
        if from > to {
            return None;
        }
        // The points of the engine: 1e-9 is for the rounding of steps such as 0.1.
        let last = step.map_or(to, |s| from + ((to - from) / s + 1e-9).floor() * s);
        Some(Sweep { from, to, last })
    }

    /// The `expect` entries of a test.
    #[allow(clippy::too_many_arguments)]
    fn check_expectations(
        &mut self,
        t: &Table,
        where_: &str,
        analysis: Option<&str>,
        tnodes: &BTreeSet<String>,
        tnames: &BTreeSet<String>,
        have_range: bool,
        t_stop: f64,
        sweep: Option<Sweep>,
        sweep_unit: Option<&str>,
    ) {
        // `None`: the sweep has an error of its own.
        let axis = match analysis {
            Some("dc") => sweep_unit.map(Axis::Sweep),
            _ => Some(Axis::Time),
        };
        let mut scope = Scope::default();
        for name in self.info.params.keys() {
            scope.values.insert(name.clone(), "parameter".to_string());
        }
        scope.nodes = tnodes.clone();
        let elements = t.get("elements").and_then(Node::as_array);
        let elements = elements.unwrap_or_default().iter();
        scope.nested = elements
            .filter_map(Node::as_table)
            .filter(|e| e.contains("part") && !e.contains("type"))
            .filter_map(|e| Some(e.get("name")?.as_str()?.to_owned()))
            .collect();
        scope.currents = tnames - &scope.nested;
        scope.currents.extend(self.pin_set.iter().cloned());
        let Some(xa) = t.get("expect").filter(|n| matches(n, VT::ArrayOfTables)) else {
            return;
        };
        if xa.as_array().is_some_and(<[Node]>::is_empty) {
            let msg = format!("{where_} needs at least one [[tests.expect]] entry");
            let hint = "add a [[tests.expect]] with a probe and its expected value";
            self.report_value_node(t, "expect", "E0005", msg, hint);
        }
        for (xi, xn) in xa.as_array().unwrap_or_default().iter().enumerate() {
            let Some(x) = xn.as_table() else { continue };
            let xw = format!("[[tests.expect]] entry {} of {where_}", xi + 1);
            self.ctx.keys(
                x,
                &xw,
                &[
                    req("probe", VT::String),
                    opt("value", VT::Value),
                    opt("at", VT::Value),
                    opt("min", VT::Value),
                    opt("max", VT::Value),
                    opt("file", VT::String),
                    opt("column", VT::String),
                    opt("unit", VT::String),
                    opt("abs_tol", VT::Value),
                    opt("rel_tol", VT::Number),
                    opt("description", VT::String),
                ],
                &[],
            );
            if let Some(pn) = x.get("probe").filter(|n| n.is_string()) {
                let mut loc = self.ctx.at(pn);
                loc.col += 1;
                let text = pn.as_str().unwrap_or_default().to_string();
                let pe = PendingExpr {
                    text,
                    loc,
                    kind: ExprKind::Normal,
                    what: format!("`probe` of {xw}"),
                };
                self.resolve(&pe, &scope);
            }
            let forms = usize::from(x.contains("value"))
                + usize::from(x.contains("min") || x.contains("max"))
                + usize::from(x.contains("file"));
            if forms != 1 {
                let what = if forms == 0 {
                    format!("{xw} has no expected result")
                } else {
                    format!("{xw} mixes `value`, `min`/`max` and `file`")
                };
                let loc = self.ctx.at_table(x);
                self.ctx.report1(
                    "E0072",
                    loc,
                    what,
                    "use exactly one of: value (with optional at), min and/or max, or file with column",
                );
                continue;
            }
            if x.contains("at") && !x.contains("value") {
                let loc = self.ctx.key_at(x, "at");
                self.ctx.report(
                    "E0004",
                    loc,
                    format!("key `at` is only used together with `value` in {xw}"),
                    "",
                    2,
                );
            }
            for key in ["column", "unit"] {
                if x.contains(key) && !x.contains("file") {
                    let loc = self.ctx.key_at(x, key);
                    self.ctx.report(
                        "E0004",
                        loc,
                        format!("key `{key}` is only used together with `file` in {xw}"),
                        "",
                        key.len(),
                    );
                }
            }
            // An expression has no known unit, so every unit is fine.
            let probe = x.get("probe").and_then(Node::as_str).unwrap_or_default();
            let unit = probe_unit(probe).unwrap_or("*");
            self.value(x, "value", unit, false, &xw, ExprKind::Normal);
            let min = self.value(x, "min", unit, false, &xw, ExprKind::Normal);
            let max = self.value(x, "max", unit, false, &xw, ExprKind::Normal);
            if min.ok && max.ok && min.num > max.num {
                let msg = format!(
                    "`min` ({}) in {xw} is greater than `max` ({})",
                    fmt_g(min.num),
                    fmt_g(max.num)
                );
                self.report_value_node(x, "min", "E0034", msg, "swap the two limits");
            }
            let abs_tol = self.value(x, "abs_tol", unit, false, &xw, ExprKind::Normal);
            if abs_tol.ok && abs_tol.num < 0.0 {
                self.report_value_node(
                    x,
                    "abs_tol",
                    "E0033",
                    format!("`abs_tol` in {xw} is negative"),
                    "",
                );
            }
            if let Some(rt) = x.get("rel_tol") {
                if self.finite(x, "rel_tol", &xw) && rt.as_f64().unwrap_or(0.0) < 0.0 {
                    let loc = self.ctx.at(rt);
                    let len = self.ctx.value_len(rt);
                    self.ctx.report(
                        "E0033",
                        loc,
                        format!("`rel_tol` in {xw} is negative"),
                        "",
                        len,
                    );
                }
            }
            if (x.contains("value") || x.contains("file"))
                && !x.contains("abs_tol")
                && !x.contains("rel_tol")
            {
                let node = x.get("value").or_else(|| x.get("file"));
                if let Some(node) = node {
                    let loc = self.ctx.at(node);
                    let len = self.ctx.value_len(node);
                    self.ctx.report(
                        "E0111",
                        loc,
                        format!("{xw} has no tolerance"),
                        "add abs_tol (in the unit of the probe) and/or rel_tol (fraction, 0.01 = 1 %)",
                        len,
                    );
                }
            }
            let at_unit = match analysis {
                Some("tran") => "s",
                Some("dc") => sweep_unit.unwrap_or("*"),
                _ => "*",
            };
            let atv = self.value(x, "at", at_unit, false, &xw, ExprKind::Normal);
            if atv.ok {
                if let Some(an) = analysis {
                    self.check_at_range(x, &xw, an, atv.num, have_range, t_stop, sweep);
                }
            }
            if x.contains("file") {
                self.check_expect_file(x, &xw, axis);
            }
        }
    }

    /// The `at` time or sweep value of an expectation against the analysis.
    #[allow(clippy::too_many_arguments)]
    fn check_at_range(
        &mut self,
        x: &Table,
        xw: &str,
        analysis: &str,
        at: f64,
        have_range: bool,
        t_stop: f64,
        sweep: Option<Sweep>,
    ) {
        let at_node = match x.get("at") {
            Some(n) => n,
            None => return,
        };
        if analysis == "op" {
            let loc = self.ctx.at(at_node);
            let len = self.ctx.value_len(at_node);
            self.ctx.report(
                "E0112",
                loc,
                format!("`at` in {xw} has no meaning for analysis `op`"),
                "remove `at`; an operating point has a single value",
                len,
            );
        } else if have_range && analysis == "tran" && (at < 0.0 || at > t_stop) {
            let loc = self.ctx.at(at_node);
            let len = self.ctx.value_len(at_node);
            let msg = format!(
                "`at` ({} s) in {xw} is outside the analysis 0 .. {} s",
                fmt_g(at),
                fmt_g(t_stop)
            );
            self.ctx.report(
                "E0112",
                loc,
                msg,
                "use a time between 0 and `stop`, or increase `stop`",
                len,
            );
        } else if let Some(Sweep { from, to, last }) = sweep.filter(|_| analysis == "dc") {
            // The slack is that of the engine.
            let (msg, hint) = if at < from || at > to {
                (
                    format!(
                        "`at` ({}) in {xw} is outside the sweep {} .. {}",
                        fmt_g(at),
                        fmt_g(from),
                        fmt_g(to)
                    ),
                    "use a sweep value between `from` and `to`",
                )
            } else if at > last + 1e-9 * (last - from) {
                (
                    format!(
                        "`at` ({}) in {xw} is above the last point of the sweep ({})",
                        fmt_g(at),
                        fmt_g(last)
                    ),
                    "choose `step` so that the sweep reaches `to`, or a smaller `at`",
                )
            } else {
                return;
            };
            self.report_value_node(x, "at", "E0112", msg, hint);
        }
    }

    /// `file` and `column` of an expectation: the reference data file. `axis`: of a measurement.
    fn check_expect_file(&mut self, x: &Table, xw: &str, axis: Option<Axis<'_>>) {
        if !x.contains("column") {
            let loc = self.ctx.at_table(x);
            self.ctx.report1(
                "E0005",
                loc,
                format!("missing required key `column` in {xw}"),
                "name the column of the reference file to compare",
            );
        }
        let Some((full, disp)) = self.data_file(x, "file") else {
            return;
        };
        let mut unit = self.ctx.str(x, "unit");
        if let Some(u) = unit.take_if(|u| !is_known_unit(u)) {
            let (loc, len) = self.place(x, "unit");
            let hint = suggestion_hint(&u, &known_units(), "units", 10);
            let text = format!("unknown unit `{u}` in {xw}");
            self.ctx.report("E0030", loc, text, hint, len);
            return;
        }
        if x.contains("unit") {
            let loc = self.ctx.key_at(x, "unit");
            self.needs_new_format(loc, "`unit` in [[tests.expect]]");
        }
        let bytes = std::fs::read(&full).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        if is_measurement(&text) {
            // A wrong cell keeps its message and place, as for a drive (LoHuWiKa#315).
            if self.check_expect_measurement(x, xw, (&text, &disp), unit, axis) {
                report_not_utf8(&bytes, &disp, self.ctx.diags);
            }
            return;
        }
        let ct = load_csv(&full, &disp, self.ctx.diags);
        if !ct.ok {
            return;
        }
        let Some(cn) = x.get("column").filter(|n| n.is_string()) else {
            return;
        };
        let col = cn.as_str().unwrap_or_default().to_string();
        if let (Some(k), Some(unit)) = (ct.column_index(&col), &unit) {
            if ct.units[k] != *unit {
                self.unit_differs(x, &col, &ct.units[k], unit);
            }
        }
        if ct.column_index(&col).is_none() {
            let loc = self.ctx.at(cn);
            let len = self.ctx.value_len(cn);
            let names: Vec<&str> = ct.names.iter().map(String::as_str).collect();
            let hint = suggestion_hint(&col, &names, "columns", 12);
            self.ctx.report(
                "E0093",
                loc,
                format!("column `{col}` not found in `{disp}`"),
                hint,
                len,
            );
        }
    }

    /// A reference file in the format of SPEC section 19: `(text, path for messages)`.
    /// Returns whether everything fits.
    fn check_expect_measurement(
        &mut self,
        x: &Table,
        xw: &str,
        (text, shown): (&str, &str),
        unit: Option<String>,
        axis: Option<Axis<'_>>,
    ) -> bool {
        let loc = self.ctx.key_at(x, "file");
        self.needs_new_format(loc, "a measurement file");
        let Some(column) = self.ctx.str(x, "column") else {
            return false;
        };
        let Some(axis) = axis else { return false };
        let found = measurement::parse_axis(text, shown, axis);
        let column = match found.and_then(|m| m.choose(Some(&column)).cloned()) {
            Ok(c) => c,
            Err(p) => {
                self.measurement_problem(&p, shown);
                return false;
            }
        };
        let probe = self.ctx.str(x, "probe").unwrap_or_default();
        let Some(unit) = unit.or_else(|| probe_unit(&probe).map(str::to_owned)) else {
            let loc = self.ctx.at_table(x);
            self.ctx.report(
                "E0031",
                loc,
                format!("unit of probe `{probe}` in {xw} is not known"),
                "add `unit`, the unit of the probe",
                1,
            );
            return false;
        };
        if column.in_unit(&unit).is_none() {
            self.unit_differs(x, &column.name, &column.unit, &unit);
            return false;
        }
        true
    }

    fn unit_differs(&mut self, x: &Table, column: &str, found: &str, wanted: &str) {
        let (loc, len) = self.place(x, "column");
        self.ctx.report(
            "E0031",
            loc,
            format!("column `{column}` is in `{found}`, the probe in `{wanted}`"),
            "compare with a column of the same quantity, or correct `unit`",
            len,
        );
    }
}

/// Unit of a stimulus with this `source`.
fn source_unit(source: &str) -> Option<&'static str> {
    match source {
        "voltage" => Some("V"),
        "current" => Some("A"),
        _ => None,
    }
}

/// Unit of a probe that is one voltage or one current.
pub(super) fn probe_unit(probe: &str) -> Option<&'static str> {
    let p: String = probe.chars().filter(|c| !c.is_whitespace()).collect();
    let single = p.ends_with(')') && p.matches('(').count() == 1;
    match p.get(..2)? {
        "V(" | "v(" if single => Some("V"),
        "I(" | "i(" if single => Some("A"),
        _ => None,
    }
}
