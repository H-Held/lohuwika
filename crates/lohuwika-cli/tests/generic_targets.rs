// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#212: generic parts with user parameters against exact targets from closed
//! formulas. Parameter sets, targets and tolerances: `tests/oracle/generic_targets.json`;
//! formulas, derivations and the step-size rule: `tests/oracle/README.md`. Netlist
//! templates: `tests/data/generic_targets/`. Runs go through `lohuwika run --format bin`:
//! the CSV keeps only 10 digits, the binary table every bit.

#![allow(clippy::disallowed_methods)] // LoHuWiKa#009 R3: std maths only for independent reference values, not for engine input
use crate::support;

use std::f64::consts::PI;
use std::fs;
use std::sync::OnceLock;

use lohuwika_core::sim::circuit::pack::{digits_to_bits, Packer};
use serde_json::Value;
use support::{cli, Scratch, ROOT};

const ORACLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/oracle");
const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/generic_targets");

fn oracle() -> &'static Value {
    static O: OnceLock<Value> = OnceLock::new();
    O.get_or_init(|| {
        let text = fs::read_to_string(format!("{ORACLE}/generic_targets.json")).expect("oracle");
        serde_json::from_str(&text).expect("oracle JSON")
    })
}

fn num(v: &Value, key: &str) -> f64 {
    v[key]
        .as_f64()
        .unwrap_or_else(|| panic!("number '{key}' in {v}"))
}

fn rule(key: &str) -> f64 {
    num(&oracle()["rules"], key)
}

/// Parameter set: name and its numbers (overrides of the part).
struct Set {
    name: String,
    values: Vec<(String, f64)>,
}

impl Set {
    fn new(v: &Value) -> Self {
        let obj = v.as_object().expect("set object");
        let values = obj
            .iter()
            .filter_map(|(k, x)| x.as_f64().map(|x| (k.clone(), x)))
            .collect();
        let name = v["name"].as_str().expect("set name").to_owned();
        Self { name, values }
    }

    fn get(&self, key: &str) -> f64 {
        self.values
            .iter()
            .find(|(k, _)| k == key)
            .unwrap_or_else(|| panic!("{key} in set {}", self.name))
            .1
    }

    /// `name[a=1e5 b=2e0]`: set and its values, as the failure line shows them.
    fn label(&self) -> String {
        let v: Vec<String> = self
            .values
            .iter()
            .map(|(k, x)| format!("{k}={x:e}"))
            .collect();
        format!("{}[{}]", self.name, v.join(" "))
    }
}

/// Netlist values of a case: its numbers plus `reltol`, `abstol` of the rules.
fn case_values(case: &Value) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = case
        .as_object()
        .expect("case object")
        .iter()
        .filter_map(|(k, x)| x.as_f64().map(|x| (k.clone(), x)))
        .collect();
    out.push(("reltol".into(), rule("reltol")));
    out.push(("abstol".into(), rule("abstol")));
    out
}

/// R7: `Err` with the failure line when `got` is more than `limit` away from `want`.
fn check(
    part: &str,
    case: &str,
    set: &Set,
    t: f64,
    want: f64,
    got: f64,
    limit: f64,
) -> Result<(), String> {
    if (got - want).abs() <= limit {
        Ok(())
    } else {
        Err(format!(
            "TARGET: {part}: {case}: param={}, t={t:e}, want={want:e}, got={got:e}, limit={limit:e}",
            set.label()
        ))
    }
}

/// [`check`] of an operating point value within the relative DC limit of the rules.
fn dc_check(part: &str, case: &str, set: &Set, want: f64, got: f64) -> Result<(), String> {
    let limit = rule("dc_rel_limit") * want.abs();
    check(part, case, set, 0.0, want, got, limit)
}

/// Template `file` with every `{key}` replaced; fails on a placeholder left over.
fn fill(file: &str, values: &[(String, f64)]) -> String {
    let mut text = fs::read_to_string(format!("{DATA}/{file}")).expect("template");
    for (k, v) in values {
        text = text.replace(&format!("{{{k}}}"), &format!("{v:e}"));
    }
    assert!(!text.contains('{'), "placeholder left in {file}:\n{text}");
    text
}

/// Full-precision result of `lohuwika run --format bin`.
struct Bin {
    names: Vec<String>,
    rows: Vec<Vec<f64>>,
}

impl Bin {
    fn col(&self, name: &str) -> usize {
        self.names
            .iter()
            .position(|n| n == name)
            .unwrap_or_else(|| panic!("no column {name} in {:?}", self.names))
    }
}

/// Reader of the binary table, layout of docs/api/table-file.md.
fn read_bin(path: &str) -> Bin {
    let raw = fs::read(path).expect("bin file");
    assert_eq!(&raw[..8], b"LHWKTAB2");
    let word = |at: usize| u32::from_le_bytes(raw[at..at + 4].try_into().expect("u32"));
    let (columns, head, digits, extra) = (word(8), word(12), word(16), word(20));
    let (columns, head, extra) = (columns as usize, head as usize, extra as usize);
    let names = std::str::from_utf8(&raw[24..24 + head]).expect("header");
    let names: Vec<String> = names.trim_end().split(',').map(str::to_owned).collect();
    assert_eq!(names.len(), columns);
    let (mut at, mut values, mut packer) = (24 + head + extra, Vec::new(), Packer::default());
    loop {
        let (rows, bytes) = (word(at) as usize, word(at + 4) as usize);
        let block = &raw[at + 16..at + 16 + bytes];
        at += 16 + bytes;
        if rows == 0 {
            break;
        }
        let bits = digits_to_bits(digits);
        packer
            .unpack(block, rows, columns, bits, &mut values)
            .expect("block");
    }
    let rows = values.chunks(columns).map(<[f64]>::to_vec).collect();
    Bin { names, rows }
}

/// Run `netlist` with the shipped library; the run must succeed.
fn run(netlist: &str) -> Bin {
    let mut s = Scratch::new();
    let path = s.write("t.cir", netlist);
    let out = s.write("t.bin", "");
    let lib = format!("{ROOT}/library");
    let r = cli(&[
        "run",
        "--library",
        &lib,
        "--format",
        "bin",
        "-o",
        &out,
        &path,
    ]);
    assert_eq!(r.code, 0, "{}\n{netlist}", r.err);
    read_bin(&out)
}

/// Run template `file` with the numbers of `case`, the values of `set` and `extra`.
fn run_case(file: &str, case: &Value, set: &Set, extra: &[(String, f64)]) -> Bin {
    let mut values = case_values(case);
    values.extend(set.values.iter().cloned());
    values.extend_from_slice(extra);
    run(&fill(file, &values))
}

/// Values of the operating point (row t = 0) of `bin`.
fn op_row(bin: &Bin) -> &[f64] {
    let row = &bin.rows[0];
    assert_eq!(row[0], 0.0, "first row is the operating point");
    row
}

/// First-order step `y(t) = y_inf + k e^(-t/tau)` (README.md, "Step response").
#[derive(Clone, Copy)]
struct Step {
    y_inf: f64,
    k: f64,
    tau: f64,
}

impl Step {
    fn new(want: &Value) -> Self {
        Self {
            y_inf: num(want, "y_inf"),
            k: num(want, "k"),
            tau: num(want, "tau"),
        }
    }

    fn at(self, t: f64) -> f64 {
        self.y_inf + self.k * (-t / self.tau).exp()
    }

    /// Step-size rule (README.md, "Tolerances"): trapezoid sum, one backward-Euler step,
    /// `reltol |y| + abstol`; `h` largest step.
    fn limit(self, h: f64, t: f64, want: f64) -> f64 {
        let tau = self.tau;
        let trapezoid = h * h / 12.0 * (h / tau + 1.0 - (-t / tau).exp());
        let euler = h * h / 2.0;
        (trapezoid + euler) * self.k.abs() / (tau * tau)
            + rule("reltol") * want.abs()
            + rule("abstol")
    }
}

/// Run a step template for `set` with `stop = stop_in_tau tau`, `tmax = stop / points`
/// (true `tau`), compare `probe` at every row t > 0 with `step`. Returns the rows compared.
fn step_case(
    part: &str,
    file: &str,
    case: &Value,
    set: &Set,
    real: Step,
    step: Step,
    probe: &str,
) -> Result<usize, String> {
    let stop = rule("stop_in_tau") * real.tau;
    let h = stop / rule("points");
    let bin = run_case(
        file,
        case,
        set,
        &[("stop".into(), stop), ("tmax".into(), h)],
    );
    let p = bin.col(probe);
    let mut n = 0;
    for row in bin.rows.iter().filter(|r| r[0] > 0.0) {
        let (t, want) = (row[0], step.at(row[0]));
        check(
            part,
            file.trim_end_matches(".cir"),
            set,
            t,
            want,
            row[p],
            step.limit(h, t, want),
        )?;
        n += 1;
    }
    Ok(n)
}

/// `a` and `b` agree within the formula check of the rules.
fn same(a: f64, b: f64, what: &str) {
    let rel = rule("formula_check_rel");
    assert!(
        (a - b).abs() <= rel * a.abs().max(b.abs()),
        "{what}: formula {a:e}, oracle {b:e}"
    );
}

// ---- generic_opamp ----

fn opamp() -> &'static Value {
    &oracle()["opamp"]
}

fn opamp_sets() -> Vec<Set> {
    opamp()["sets"]
        .as_array()
        .expect("sets")
        .iter()
        .map(Set::new)
        .collect()
}

/// R1: `-(A0 Rf - r_out) / (A0 Rin + Rin + Rf + r_out) * Vin`, checked against the oracle.
fn inverting_want(set: &Set) -> f64 {
    let c = &opamp()["inverting"];
    let (a, r) = (set.get("a_ol"), set.get("r_out"));
    let (rin, rf) = (num(c, "rin"), num(c, "rf"));
    let f = -(a * rf - r) / (a * rin + rin + rf + r) * num(c, "vin");
    let want = num(&c["want"], &set.name);
    same(f, want, &format!("inverting {}", set.name));
    want
}

/// Output of the inverting amplifier at the operating point.
fn inverting_got(set: &Set) -> f64 {
    let bin = run_case("opamp_inverting.cir", &opamp()["inverting"], set, &[]);
    op_row(&bin)[bin.col("v(out)")]
}

fn inverting_check(set: &Set, want: f64, got: f64) -> Result<(), String> {
    dc_check("generic_opamp", "inverting_dc", set, want, got)
}

/// R2: buffer, `V_inf = Vin A0 / (1 + A0)`, `tau = A0 / ((1 + A0) 2 pi GBW)`.
fn buffer_want(set: &Set) -> Step {
    let c = &opamp()["buffer"];
    let a = set.get("a_ol");
    let step = Step::new(&c["want"][&set.name]);
    let y_inf = num(c, "vin") * a / (1.0 + a);
    same(y_inf, step.y_inf, "buffer y_inf");
    same(-y_inf, step.k, "buffer k");
    same(
        a / ((1.0 + a) * 2.0 * PI * set.get("gbw")),
        step.tau,
        "buffer tau",
    );
    step
}

fn buffer_case(set: &Set, step: Step) -> Result<usize, String> {
    let real = buffer_want(set);
    let c = &opamp()["buffer"];
    step_case(
        "generic_opamp",
        "opamp_buffer.cir",
        c,
        set,
        real,
        step,
        "v(out)",
    )
}

/// R3: rails minus headroom, checked against the oracle.
fn rail_want(set: &Set) -> (f64, f64) {
    let c = &opamp()["rail"];
    let w = &c["want"][&set.name];
    let h = set.get("v_headroom");
    same(num(c, "vpos") - h, num(w, "high"), "rail high");
    same(num(c, "vneg") + h, num(w, "low"), "rail low");
    (num(w, "high"), num(w, "low"))
}

/// Compare both outputs at every transient row t > 0 with `high`, `low`.
fn rail_case(set: &Set, high: f64, low: f64) -> Result<usize, String> {
    let bin = run_case("opamp_rail.cir", &opamp()["rail"], set, &[]);
    let (ph, pl) = (bin.col("v(high)"), bin.col("v(low)"));
    let limit = rule("rail_abs_limit");
    let mut n = 0;
    for row in bin.rows.iter().filter(|r| r[0] > 0.0) {
        check(
            "generic_opamp",
            "rail_high",
            set,
            row[0],
            high,
            row[ph],
            limit,
        )?;
        check(
            "generic_opamp",
            "rail_low",
            set,
            row[0],
            low,
            row[pl],
            limit,
        )?;
        n += 1;
    }
    assert!(n > 0, "no transient rows");
    Ok(n)
}

/// The failure line has every field of R7.
fn assert_target_line(err: &str, part: &str) {
    assert!(err.starts_with(&format!("TARGET: {part}: ")), "{err}");
    for field in ["param=", ", t=", ", want=", ", got=", ", limit="] {
        assert!(err.contains(field), "no {field} in {err}");
    }
}

#[test]
fn opamp_inverting_dc() {
    for set in opamp_sets() {
        let want = inverting_want(&set);
        let got = inverting_got(&set);
        inverting_check(&set, want, got).unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test]
fn opamp_target_detects_wrong_gain() {
    for set in opamp_sets() {
        let want = inverting_want(&set);
        let got = inverting_got(&set) * rule("wrong_result_factor");
        let err = inverting_check(&set, want, got).expect_err("wrong gain accepted");
        assert_target_line(&err, "generic_opamp");
        assert!(err.contains(&format!("param={}", set.label())), "{err}");
        assert!(err.contains("inverting_dc"), "{err}");
    }
}

#[test]
fn opamp_buffer_step() {
    for set in opamp_sets() {
        let n = buffer_case(&set, buffer_want(&set)).unwrap_or_else(|e| panic!("{e}"));
        assert!(n as f64 >= rule("min_points"), "{}: {n} points", set.name);
    }
}

#[test]
fn opamp_step_detects_wrong_tau() {
    for set in opamp_sets() {
        let mut step = buffer_want(&set);
        step.tau *= rule("wrong_tau_factor");
        let err = buffer_case(&set, step).expect_err("wrong tau accepted");
        assert_target_line(&err, "generic_opamp");
    }
}

#[test]
fn opamp_rail_limit() {
    for set in opamp_sets() {
        let (high, low) = rail_want(&set);
        rail_case(&set, high, low).unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test]
fn opamp_rail_detects_missing_headroom() {
    let c = &opamp()["rail"];
    let sets: Vec<Set> = opamp_sets()
        .into_iter()
        .filter(|s| s.get("v_headroom") > 0.0)
        .collect();
    assert!(sets.len() >= 3, "sets with headroom");
    for set in sets {
        let (_, low) = rail_want(&set);
        let err = rail_case(&set, num(c, "vpos"), low).expect_err("rail without headroom");
        assert_target_line(&err, "generic_opamp");
        assert!(err.contains("rail_high"), "{err}");
        let (high, _) = rail_want(&set);
        let err = rail_case(&set, high, num(c, "vneg")).expect_err("rail without headroom");
        assert!(err.contains("rail_low"), "{err}");
    }
}

/// R4: at least 3 sets that differ in A0, GBW and headroom; each engine result meets only
/// the target of its own set.
#[test]
fn opamp_parameter_sets() {
    let sets = opamp_sets();
    assert!(sets.len() >= 3);
    for key in ["a_ol", "gbw", "v_headroom"] {
        let mut v: Vec<f64> = sets.iter().map(|s| s.get(key)).collect();
        v.sort_by(f64::total_cmp);
        v.dedup();
        assert!(v.len() >= 3, "{key} takes {v:?}");
    }
    for set in &sets {
        let got = inverting_got(set);
        for other in &sets {
            let r = inverting_check(set, inverting_want(other), got);
            if other.name == set.name {
                r.unwrap_or_else(|e| panic!("{e}"));
            } else {
                let err = r.expect_err("target of another set accepted");
                assert_target_line(&err, "generic_opamp");
            }
        }
    }
}

/// Run that must fail: exit 1, nothing on standard output, exactly `err` (path as `t.cir`).
fn expect_error(netlist: &str, err: &str) {
    let mut s = Scratch::new();
    let path = s.write("t.cir", netlist);
    let lib = format!("{ROOT}/library");
    let r = cli(&["run", "--library", &lib, &path]);
    assert_eq!(r.err.replace(&path, "t.cir"), format!("{err}\n"), "stderr");
    assert_eq!(r.code, 1, "exit code");
    assert!(r.out.is_empty(), "no result expected: {}", r.out);
}

/// Inverting netlist of the first set with `old` replaced by `new` in the instance line;
/// returns netlist and the line number of the instance.
fn inverting_variant(old: &str, new: &str) -> (String, usize) {
    let set = &opamp_sets()[0];
    let mut values = case_values(&opamp()["inverting"]);
    values.extend(set.values.iter().cloned());
    let text = fill("opamp_inverting.cir", &values);
    let line = text
        .lines()
        .position(|l| l.starts_with("X1 "))
        .expect("instance")
        + 1;
    assert!(text.contains(old), "{old}");
    (text.replacen(old, new, 1), line)
}

#[test]
fn opamp_unknown_override() {
    let (text, line) = inverting_variant(" gbw=", " gbw_typo=");
    expect_error(
        &text,
        &format!(
            "t.cir:{line}:1: error[E0201]: unknown parameter 'gbw_typo' for part 'generic_opamp'"
        ),
    );
}

/// The limit set sits on the minimum of `a_ol` and `gbw`; half of it is rejected with the
/// existing E0202 text.
#[test]
fn opamp_parameter_below_minimum() {
    let limit = opamp_sets()
        .into_iter()
        .find(|s| s.name.ends_with("_limit"))
        .expect("limit set");
    let first = &opamp_sets()[0];
    for key in ["a_ol", "gbw"] {
        let (min, half) = (limit.get(key), limit.get(key) / 2.0);
        let old = format!(" {key}={:e}", first.get(key));
        let (text, line) = inverting_variant(&old, &format!(" {key}={half:e}"));
        expect_error(
            &text,
            &format!(
                "t.cir:{line}:1: error[E0202]: parameter '{key}' = {half} outside [{min}, inf]"
            ),
        );
    }
}

// ---- other generic parts (R5) ----

fn part_sets(case: &str) -> Vec<(Set, Value)> {
    oracle()[case]["sets"]
        .as_array()
        .expect("sets")
        .iter()
        .map(|v| (Set::new(v), v["want"].clone()))
        .collect()
}

/// Divider: `V R2 / (R1 + R2)`.
fn divider_want(set: &Set, want: &Value) -> f64 {
    let (r1, r2) = (set.get("r1"), set.get("r2"));
    let w = want.as_f64().expect("want");
    same(
        num(&oracle()["resistor_divider"], "v") * r2 / (r1 + r2),
        w,
        "divider",
    );
    w
}

/// Switch: `I r_on` closed, `I r_off` open.
fn switch_want(set: &Set, want: &Value) -> (f64, f64) {
    let i = num(&oracle()["switch_states"], "i");
    same(i * set.get("r_on"), num(want, "on"), "switch on");
    same(i * set.get("r_off"), num(want, "off"), "switch off");
    (num(want, "on"), num(want, "off"))
}

/// Step targets of the R5 transient cases, checked against their formulas.
fn part_step(case: &str, set: &Set, want: &Value) -> Step {
    let c = &oracle()[case];
    let step = Step::new(want);
    let (v, rs) = (num(c, "v"), num(c, "rs"));
    let (y_inf, k, tau) = match case {
        "inductor_step" => {
            let r = rs + set.get("dcr");
            (
                v * set.get("dcr") / r,
                v * rs / r,
                set.get("inductance") / r,
            )
        }
        "capacitor_esr_step" => {
            let r = rs + set.get("esr");
            (v, -v * rs / r, r * set.get("capacitance"))
        }
        "capacitor_initial" => (v, set.get("v_initial") - v, rs * set.get("capacitance")),
        _ => panic!("no step case {case}"),
    };
    same(y_inf, step.y_inf, case);
    same(k, step.k, case);
    same(tau, step.tau, case);
    step
}

const STEP_CASES: [(&str, &str, &str, &str); 3] = [
    (
        "generic_inductor",
        "inductor_step",
        "inductor_step.cir",
        "v(p)",
    ),
    (
        "generic_capacitor",
        "capacitor_esr_step",
        "capacitor_esr_step.cir",
        "v(p)",
    ),
    (
        "generic_capacitor",
        "capacitor_initial",
        "capacitor_initial.cir",
        "v(p)",
    ),
];

fn divider_got(set: &Set) -> f64 {
    let bin = run_case(
        "resistor_divider.cir",
        &oracle()["resistor_divider"],
        set,
        &[],
    );
    op_row(&bin)[bin.col("v(mid)")]
}

fn switch_got(set: &Set) -> (f64, f64) {
    let bin = run_case("switch_states.cir", &oracle()["switch_states"], set, &[]);
    let row = op_row(&bin);
    (row[bin.col("v(on)")], row[bin.col("v(off)")])
}

/// R5: README of the oracle lists every part and case with its formula.
#[test]
fn oracle_readme_lists_every_part() {
    let text = fs::read_to_string(format!("{ORACLE}/README.md")).expect("README");
    let mut parts = vec!["generic_opamp", "generic_resistor", "generic_switch"];
    parts.extend(STEP_CASES.iter().map(|c| c.0));
    for p in parts {
        assert!(text.contains(&format!("`{p}`")), "README misses {p}");
    }
    for case in oracle().as_object().expect("oracle").keys() {
        if case != "rules" {
            assert!(
                text.contains(&format!("`{case}`")),
                "README misses case {case}"
            );
        }
    }
}

/// Float literals of Rust `text` outside comments, as `line: literal`. Allowed: the
/// formula constants 0, 1, 2 and 12 of the formulas and of the step-size rule.
fn number_literals(text: &str) -> Vec<String> {
    let allowed = ["0.0", "1.0", "2.0", "12.0"];
    let mut found = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("").replace("..", " ");
        for word in code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_')) {
            let starts = word.chars().next().is_some_and(|c| c.is_ascii_digit());
            let float = word.contains('.') || word.contains('e');
            if starts && float && !allowed.contains(&word) {
                found.push(format!("{}: {word}", n + 1));
            }
        }
    }
    found
}

/// C12: no target or limit number in this file; numbers come from the oracle.
#[test]
fn no_target_literals_in_test_code() {
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/generic_targets.rs");
    let text = fs::read_to_string(own).expect("own source");
    assert_eq!(
        number_literals(&text),
        Vec::<String>::new(),
        "number literals"
    );
}

/// C12 negative: a target, a limit and a factor written into code are found.
#[test]
fn literal_check_finds_numbers_in_code() {
    // Built from pieces, so this file itself holds no such literal.
    let (target, limit, factor) = (
        ["4", ".9994"].concat(),
        ["1", "e-9"].concat(),
        ["1", ".001"].concat(),
    );
    let code = format!(
        "let ok = 2.0 * x[0..3];\nlet want = -{target};\nlet limit = {limit}; // 7.5\nlet f = {factor};"
    );
    assert_eq!(
        number_literals(&code),
        [
            format!("2: {target}"),
            format!("3: {}", &limit[..2]),
            format!("4: {factor}")
        ],
        "literals in code"
    );
}

mod speed_medium {
    use super::*;

    #[test]
    fn other_generic_parts() {
        for (set, want) in part_sets("resistor_divider") {
            let w = divider_want(&set, &want);
            let got = divider_got(&set);
            dc_check("generic_resistor", "divider", &set, w, got).unwrap_or_else(|e| panic!("{e}"));
        }
        for (set, want) in part_sets("switch_states") {
            let (on, off) = switch_want(&set, &want);
            let (g_on, g_off) = switch_got(&set);
            dc_check("generic_switch", "closed", &set, on, g_on).unwrap_or_else(|e| panic!("{e}"));
            dc_check("generic_switch", "open", &set, off, g_off).unwrap_or_else(|e| panic!("{e}"));
        }
        for (part, case, file, probe) in STEP_CASES {
            for (set, want) in part_sets(case) {
                let step = part_step(case, &set, &want);
                let c = &oracle()[case];
                let n = step_case(part, file, c, &set, step, step, probe)
                    .unwrap_or_else(|e| panic!("{e}"));
                assert!(
                    n as f64 >= rule("min_points"),
                    "{case} {}: {n} points",
                    set.name
                );
            }
        }
    }

    #[test]
    fn other_parts_detect_wrong_target() {
        let wrong = rule("wrong_result_factor");
        let dividers = part_sets("resistor_divider");
        for (set, want) in &dividers {
            let got = divider_got(set);
            let err = dc_check(
                "generic_resistor",
                "divider",
                set,
                divider_want(set, want),
                got * wrong,
            )
            .expect_err("wrong divider accepted");
            assert_target_line(&err, "generic_resistor");
            for (other, w) in dividers.iter().filter(|(o, _)| o.name != set.name) {
                let r = dc_check(
                    "generic_resistor",
                    "divider",
                    other,
                    divider_want(other, w),
                    got,
                );
                r.expect_err("target of another set accepted");
            }
        }
        for (set, want) in part_sets("switch_states") {
            let (on, off) = switch_want(&set, &want);
            let (g_on, g_off) = switch_got(&set);
            let err = dc_check("generic_switch", "closed", &set, on, g_on * wrong).expect_err("on");
            assert_target_line(&err, "generic_switch");
            let err =
                dc_check("generic_switch", "open", &set, off, g_off * wrong).expect_err("off");
            assert_target_line(&err, "generic_switch");
            // Closed and open swapped: r_on and r_off must both reach the result.
            dc_check("generic_switch", "closed", &set, off, g_on).expect_err("swapped");
        }
        for (part, case, file, probe) in STEP_CASES {
            for (set, want) in part_sets(case) {
                let real = part_step(case, &set, &want);
                let mut step = real;
                step.tau *= rule("wrong_tau_factor");
                let c = &oracle()[case];
                let err = step_case(part, file, c, &set, real, step, probe)
                    .expect_err("wrong tau accepted");
                assert_target_line(&err, part);
            }
        }
    }
}
