// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Checks of a board that changes all the time (LoHuWiKa#113, `lohuwika live`): one check on a board
//! that is already read, a short summary, what changed since an earlier state, and values of the
//! layout for a netlist. Nothing here writes a file.

use std::collections::BTreeMap;

use crate::board::Board;
use crate::config::{Config, DcConfig, DcPlace, DcPort, LiveSource};
use crate::json::J;
use crate::{
    compared, crossings, dc, decoupling, decoupling_all, kelvin, loops, stray, Direction,
    LayoutError, ToolOutput,
};

/// The checks, in the order they run.
pub const CHECKS: [&str; 4] = ["decoupling", "crossings", "kelvin", "stray"];

/// The checks for which `cfg` has entries. `crossings` needs none.
pub fn configured(cfg: &Config) -> Vec<&'static str> {
    let has = |check: &&str| match *check {
        "decoupling" => !cfg.decoupling.is_empty() || !cfg.hot_loops.is_empty(),
        "kelvin" => !cfg.kelvin.is_empty(),
        "stray" => !cfg.inductors.is_empty(),
        _ => true,
    };
    CHECKS.into_iter().filter(has).collect()
}

/// Result of one check.
#[derive(Clone, Debug)]
pub struct Checked {
    /// The totals and the number of findings.
    pub summary: J,
    pub findings: Vec<J>,
    /// Single values per entry: numbers as written, texts, truth values.
    entries: BTreeMap<String, BTreeMap<String, J>>,
    direction: fn(&str) -> Direction,
}

/// Run `check`, one of [`CHECKS`], on `board`; the names of `cfg` are checked
/// ([`Config::check_names`]).
pub fn check(board: &Board, cfg: &Config, check: &str) -> Result<Checked, LayoutError> {
    type Tool = (ToolOutput, fn(&str) -> Direction, &'static [&'static str]);
    let (out, direction, lists): Tool = match check {
        "decoupling" => (
            decoupling_all(board, cfg, None, false)?,
            decoupling::direction,
            &["caps", "hot_loops"],
        ),
        "crossings" => (
            crossings::run(board, &cfg.crossings),
            crossings::direction,
            &["nets"],
        ),
        "kelvin" => (
            kelvin::run(board, &cfg.kelvin_for(None)?)?,
            kelvin::direction,
            &[],
        ),
        _ => (
            stray::run(board, cfg, (&cfg.inductors_for(None)?, true), &[], None)?,
            stray::direction,
            &["inductors"],
        ),
    };
    let results = out.results.as_written();
    let mut summary = BTreeMap::new();
    let rows: Vec<&J> = match &results {
        J::Obj(all) => {
            let totals = match all.get("summary") {
                Some(J::Obj(m)) => m.iter(),
                _ => all.iter(),
            };
            let single = totals.filter(|(_, v)| matches!(v, J::Int(_) | J::Num(_) | J::Null));
            summary.extend(single.map(|(k, v)| (k.clone(), v.clone())));
            lists.iter().flat_map(|l| as_list(all.get(*l))).collect()
        }
        rows => {
            let ok = |r: &&&J| r.get("ok") == Some(&J::Bool(true));
            let rows: Vec<&J> = as_list(Some(rows)).iter().collect();
            summary.insert("entries".to_owned(), J::count(rows.len()));
            summary.insert("ok".to_owned(), J::count(rows.iter().filter(ok).count()));
            rows
        }
    };
    summary.insert("findings".to_owned(), J::count(out.findings.len()));
    let mut entries = BTreeMap::new();
    for row in rows {
        let mut values = BTreeMap::new();
        singles(row, String::new(), &mut values);
        let name = values.remove("name").or_else(|| values.remove("ref"));
        if let Some(J::Str(name)) = name {
            entries.insert(name, values);
        }
    }
    Ok(Checked {
        summary: J::Obj(summary),
        findings: out.findings,
        entries,
        direction,
    })
}

fn as_list(v: Option<&J>) -> &[J] {
    match v {
        Some(J::Arr(items)) => items,
        _ => &[],
    }
}

/// Every single value in `v` with its place, `placement.area_mm2`.
fn singles(v: &J, at: String, out: &mut BTreeMap<String, J>) {
    let below = |k: &str| {
        if at.is_empty() {
            k.to_owned()
        } else {
            format!("{at}.{k}")
        }
    };
    match v {
        J::Obj(m) => m.iter().for_each(|(k, v)| singles(v, below(k), out)),
        J::Arr(items) => {
            for (k, v) in items.iter().enumerate() {
                singles(v, below(&(k + 1).to_string()), out);
            }
        }
        // As if it was not there: a way that is not routed has no values.
        J::Null => {}
        v => {
            out.insert(at, v.clone());
        }
    }
}

impl Checked {
    /// The values that differ from `before`, by entry and place: `name`, `key`, `before`, `after`
    /// and for numbers `trend`.
    pub fn changed(&self, before: &Checked) -> Vec<J> {
        let none = BTreeMap::new();
        let mut out = Vec::new();
        for name in union(&self.entries, &before.entries) {
            let now = self.entries.get(name).unwrap_or(&none);
            let old = before.entries.get(name).unwrap_or(&none);
            for key in union(now, old) {
                let (a, b) = (old.get(key), now.get(key));
                if a == b {
                    continue;
                }
                let mut row = BTreeMap::from([
                    ("name".to_owned(), J::str(name)),
                    ("key".to_owned(), J::str(key)),
                    ("before".to_owned(), a.cloned().unwrap_or(J::Null)),
                    ("after".to_owned(), b.cloned().unwrap_or(J::Null)),
                ]);
                if [a, b]
                    .iter()
                    .all(|v| v.is_some_and(|v| v.as_f64().is_some()))
                {
                    let last = key.rsplit('.').next().unwrap_or(key);
                    let full = compared(a, b, last, 0.0, &self.direction);
                    let trend = full.get("trend").cloned();
                    row.insert("trend".to_owned(), trend.unwrap_or(J::Null));
                }
                out.push(J::Obj(row));
            }
        }
        out
    }
}

/// The keys of both, sorted, each once.
fn union<'a, V>(a: &'a BTreeMap<String, V>, b: &'a BTreeMap<String, V>) -> Vec<&'a String> {
    let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// The value of `source` on `board`, in ohm or henry. `stop`: ends a long calculation early, with
/// an error.
pub fn value(
    board: &Board,
    cfg: &Config,
    source: &LiveSource,
    stop: &dyn Fn() -> bool,
) -> Result<f64, LayoutError> {
    match source {
        LiveSource::Trace(pads) => {
            // As the tool `dc` with 1 A into the first pad and the second one at 0 V.
            let port = |name: &str, pad: &String, current, voltage| DcPort {
                name: name.to_owned(),
                place: DcPlace::Pad(pad.clone()),
                current,
                voltage,
                resistance: None,
                line: 0,
            };
            let dc = DcConfig {
                sources: vec![port(&pads[0], &pads[0], Some(1.0), None)],
                sinks: vec![port(&pads[1], &pads[1], None, Some(0.0))],
                elements: Vec::new(),
                ..cfg.dc.clone()
            };
            let solved = dc::solve_until(board, &dc, None, stop)?;
            let source = solved.ports.iter().find(|p| p.source);
            Ok(source.map_or(f64::NAN, |p| p.voltage_v))
        }
        LiveSource::Loop(name) => {
            // Checked when the config was read.
            let found: Vec<_> = cfg.loops.iter().filter(|l| l.name == *name).collect();
            let out = loops::run(board, &found, None)?;
            let row = as_list(Some(&out.results)).first();
            // Before it is routed: straight lines through the pads.
            let routed = row.and_then(|r| r.get("routed"));
            let way = routed.filter(|w| **w != J::Null);
            let way = way.or_else(|| row?.get("placement"));
            let nh = way.and_then(|w| w.get("L_nH")?.as_f64());
            nh.map(|nh| nh * 1e-9).ok_or_else(|| {
                let what = format!("loop '{name}' is smaller than its track");
                LayoutError::input("E1424", what)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(values: &[(&str, &str, J)]) -> Checked {
        let mut entries: BTreeMap<String, BTreeMap<String, J>> = BTreeMap::new();
        for (name, key, v) in values {
            let row = entries.entry((*name).to_owned()).or_default();
            row.insert((*key).to_owned(), v.clone());
        }
        Checked {
            summary: J::Null,
            findings: Vec::new(),
            entries,
            direction: |_| Direction::Lower,
        }
    }

    #[test]
    fn only_crossings_needs_no_entries_in_the_config() {
        assert_eq!(configured(&Config::none()), ["crossings"]);
    }

    #[test]
    fn nested_values_get_dotted_keys_counted_from_one_and_null_is_left_out() {
        let v = J::obj([
            ("a", J::Arr(vec![J::Int(5), J::Null])),
            ("b", J::obj([("c", J::Bool(true))])),
        ]);
        let mut out = BTreeMap::new();
        singles(&v, String::new(), &mut out);
        let keys: Vec<&str> = out.keys().map(String::as_str).collect();
        assert_eq!(keys, ["a.1", "b.c"]);
    }

    #[test]
    fn equal_states_have_no_changes() {
        let a = checked(&[("x", "mm", J::Num(1.0))]);
        assert!(a.changed(&a.clone()).is_empty());
    }

    #[test]
    fn a_change_names_before_and_after_and_a_trend_only_for_two_numbers() {
        let before = checked(&[("x", "p.mm", J::Num(2.0)), ("x", "gone", J::Int(1))]);
        let now = checked(&[("x", "p.mm", J::Num(1.0)), ("y", "s", J::str("new"))]);
        let got = now.changed(&before);
        let text = |k: usize, key: &str| got[k].get(key).cloned();
        assert_eq!(got.len(), 3);
        // Sorted by entry, then key.
        assert_eq!(text(0, "key"), Some(J::str("gone")));
        assert_eq!(text(0, "after"), Some(J::Null));
        assert_eq!(text(0, "trend"), None);
        assert_eq!(text(1, "trend"), Some(J::str("better")));
        assert_eq!(text(2, "name"), Some(J::str("y")));
        assert_eq!(text(2, "before"), Some(J::Null));
    }
}
