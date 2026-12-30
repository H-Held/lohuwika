// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#221: power MOSFET model VDMOS. Netlists, ngspice reference (`gen_ngspice.py`) and
//! limits of the requirements in `data/vdmos/`.

mod support;

use std::time::Instant;

use support::{broken_links, cli, repo_doc, Run, Scratch, Table};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/vdmos");

/// Conductance across every nonlinear branch, in the engine and in ngspice.
const GMIN: f64 = 1e-12;
/// Conductance from every node to ground in an operating point (docs/api/operating-point.md).
const NODE: f64 = 1e-12;
/// Thermal voltage of the engine at 27 degC.
const VT: f64 = 0.02585;

fn file(name: &str) -> String {
    std::fs::read_to_string(format!("{DIR}/{name}")).expect("test data")
}

/// A limit of `limits.txt`.
fn limit(name: &str) -> f64 {
    file("limits.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| l.strip_prefix(name)?.strip_prefix(' ')?.trim().parse().ok())
        .unwrap_or_else(|| panic!("limit {name}"))
}

/// The ngspice run of `<name>.cir`.
fn reference(name: &str) -> Table {
    let text = file(&format!("{name}.ngspice.csv"));
    let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    Table::parse(&lines.join("\n"))
}

/// `run` of `text`; the file is `t.cir` in the messages.
fn run(text: &str) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let mut r = cli(&["run", f.as_str()]);
    r.err = r.err.replace(&f, "t.cir").replace('\\', "/");
    r
}

/// Table of a run without any message.
fn table(text: &str) -> Table {
    let r = run(text);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{text}");
    Table::parse(&r.out)
}

/// `text` with `from` replaced by `to`, which must occur once.
fn with(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replace(from, to)
}

/// `got` is within `rel` of `want`; false for NaN.
fn near(got: f64, want: f64, rel: f64) -> bool {
    (got - want).abs() <= rel * want.abs()
}

/// Points where the drain current misses the ngspice curve `name`.
fn curve_misses(t: &Table, name: &str) -> Vec<String> {
    let want = reference(name);
    let (got, want, vd) = (t.col("i(vd)"), want.col("i(vd)"), want.col("v(d)"));
    assert_eq!(got.len(), want.len(), "number of points of {name}");
    assert!(want.len() > 20);
    (0..want.len())
        .filter(|&k| !near(got[k], want[k], limit("dc")))
        .map(|k| format!("{name} {k} at {}: {:e} for {:e}", vd[k], got[k], want[k]))
        .collect()
}

#[test]
fn dc_curves_equal_ngspice() {
    // C3: Id(Vds) for 3 Vgs, Id(Vgs), and a P-channel in both directions with all parameters.
    for name in ["output", "transfer", "output_p"] {
        let t = table(&file(&format!("{name}.cir")));
        assert_eq!(curve_misses(&t, name), Vec::<String>::new());
    }
}

#[test]
fn dc_curves_with_kp_off_by_1_percent_are_rejected() {
    // C4.
    for (name, from, to) in [
        ("output", "kp=60", "kp=60.6"),
        ("transfer", "kp=60", "kp=60.6"),
        ("output_p", "kp=12", "kp=12.12"),
    ] {
        let t = table(&with(&file(&format!("{name}.cir")), from, to));
        let misses = curve_misses(&t, name);
        assert!(2 * misses.len() > t.col("i(vd)").len(), "{misses:?}");
    }
}

/// Time when the column `name` first reaches `level`.
fn reaches(t: &Table, name: &str, level: f64) -> f64 {
    let (time, v) = (t.col("time"), t.col(name));
    let k = (1..v.len())
        .find(|&k| v[k] >= level)
        .unwrap_or_else(|| panic!("{name} never reaches {level}"));
    time[k - 1] + (level - v[k - 1]) * (time[k] - time[k - 1]) / (v[k] - v[k - 1])
}

/// Gate current of `gate_charge.cir` and its start.
const GATE_AMPS: f64 = 1e-3;
const GATE_START: f64 = 1e-6;

/// Charge into the gate up to 10 V.
fn total_charge(t: &Table) -> f64 {
    GATE_AMPS * (reaches(t, "v(g)", 10.0) - GATE_START)
}

/// Time in which the drain falls from 90 % to 10 % of the supply: the Miller plateau.
fn plateau(t: &Table) -> f64 {
    let (time, v) = (t.col("time"), t.col("v(d)"));
    let below = |level: f64| time[v.iter().position(|&x| x < level).expect("drain falls")];
    below(4.8) - below(43.2)
}

#[test]
fn gate_charge_equals_ngspice() {
    // C5.
    let (t, want) = (table(&file("gate_charge.cir")), reference("gate_charge"));
    let (got, want_q) = (total_charge(&t), total_charge(&want));
    let rel = limit("gate_charge");
    assert!(near(got, want_q, rel), "{got:e} for {want_q:e}");
    // The plateau: the gate moves slower than 1/3 of the speed after it.
    let slope = |a: f64, b: f64| (b - a) / (reaches(&t, "v(g)", b) - reaches(&t, "v(g)", a));
    let level = {
        let time = t.col("time");
        let k = t
            .col("v(d)")
            .iter()
            .position(|&x| x < 10.0)
            .expect("drain falls");
        t.at("v(g)", time[k])
    };
    assert!((2.2..3.0).contains(&level), "{level}");
    assert!(3.0 * slope(level - 0.02, level + 0.02) < slope(6.0, 9.0));
    // Negative: 2 nC more in `cgs` is seen.
    let more = with(&file("gate_charge.cir"), "cgs=1.5n", "cgs=1.7n");
    let got = total_charge(&table(&more));
    assert!(!near(got, want_q, rel), "{got:e} for {want_q:e}");
}

#[test]
fn gate_charge_plateau_of_a_constant_cgd_differs() {
    // C6.
    let text = file("gate_charge.cir");
    let nonlinear = plateau(&table(&text));
    // It takes longer: 1.2 nF over 48 V are 58 nC.
    let text = with(&text, ".tran 50n 35u", ".tran 50n 90u");
    let linear = plateau(&table(&with(&text, "cgdmin=20p", "cgdmin=1.2n")));
    let more = limit("linear_plateau");
    assert!(!near(linear, nonlinear, more), "{linear:e} {nonlinear:e}");
    // The plateau itself is the one of ngspice.
    let want = plateau(&reference("gate_charge"));
    assert!(
        near(nonlinear, want, limit("gate_charge")),
        "{nonlinear:e} {want:e}"
    );
}

/// Value `name` of an operating point. A notice about the way to it is no error.
fn op_value(text: &str, name: &str) -> f64 {
    let r = run(text);
    let notice = "notice: op converged with pseudo-transient continuation\n";
    assert_eq!(r.code, 0, "{text}{}", r.err);
    assert!(r.err.is_empty() || r.err == notice, "{text}{}", r.err);
    let line = r
        .out
        .lines()
        .find_map(|l| l.strip_prefix(name)?.strip_prefix(','));
    let value = line.and_then(|l| l.split(',').next()).expect("value");
    value.parse().expect("number")
}

/// Netlist with the source `source` at the drain, gate and source grounded.
fn reverse(source: &str, parameters: &str) -> String {
    format!(
        "t\n{source}\nM1 d 0 0 nfet\n.model nfet VDMOS({parameters})\n\
         .options reltol=1e-12 abstol=1e-15\n.op\n.end\n"
    )
}

#[test]
fn body_diode_follows_the_diode_equation() {
    // C7 and C14. The channel is off: `vto` is high.
    let rel = limit("body_diode");
    for volts in [0.35, 0.55, 0.75, 0.9] {
        let text = reverse(&format!("V1 d 0 -{volts}"), "vto=50 is=2p n=1.05 rb=2m");
        let amps = op_value(&text, "i(v1)");
        assert!(amps > 5e-7, "{amps}");
        // Diode with GMIN behind `rb`; `rds` = 1e15 Ohm and the conductance of the node.
        let equation = |is: f64, rb: f64| {
            let v = volts - rb * amps;
            is * (lohuwika_math::exp(v / (1.05 * VT)) - 1.0) + GMIN * v + (1e-15 + NODE) * volts
        };
        let got = equation(2e-12, 2e-3);
        assert!(near(got, amps, rel), "{got:e} for {amps:e} at {volts} V");
        assert!(!near(equation(2e-11, 2e-3), amps, rel), "is x 10 passes");
        assert!(!near(equation(2e-12, 0.0), amps, rel), "rb = 0 passes");
    }
}

#[test]
fn body_diode_breaks_down_at_bv() {
    // `ibv` into the drain at `bv`, for both types.
    for (sign, kind) in [(1.0, "nchan"), (-1.0, "pchan")] {
        let at = |amps: f64, model: &str| {
            let source = format!("I1 0 d {:e}", amps * sign);
            op_value(&reverse(&source, &format!("{kind} {model}")), "v(d)")
        };
        let v = at(1e-3, "bv=60 ibv=1m");
        assert!(near(v, 60.0 * sign, 1e-4), "{v}");
        // Negative: another `bv` gives another voltage.
        let v = at(1e-3, "bv=50 ibv=1m");
        assert!(near(v, 50.0 * sign, 1e-4), "{v}");
        // The other direction conducts at once.
        let v = at(-1e-3, "bv=60 ibv=1m");
        assert!(near(v, -0.655 * sign, 0.01), "{v}");
    }
}

/// Drain current at 48 V less `GMIN Vds`.
fn leakage(t: &Table) -> Vec<f64> {
    let gmin = GMIN * 48.0;
    t.col("i(vd)").iter().map(|i| -i - gmin).collect()
}

/// Steps of ln(Id) between the points from 1 V to 2 V, without the current at 0 V.
fn slopes(amps: &[f64]) -> Vec<f64> {
    let own: Vec<f64> = amps[10..=20]
        .iter()
        .map(|i| lohuwika_math::ln(i - amps[0]))
        .collect();
    own.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
fn leakage_equals_ngspice() {
    // C8.
    let rel = limit("leakage");
    let got = leakage(&table(&file("leakage.cir")));
    let want = leakage(&reference("leakage"));
    assert_eq!((got.len(), want.len()), (23, 23));
    for (k, (g, w)) in got.iter().zip(&want).enumerate() {
        assert!(near(*g, *w, rel), "point {k}: {g:e} for {w:e}");
    }
    for (g, w) in slopes(&got).iter().zip(slopes(&want)) {
        assert!(near(*g, w, rel), "slope {g} for {w}");
    }
    // Negative: another slope of the weak inversion is seen.
    let other = with(&file("leakage.cir"), "ksubthres=0.12", "ksubthres=0.13");
    let got = leakage(&table(&other));
    let differ = |(g, w): (&f64, f64)| !near(*g, w, rel);
    assert!(slopes(&got).iter().zip(slopes(&want)).all(differ));
}

#[test]
fn leakage_without_rds_is_small() {
    // C15.
    let text = file("leakage.cir");
    let (with_rds, without) = (
        -table(&text).col("i(vd)")[0],
        -table(&with(&text, " rds=1Meg", "")).col("i(vd)")[0],
    );
    let ratio = with_rds / without;
    assert!(ratio >= limit("shunt_ratio"), "{with_rds:e} {without:e}");
}

/// The run goes to the `.tran` stop time.
fn check_end(t: &Table, stop: f64) -> Result<(), String> {
    match t.col("time").last() {
        Some(&end) if near(end, stop, 1e-9) => Ok(()),
        end => Err(format!("ends at {end:?}, not at {stop}")),
    }
}

/// 2.9 s, median of 3 runs on a laptop.
mod speed_medium {
    use super::*;

    #[test]
    fn switching_80khz_runs_to_the_end() {
        // C9.
        let start = Instant::now();
        let t = table(&file("switching.cir"));
        let seconds = start.elapsed().as_secs_f64();
        assert!(seconds < limit("switching_seconds"), "{seconds} s");
        assert_eq!(check_end(&t, 125e-6), Ok(()));
        // It switches: the drain reaches the supply and falls to a fraction of a volt, and the load
        // current stays between the two ends of the last periods.
        let last: Vec<usize> = (0..t.col("time").len())
            .filter(|&k| t.col("time")[k] > 112.5e-6)
            .collect();
        let range = |name: &str| {
            let v = t.col(name);
            last.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &k| {
                (lo.min(v[k]), hi.max(v[k]))
            })
        };
        let (low, high) = range("v(sw)");
        assert!(low < 0.5 && high > 24.0 && high < 60.0, "{low} {high}");
        let (low, high) = range("i(ll)");
        assert!(low > 1.0 && high < 4.0 && high - low > 0.3, "{low} {high}");
    }
}

#[test]
fn switching_80khz_check_finds_an_early_end() {
    // C16.
    let text = with(&file("switching.cir"), ".tran 10n 125u", ".tran 10n 12.5u");
    let t = table(&text);
    assert!(check_end(&t, 12.5e-6).is_ok());
    let error = check_end(&t, 125e-6).expect_err("ends early");
    assert!(error.starts_with("ends at Some(1.25"), "{error}");
}

/// `.op` of a VDMOS with the model `parameters` and the words `more` after the model name.
fn small(nodes: &str, parameters: &str, more: &str) -> String {
    format!(
        "t\nV1 d 0 10\nV2 g 0 5\nM1 {nodes} nfet{more}\n.model nfet VDMOS({parameters})\n.op\n.end\n"
    )
}

#[test]
fn full_model_runs() {
    // C1: every parameter, flags, four nodes with the bulk at the source.
    let all = "nchan vto=2 kp=20 lambda=0.01 theta=0.01 ksubthres=0.1 subshift=0.01 mtriode=0.9 \
               rd=10m rs=5m rg=2 rb=5m rds=1e7 cgdmin=10p cgdmax=1n a=0.5 cgs=1n is=1p n=1.1 \
               bv=60 ibv=1u nbv=2 cjo=1n vj=0.7 m=0.4 fc=0.5 tt=10n";
    for nodes in ["d g 0", "d g 0 0"] {
        let r = run(&small(nodes, all, ""));
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        for node in ["drain", "gate", "source", "body_diode"] {
            assert!(r.out.contains(&format!("v(m1#{node}),")), "{}", r.out);
        }
    }
    // Defaults of ngspice 46: kp = 20, vto = 3; P-channel kp = 10, vto = -3.
    let current = |text: &str| op_value(text, "i(v1)");
    assert!(near(current(&small("d g 0", "", "")), -40.0, 1e-6));
    let p = small("d g 0", "pchan", "").replace("0 10\n", "0 -10\n");
    assert!(near(current(&p.replace("0 5\n", "0 -5\n")), 20.0, 1e-6));
}

#[test]
fn wrong_models_are_refused() {
    // C2, C10, C11 and the edges next to them.
    let model = "m1: model parameter";
    for (parameters, want) in [
        (
            "foo=1",
            format!("{model} 'foo' of model 'nfet' is not supported"),
        ),
        (
            "cgdmin=2n cgdmax=1n",
            "E0540: VDMOS nfet: cgdmin > cgdmax".to_owned(),
        ),
        ("cgdmax=1p", "E0540: VDMOS nfet: cgdmin > cgdmax".to_owned()),
        ("kp=0", "E0541: VDMOS nfet: kp must be > 0".to_owned()),
        (
            "pchan kp=-1",
            "E0541: VDMOS nfet: kp must be > 0".to_owned(),
        ),
        (
            "rg=-1",
            format!("{model} 'rg' of model 'nfet' must be finite and not negative"),
        ),
        (
            "ksubthres=0",
            "m1: invalid VDMOS channel parameters".to_owned(),
        ),
        ("a=-1", "m1: invalid VDMOS gate-drain parameters".to_owned()),
        ("n=0", "m1: invalid diode parameters".to_owned()),
    ] {
        let r = run(&small("d g 0", parameters, ""));
        let want = want
            .strip_prefix('E')
            .map_or(format!("t.cir:4: error: {want}\n"), |w| {
                format!("t.cir:4: error E{w}\n")
            });
        assert_eq!((r.code, r.out.as_str(), r.err), (1, "", want));
    }
    // Equal limits are allowed, and so is a small kp.
    for parameters in ["cgdmin=1n cgdmax=1n", "kp=1u", "cgdmin=0 cgdmax=0 cgs=0"] {
        assert_eq!(run(&small("d g 0", parameters, "")).code, 0, "{parameters}");
    }
    let r = run(&small("d g 0", "", " w=1"));
    let want = "t.cir:4: error: m1: instance parameter 'w' is not supported\n";
    assert_eq!((r.code, r.err.as_str()), (1, want));
    let r = run(&small("d g 0 g", "", ""));
    let want = "t.cir:4: error: m1: expected drain, gate and source nodes\n";
    assert_eq!((r.code, r.err.as_str()), (1, want));
    let r = run(&small("d g 0", "", " vmax=60"));
    let want = "t.cir:4: error: m1: ratings are not supported for this device\n";
    assert_eq!((r.code, r.err.as_str()), (1, want));
}

#[test]
fn what_the_model_leaves_out_is_told() {
    let text = small("d g 0", "", "");
    let r = run(&with(&text, ".op\n", ".op\n.temp 100\n"));
    assert_eq!(r.code, 0);
    let want = "the temperature has no effect on m1 (nfet)\n";
    assert!(r.err.ends_with(want), "{}", r.err);
    // Not at 27 degC.
    assert_eq!(run(&text).err, "");
    let ac = with(&text, "V2 g 0 5", "V2 g 0 5 ac 1");
    let r = run(&with(&ac, ".op\n", ".noise v(d) V2 dec 1 1k 10k\n"));
    let want = "warning: m1: the channel of a VDMOS makes no noise\n";
    assert!(r.err.contains(want), "{}", r.err);
}

#[test]
fn pin_currents_add_up() {
    // The gate charge circuit with the transistor in a subcircuit: its pin currents are the
    // currents of the sources outside, and their sum is 0.
    let text = with(&file("gate_charge.cir"), "M1 d g 0 nfet", "X1 d g 0 sw");
    let text = with(
        &text,
        ".tran 50n 35u 0 20n",
        ".subckt sw d g s\nM1 d g s nfet\n.ends\n.probe i(x1.d) i(x1.g) i(x1.s)\n.tran 50n 20u 0 20n",
    );
    let t = table(&text);
    let [d, g, s] = ["i(x1.d)", "i(x1.g)", "i(x1.s)"].map(|n| t.col(n));
    let (vd, supply) = (t.col("v(d)"), 48.0);
    for k in 0..d.len() {
        assert!(
            (d[k] + g[k] + s[k]).abs() < 1e-6,
            "{k}: {} {} {}",
            d[k],
            g[k],
            s[k]
        );
        assert!(
            (d[k] - (supply - vd[k]) / 10.0).abs() < 1e-6,
            "{k}: {}",
            d[k]
        );
    }
    let last = d.len() - 1;
    assert!((g[last] - GATE_AMPS).abs() < 1e-6 && d[last] > 4.0);
}

#[test]
fn docs_list_the_model_and_links_work() {
    // C12.
    let (readme, base) = repo_doc("crates/README.md");
    assert!(readme.contains("VDMOS"));
    assert!(readme.contains("(../docs/api/vdmos.md)"));
    assert_eq!(broken_links(&readme, &base), Vec::<String>::new());
    let (doc, base) = repo_doc("docs/api/vdmos.md");
    for text in [
        "E0540: VDMOS <model>: cgdmin > cgdmax",
        "E0541: VDMOS <model>: kp must be > 0",
    ] {
        assert!(doc.contains(text), "{text}");
    }
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
}

#[test]
fn docs_broken_link_in_a_copy_is_found() {
    // C13.
    let (doc, base) = repo_doc("docs/api/vdmos.md");
    let copy = format!("{doc}\nSee [more](no-such-vdmos.md).\n");
    assert_eq!(broken_links(&copy, &base), vec!["no-such-vdmos.md"]);
}
