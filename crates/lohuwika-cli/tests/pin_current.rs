// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#219: `i(<instance>.<pin>)`, the current into a pin of a subcircuit or of a
//! library part (eval C1 to C12).

use crate::support;

use lohuwika_core::sim::circuit::SimResult;
use lohuwika_spice::import::{build_simulation, ImportOptions, Simulation};
use lohuwika_spice::netlist::{
    flatten, flatten_with_parts, read_spice_text, FlattenOptions, ReadOptions,
};
use lohuwika_spice::parts::{build_simulation_with_parts, PartLibrary};
use support::{cli, meas_value, Run, Scratch, Table, ROOT, SOLVERS};

/// Every element kind behind the pins; no inner connection to node 0.
const PARTS: &str = "\
.model dd D(is=1e-12 n=1.5 rs=0.1 cjo=100p tt=5n bv=30)
.model dz D(is=1e-12 cjo=50p)
.model qn NPN(is=1e-15 bf=150 cje=20p cjc=10p tf=1n rb=10)
.model qp PNP(is=1e-15 bf=80 cje=20p cjc=10p rc=1 re=0.1)
.model mn NMOS(vto=1 kp=0.5 lambda=0.01)
.model mp PMOS(vto=-1 kp=0.5)
.model sw SW(vt=10 vh=0.1 ron=5 roff=1meg)
.subckt load a k
R1 a m 100
D1 m k dd
C1 a k 100p
.ends
.subckt amp vcc gnd in out
R1 vcc c 1k
R2 in b 10k
Q1 c b gnd qn
Q2 out c vcc qp
R3 out gnd 500
C1 out gnd 100p
D1 gnd in dz
L1 vcc lx 10u
R4 lx gnd 2k
M1 out in gnd gnd mn
M2 out in vcc vcc mp
S1 vcc sx in gnd sw
R5 sx gnd 300
B1 vcc gnd i={1m*v(in,gnd)*v(in,gnd)}
B2 bx gnd v={0.5*v(vcc,gnd)}
R6 bx out 5k
G1 vcc gnd in gnd 1m
E1 ex gnd in gnd 2
R7 ex vcc 1k
I1 vcc gnd 30m
Xl vcc out load
.ends
";
const SOURCES: &str = "V1 vs 0 5\nRs vs vcc 1\nC9 vcc 0 10n\n\
                       V2 in 0 PULSE(0 4 1u 0.2u 0.2u 3u 8u)\nR9 out 0 1k\nRg g 0 0.5\n";
const TRAN: &str = ".tran 0.05u 12u\n";
/// Parts with connections without an element, nested parts and power data.
const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/pin_current/lib");
const PINS: [&str; 4] = ["vcc", "gnd", "in", "out"];

fn build(text: &str) -> Simulation {
    let deck = read_spice_text(text, ".", "t.cir", &ReadOptions::default());
    let net = flatten(&deck, &FlattenOptions::default());
    build_simulation(&net, &ImportOptions::default()).unwrap_or_else(|e| panic!("{e}"))
}

fn build_parts(text: &str) -> Simulation {
    let deck = read_spice_text(text, ".", "t.cir", &ReadOptions::default());
    let net = flatten_with_parts(&deck, &FlattenOptions::default());
    let library = PartLibrary::load(&[format!("{ROOT}/library"), LIB.to_owned()]).expect("library");
    build_simulation_with_parts(&net, &library, &ImportOptions::default())
        .unwrap_or_else(|e| panic!("{e}"))
}

fn solve(sim: &Simulation) -> SimResult {
    let r = sim.circuit.run(&sim.settings).expect("run");
    assert!(r.samples.len() > 100, "{} points", r.samples.len());
    r
}

/// Time and values of the current `name`.
fn current(r: &SimResult, name: &str) -> Vec<(f64, f64)> {
    let k = r.currents.iter().position(|c| c == name);
    let k = k.unwrap_or_else(|| panic!("no {name} in {:?}", r.currents));
    r.samples.iter().map(|s| (s.time, s.amps[k])).collect()
}

/// R3: same time points, values within 1e-9 relative + 1e-12 A.
fn same(pin: &[(f64, f64)], source: &[(f64, f64)]) -> Result<(), String> {
    if pin.len() != source.len() {
        return Err(format!("{} and {} points", pin.len(), source.len()));
    }
    for (&(t, a), &(u, b)) in pin.iter().zip(source) {
        if t != u || (a - b).abs() > 1e-9 * a.abs().max(b.abs()) + 1e-12 {
            return Err(format!("t = {t:e} and {u:e}: {a:e} and {b:e}"));
        }
    }
    Ok(())
}

/// R4: the pin currents of an instance sum to 0 at every time point.
fn kcl(pins: &[Vec<(f64, f64)>]) -> Result<(), String> {
    for k in 0..pins[0].len() {
        let amps: Vec<f64> = pins.iter().map(|p| p[k].1).collect();
        let sum: f64 = amps.iter().sum();
        let largest = amps.iter().fold(0.0_f64, |m, a| m.max(a.abs()));
        if sum.abs() > 1e-12 + 1e-9 * largest {
            return Err(format!("t = {:e}: sum {sum:e} of {amps:?}", pins[0][k].0));
        }
    }
    Ok(())
}

/// The worst of `same` over the instances of `nets`: every pin has a 0 V source in series in
/// the same run, so both see the same steps.
fn beside_source(sim: &Simulation, pins: &[&str]) -> Vec<Vec<(f64, f64)>> {
    let r = solve(sim);
    let pin = |p: &&str| current(&r, &format!("i(x1.{p})"));
    for p in pins {
        let source = current(&r, &format!("i(vm{p})"));
        let result = same(&pin(p), &source);
        assert_eq!(result, Ok(()), "pin {p}");
        // C12: a wrong scale is found.
        let wrong: Vec<_> = source.iter().map(|&(t, a)| (t, a * 1.001)).collect();
        let used = source.iter().any(|(_, a)| a.abs() > 1e-6);
        assert!(!used || same(&pin(p), &wrong).is_err(), "pin {p}");
    }
    pins.iter().map(pin).collect()
}

/// `X1` with a source `Vm<pin>` of 0 V before every pin; the net of a pin has its name.
fn metered(pins: &[&str], card: &str) -> String {
    let sources: String = pins
        .iter()
        .map(|p| format!("Vm{p} {p} {p}_i 0\n"))
        .collect();
    let nets: String = pins.iter().map(|p| format!(" {p}_i")).collect();
    let probes: String = pins.iter().map(|p| format!(" i(x1.{p})")).collect();
    format!("{sources}X1{nets} {card}\n.probe{probes}\n")
}

#[test]
fn same_as_zero_volt_source() {
    for options in SOLVERS {
        let x1 = metered(&PINS, "amp");
        let sim = build(&format!("t\n{PARTS}{SOURCES}{x1}{options}{TRAN}"));
        beside_source(&sim, &PINS);
    }
}

#[test]
fn kcl_per_instance() {
    for options in SOLVERS {
        let x1 = metered(&PINS, "amp");
        let sim = build(&format!("t\n{PARTS}{SOURCES}{x1}{options}{TRAN}"));
        let mut pins = beside_source(&sim, &PINS);
        assert_eq!(kcl(&pins), Ok(()));
        // C8: a pin current with the wrong sign is found.
        for (_, a) in &mut pins[0] {
            *a = -*a;
        }
        assert!(kcl(&pins).is_err());
    }
}

/// Pins of the library part in `file`.
fn pins_of(file: &std::path::Path) -> Vec<String> {
    let text = std::fs::read_to_string(file).expect("part");
    let name = |block: &str| {
        Some(
            block
                .split_once("name = \"")?
                .1
                .split_once('"')?
                .0
                .to_owned(),
        )
    };
    text.split("[[pins]]").skip(1).filter_map(name).collect()
}

/// Sources for the pins `a` to `e` of `generic_pin_outer`.
const OUTER: &str = "t\nVsa sa 0 PWL(0 0 2u 6)\nRsa sa a 10\nVsb sb 0 PWL(0 0 6u 4)\n\
                     Rsb sb b 100\nRc c 0 1\nRd d 0 1k\nRe e 0 1k\n";

#[test]
fn nested_parts_and_joined_nets_equal_the_source() {
    for options in SOLVERS {
        for (card, pins) in [
            // The inner net `n` is one node with the pin `c`.
            ("generic_pin_outer", &["a", "b", "c"][..]),
            ("generic_pin_outer +apart", &["a", "b", "c", "d", "e"]),
        ] {
            let nets = ["a", "b", "c", "d", "e"].map(|p| match pins.contains(&p) {
                true => format!("Vm{p} {p} {p}_i 0\n"),
                false => format!("Vm{p} {p}_i {p} 0\n"),
            });
            let probes: String = pins.iter().map(|p| format!(" i(x1.{p})")).collect();
            let sim = build_parts(&format!(
                "{OUTER}{}X1 a_i b_i c_i d_i e_i {card}\n{options}.tran 0.02u 8u\n.probe{probes}\n",
                nets.concat()
            ));
            let all = beside_source(&sim, pins);
            assert!(all[2].iter().any(|(_, a)| a.abs() > 0.1), "{card}");
            if pins.len() == 5 {
                assert_eq!(kcl(&all), Ok(()));
            }
        }
    }
}

/// `run` of `text` with the test library.
fn run_parts(text: &str, more: &[&str]) -> Run {
    let library = format!("{ROOT}/library");
    let mut args = vec!["--library", LIB, "--library", library.as_str()];
    args.extend(more);
    run(text, &args)
}

/// `run` of `text`.
fn run(text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let mut args = vec!["run", f.as_str()];
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir");
    r
}

/// Two resistors and a capacitor in two levels of subcircuits; `X1.X2.q` carries 1 mA.
const NESTED: &str = "t\n.subckt in q k\nR1 q k 2k\nC1 q m 1n\nR3 m k 100\n.ends\n\
                      .subckt out p k\nR2 p k 1k\nX2 p k in\n.ends\n\
                      V1 a 0 PWL(0 0 1u 2)\nX1 a 0 out\n.tran 0.1u 20u\n";

#[test]
fn c4_c5_c9_measurements_and_checks_of_a_nested_pin() {
    let lines = "\n.meas tran outer find i(X1.p) at=15u\n.meas tran inner find i(x1.x2.Q) at=15u\n\
                 .meas tran watt find {v(a)*i(x1.p)} at=15u\n.meas tran m max i(x1.k)\n";
    let r = run(&format!("{NESTED}{lines}.check outer max=1\n"), &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    for (name, value) in [("outer", 3e-3), ("inner", 1e-3), ("watt", 6e-3), ("m", 0.0)] {
        let got = meas_value(&r.err, name);
        assert!((got - value).abs() < 1e-9, "{name}: {got}");
    }
    let r = run(&format!("{NESTED}{lines}.check outer max=1e-6\n"), &[]);
    assert_eq!(r.code, 3, "{}", r.err);
    assert_eq!(support::meas_row(&r.err, "outer")[5], "FAIL", "{}", r.err);
    assert!(r.err.contains("error E1001: 1 of 1 checks failed\n"));
}

#[test]
fn c2_c3_unknown_instances_and_pins_are_errors() {
    for (signal, text) in [
        ("xnone.p", "E0520: unknown instance in i(): xnone"),
        ("x1.x9.q", "E0520: unknown instance in i(): x1.x9"),
        ("x1.nopin", "E0521: instance x1 has no pin nopin"),
        ("x1.x2.p", "E0521: instance x1.x2 has no pin p"),
    ] {
        for line in [
            format!(".meas tran m max i({signal})"),
            format!(".save i({signal})"),
            format!(".probe i({signal})"),
        ] {
            let r = run(&format!("{NESTED}{line}\n"), &[]);
            let place = format!("t.cir:14: error {text}\n");
            assert_eq!(
                (r.code, r.err.as_str(), r.out.as_str()),
                (1, place.as_str(), "")
            );
        }
        let r = run(NESTED, &["--save", &format!("v(a),i({signal})")]);
        let line = format!("lohuwika: error {text}\n");
        assert_eq!(
            (r.code, r.err.as_str(), r.out.as_str()),
            (1, line.as_str(), "")
        );
    }
    let r = run(&format!("{NESTED}.probe v(a)\n"), &[]);
    let line = "t.cir:14: error: .probe: expected i(<instance>.<pin>)\n";
    assert_eq!((r.code, r.err.as_str()), (1, line));
}

#[test]
fn a_pin_joined_inside_the_part_has_no_current() {
    let text = format!("{OUTER}X1 a b c d e generic_pin_outer\n.tran 0.1u 8u\n.probe i(x1.d)\n");
    let r = run_parts(&text, &[]);
    let line = "t.cir:11: error E0522: pin d of instance x1 is one node with another pin or \
                ground inside the part: its current is not defined\n";
    assert_eq!((r.code, r.err.as_str(), r.out.as_str()), (1, line, ""));
}

#[test]
fn c6_the_other_columns_keep_their_bytes() {
    let x1 = "X1 vcc g in out amp\n";
    for options in SOLVERS {
        let text = format!("t\n{PARTS}{SOURCES}{x1}{options}{TRAN}");
        let (plain, probed) = (
            run(&text, &[]),
            run(&format!("{text}.probe i(x1.in)\n"), &[]),
        );
        assert_eq!(
            (plain.code, probed.code),
            (0, 0),
            "{}{}",
            plain.err,
            probed.err
        );
        let without = |out: &str| -> Vec<String> {
            let drop = out
                .lines()
                .next()
                .and_then(|h| h.split(',').position(|c| c == "i(x1.in)"));
            let keep = |l: &str| -> String {
                let cells = l.split(',').enumerate();
                let kept: Vec<&str> = cells
                    .filter(|(k, _)| Some(*k) != drop)
                    .map(|c| c.1)
                    .collect();
                kept.join(",")
            };
            out.lines().map(keep).collect()
        };
        assert_eq!(without(&probed.out), without(&plain.out));
        assert_ne!(probed.out, plain.out);
    }
}

#[test]
fn saved_columns_operating_point_and_steps() {
    let r = run(NESTED, &["--save", "i(x1.p)"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(Table::parse(&r.out).names, ["time", "i(x1.p)"]);
    let op = NESTED
        .replace("PWL(0 0 1u 2)", "2")
        .replace(".tran 0.1u 20u", ".op\n.probe i(x1.x2.q)");
    let r = run(&op, &[]);
    assert!(r.out.contains("i(x1.x2.q),0.001,A\n"), "{}{}", r.out, r.err);
    let r = run(
        &format!("{NESTED}.param n=1\n.step param n list 1 2\n"),
        &["--save", "i(x1.p)"],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.out.starts_with("step,n,time,i(x1.p)\n"),
        "{}",
        &r.out[..60]
    );
}

/// The result cache does not know the lines that ask for a pin current, but its columns do.
#[test]
fn a_cached_result_without_the_pin_is_no_hit() {
    let mut s = Scratch::new();
    let cache = s.path("cache").to_string_lossy().into_owned();
    s.write(
        "t.lohuwika.toml",
        "[simulation]\ncache_min_seconds = 0\ncache_dir = \"cache\"\n",
    );
    let mut go = |text: &str| {
        let f = s.write("t.cir", text);
        let r = cli(&["run", "--cache", &f]);
        assert_eq!(r.code, 0, "{}", r.err);
        (r.err.contains("cache: hit"), r.out)
    };
    let probed = format!("{NESTED}.probe i(x1.p)\n");
    assert!(!go(NESTED).0);
    let (hit, first) = go(&probed);
    assert!(!hit && first.contains("i(x1.p)"));
    assert_eq!(go(&probed), (true, first));
    assert!(go(NESTED).0);
    std::fs::remove_dir_all(cache).expect("cache folder");
}

#[test]
fn c10_c11_the_documentation_names_the_signal_and_its_links_resolve() {
    let base = std::path::Path::new(ROOT).join("docs/api");
    let page = std::fs::read_to_string(base.join("measurements.md")).expect("page");
    assert!(page.contains("`i(<instance>.<pin>)`"));
    assert!(support::broken_links(&page, &base).is_empty());
    let broken = page.replace("](library.md)", "](librari.md)");
    assert_eq!(support::broken_links(&broken, &base).len(), 1);
}

mod speed_medium {
    use super::*;

    /// Library parts, every pin at its own ramp behind 100 Ohm.
    #[test]
    fn library_parts_equal_the_source_too() {
        let loads = format!("{ROOT}/library/parts/loads");
        let mut files: Vec<_> = ["parts", "parts/loads"]
            .iter()
            .flat_map(|d| std::fs::read_dir(format!("{ROOT}/library/{d}")).expect("library"))
            .map(|f| f.expect("file").path())
            .filter(|f| f.extension().is_some_and(|e| e == "toml"))
            // Models of kind `load` are not supported yet (E0208).
            .filter(|f| !f.starts_with(&loads) || f.to_string_lossy().contains("_mcu_"))
            .collect();
        files.sort();
        assert!(files.len() > 25);
        for file in files {
            let mut card = file
                .file_stem()
                .expect("name")
                .to_string_lossy()
                .into_owned();
            if card == "generic_capacitor_electrolytic" {
                // With the default of 100 uF the rounding of both currents is above 1e-9.
                card += " capacitance=1u";
            }
            let all = pins_of(&file);
            let pins: Vec<&str> = all.iter().map(String::as_str).collect();
            for options in SOLVERS {
                let mut text = "t\n".to_owned();
                for (k, p) in pins.iter().enumerate() {
                    let end = 6.0 - 1.5 * k as f64;
                    text += &format!("Vs{p} s{p} 0 PWL(0 0 5u {end})\nRs{p} s{p} {p} 100\n");
                }
                text += &metered(&pins, &card);
                let sim = build_parts(&format!("{text}{options}.tran 0.05u 10u\n"));
                beside_source(&sim, &pins);
            }
        }
    }
}
