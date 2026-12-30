// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Conservation laws and closed equations for the runs of the shipped parts at the limits of
//! their parameters. Powers come from the voltages and currents of the pins and from the
//! parameters, not from the power signals of the model.

use std::fs;

use super::support::{cli, unique_temp_dir, Scratch, Table, ROOT};

/// The rule that a run violates, with the numbers.
pub type Checked = Result<(), String>;

/// Current that the solver leaves open at a node, in A: its operating point has a conductance
/// of up to 1 pS and an absolute tolerance of some pA.
pub const OPEN: f64 = 2e-11;

/// Probes of the pin currents of `X1`: `i(x1.<pin>)`, positive into the part.
pub fn probes(pins: &[&str]) -> String {
    let list: Vec<String> = pins.iter().map(|p| format!("i(X1.{p})")).collect();
    format!(".probe {}", list.join(" "))
}

/// Current into the pin `pin` of `X1`.
pub fn into<'a>(t: &'a Table, pin: &str) -> &'a [f64] {
    t.col(&format!("i(x1.{pin})"))
}

/// Voltage of the node `node` inside of `X1`.
pub fn inner<'a>(t: &'a Table, node: &str) -> &'a [f64] {
    t.col(&format!("v(x1.{node})"))
}

pub fn square(x: f64) -> f64 {
    x * x
}

/// Every row fulfils `ok`.
pub fn every_row(t: &Table, what: &str, ok: impl Fn(usize) -> bool) -> Checked {
    let time = t.col("time");
    match (0..time.len()).find(|&k| !ok(k)) {
        Some(k) => Err(format!("{what} at {} s", time[k])),
        None => Ok(()),
    }
}

/// The currents into `pins` add up to 0 in every row, within `limit` of the largest current of the
/// run and within `open` A.
pub fn kcl(t: &Table, pins: &[&str], limit: f64, open: f64) -> Checked {
    let columns: Vec<&[f64]> = pins.iter().map(|p| into(t, p)).collect();
    let largest = columns
        .iter()
        .copied()
        .flatten()
        .fold(0.0f64, |a, i| a.max(i.abs()));
    let sum = |k: usize| columns.iter().map(|c| c[k]).sum::<f64>();
    let rows = 0..t.col("time").len();
    let k = rows
        .max_by(|a, b| sum(*a).abs().total_cmp(&sum(*b).abs()))
        .expect("row");
    if sum(k).abs() <= limit * largest + open {
        return Ok(());
    }
    Err(format!(
        "KCL of {pins:?}: {:e} A of {largest:e} A open at {} s",
        sum(k),
        t.col("time")[k]
    ))
}

/// The `terms` add up to 0 within `limit` of the largest and `floor`.
pub fn closes(what: &str, terms: &[(&str, f64)], limit: f64, floor: f64) -> Checked {
    let sum: f64 = terms.iter().map(|(_, x)| x).sum();
    let largest = terms.iter().map(|(_, x)| x.abs()).fold(0.0, f64::max);
    if sum.abs() <= limit * largest + floor {
        return Ok(());
    }
    Err(format!("{what}: {sum:e} missing of {terms:?}"))
}

/// Powers in W and the stored energy in J of a run, each as a function of the row.
pub struct Flow<'a> {
    pub taken: &'a dyn Fn(usize) -> f64,
    pub given: &'a dyn Fn(usize) -> f64,
    pub stored: &'a dyn Fn(usize) -> f64,
}

/// From the first row to every other one the energy taken is the energy given and the rise of the
/// stored energy, within `limit` of the largest energy of the run, within `floor` J and within the
/// digits of the result file (10) for the stored energy.
pub fn energy(what: &str, t: &Table, flow: &Flow, limit: f64, floor: f64) -> Checked {
    let time = t.col("time");
    let (mut taken, mut given, mut largest) = (0.0f64, 0.0f64, 0.0f64);
    let (mut open, mut at) = (0.0f64, 0);
    let digits = 1e-9 * (0..time.len()).fold(0.0f64, |a, k| a.max((flow.stored)(k).abs()));
    let floor = floor + digits;
    for k in 1..time.len() {
        let half = (time[k] - time[k - 1]) / 2.0;
        taken += half * ((flow.taken)(k) + (flow.taken)(k - 1));
        given += half * ((flow.given)(k) + (flow.given)(k - 1));
        let stored = (flow.stored)(k) - (flow.stored)(0);
        largest = [taken, given, stored]
            .iter()
            .fold(largest, |a, x| a.max(x.abs()));
        let rest = taken - given - stored;
        if rest.is_nan() || rest.abs() > open.abs() {
            (open, at) = (rest, k);
        }
    }
    if open.abs() <= limit * largest + floor {
        return Ok(());
    }
    Err(format!(
        "{what}: {open:e} J of {largest:e} J open at {} s",
        time[at]
    ))
}

/// Run of `body` with a library that holds only the part `file` with `new` in place of `old`.
pub fn broken(file: &str, old: &str, new: &str, body: &str) -> Table {
    let dir = unique_temp_dir("lohuwika-broken-part");
    fs::create_dir_all(dir.join("data")).expect("folder");
    let source = format!("{ROOT}/library/parts/{file}");
    let text = fs::read_to_string(&source).expect("part");
    assert_eq!(text.matches(old).count(), 1, "{old}");
    let curves = text.lines().filter_map(|l| l.strip_prefix("file = \""));
    for curve in curves.filter_map(|l| l.strip_suffix('"')) {
        let folder = source.rsplit_once('/').expect("folder").0;
        fs::copy(format!("{folder}/{curve}"), dir.join(curve)).expect("curve");
    }
    fs::write(dir.join("part.toml"), text.replace(old, new)).expect("part");
    let manifest =
        "format_version = \"0.2\"\n\n[library]\nname = \"broken\"\nversion = \"0.1.0\"\n\
                    description = \"Broken.\"\nlicense = \"CC-BY-4.0\"\nauthors = [\"A\"]\n\
                    parts = [\"part.toml\"]\n";
    fs::write(dir.join("library.toml"), manifest).expect("manifest");
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
    let r = cli(&["run", "--library", &dir.to_string_lossy(), &path]);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{body}");
    Table::parse(&r.out)
}

/// `run` violates the rule whose text starts with `rule`.
#[track_caller]
pub fn detected(run: Checked, rule: &str) {
    let text = run.expect_err("the wrong part is not detected");
    assert!(text.starts_with(rule), "{text}");
}

/// Power into the pins of `X1` in each row; `(<pin>, <node>)`, pins at ground are left out.
pub fn power_in(t: &Table, pins: &[(&str, &str)]) -> Vec<f64> {
    let mut sum = vec![0.0; t.col("time").len()];
    for (pin, node) in pins {
        let volts = t.col(&format!("v({node})"));
        for (s, (i, v)) in sum.iter_mut().zip(into(t, pin).iter().zip(volts)) {
            *s += i * v;
        }
    }
    sum
}
