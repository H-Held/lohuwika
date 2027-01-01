// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#287: the windings of a library part with `coupling` are coupled in a netlist.

use crate::support;

use lohuwika_core::magnetics::InductorCurve;
use lohuwika_core::sim::circuit::{Circuit, Waveform};
use lohuwika_spice::import::ImportOptions;
use lohuwika_spice::netlist::{flatten_with_parts, read_spice_text, FlattenOptions, ReadOptions};
use lohuwika_spice::parts::{build_simulation_with_parts, PartLibrary};
use support::{cli, unique_temp_dir, Run, Scratch, Table, ROOT, SOLVERS};

/// `coupling` of `generic_inductor_coupled`.
const K: f64 = -0.6;
/// 1 % of the amplitude at winding 2 for 1 V at winding 1.
const LIMIT: f64 = 0.006;

fn library() -> String {
    format!("{ROOT}/library")
}

fn run_in(library: &str, body: &str) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("t\n{body}\n.end\n"));
    let mut r = cli(&["run", "--library", library, &path]);
    r.err = r.err.replace(&path, "t.cir");
    r
}

/// Columns of a run without errors.
fn table(body: &str) -> Table {
    let r = run_in(&library(), body);
    assert_eq!(r.code, 0, "{}", r.err);
    Table::parse(&r.out)
}

/// Largest `|v(b) - k v(a)|` of all rows.
fn deviation(t: &Table, a: &str, b: &str, k: f64) -> f64 {
    let pairs = t.cols[a].iter().zip(&t.cols[b]);
    pairs.map(|(a, b)| (b - k * a).abs()).fold(0.0, f64::max)
}

fn peak(t: &Table, name: &str) -> f64 {
    t.cols[name].iter().fold(0.0, |m, v| v.abs().max(m))
}

const SINE: &str = "V1 a 0 SIN(0 1 100k)\n.tran 10n 50u\n";

/// C1: amplitude and sign at winding 2, for each solver.
#[test]
fn c1_winding_2_has_k_times_the_voltage() {
    for solver in SOLVERS {
        for load in ["", "R2 b 0 1k\n"] {
            let t = table(&format!(
                "{SINE}{solver}X1 a 0 b 0 generic_inductor_coupled\n{load}"
            ));
            let d = deviation(&t, "v(a)", "v(b)", K);
            assert!(d <= LIMIT, "{solver}{load}: {d}");
            assert!((peak(&t, "v(b)") - 0.6).abs() <= LIMIT);
        }
        // The other end of winding 2 at ground turns the sign.
        let t = table(&format!(
            "{SINE}{solver}X1 a 0 0 b generic_inductor_coupled\nR2 b 0 1k\n"
        ));
        let d = deviation(&t, "v(a)", "v(b)", -K);
        assert!(d <= LIMIT, "{solver}: {d}");
    }
}

/// C2: the netlist gives the values of the circuit in Rust, with and without `dcr`.
/// TC-328-3: that is `Circuit::couple_saturating` with the table of the part (LoHuWiKa#328).
#[test]
fn c2_same_as_the_circuit_in_rust() {
    let library = PartLibrary::load(&[library()]).expect("library");
    for (switch, dcr) in [("", Some(5e-3)), ("-dcr", None)] {
        let text = format!("t\n{SINE}X1 a 0 b 0 generic_inductor_coupled {switch}\nR2 b 0 1\n");
        let deck = read_spice_text(&text, ".", "t.cir", &ReadOptions::default());
        let flat = flatten_with_parts(&deck, &FlattenOptions::default());
        let sim = build_simulation_with_parts(&flat, &library, &ImportOptions::default())
            .expect("simulation");
        let got = sim.circuit.run(&sim.settings).expect("run");

        let mut c = Circuit::new();
        let wave = Waveform {
            sine: true,
            high: 1.0,
            freq: 100e3,
            ..Waveform::default()
        };
        c.voltage("a", "0", wave, "").expect("source");
        c.resistor("b", "0", 1.0).expect("load");
        let (n1, n2) = if dcr.is_some() {
            ("m1", "m2")
        } else {
            ("0", "0")
        };
        c.inductor("a", n1, 3e-6, "").expect("winding 1");
        c.inductor("b", n2, 3e-6, "").expect("winding 2");
        let table = [
            (0.0, 3e-6),
            (7.0, 2.9e-6),
            (10.0, 2.8e-6),
            (13.0, 2.4e-6),
            (17.0, 1.8e-6),
        ];
        let curve = InductorCurve::new("l1", &table).expect("table");
        let l2 = c.devices() - 1;
        c.couple_saturating(l2 - 1, l2, K, curve, "l2")
            .expect("coupling");
        if let Some(ohms) = dcr {
            c.resistor(n1, "0", ohms).expect("dcr");
            c.resistor(n2, "0", ohms).expect("dcr");
        }
        let want = c.run(&sim.settings).expect("run");

        let at = |c: &Circuit| c.node_names().iter().position(|n| n == "b").expect("net b");
        let (g, w) = (at(&sim.circuit), at(&c));
        assert_eq!(got.samples.len(), want.samples.len(), "{switch}");
        let mut top = 0.0_f64;
        for (a, b) in got.samples.iter().zip(&want.samples) {
            assert!((a.volts[g] - b.volts[w]).abs() <= 1e-9, "{switch}");
            top = top.max(b.volts[w].abs());
        }
        assert!(top > 0.2, "{switch}: {top}");
    }
}

/// C2: each instance is coupled only with itself, also in a subcircuit.
#[test]
fn c2_instances_are_not_coupled_with_each_other() {
    let t = table(&format!(
        "{SINE}V2 c 0 SIN(0 2 200k)\n\
         X1 a 0 b 0 generic_inductor_coupled\nX2 c 0 d 0 generic_inductor_coupled -dcr\n\
         X3 0 0 e 0 generic_inductor_coupled\n\
         .subckt two in out\nX1 in 0 out 0 generic_inductor_coupled\nR1 out 0 1k\n.ends\n\
         X4 a f two\nX5 c g two\n\
         R1 b 0 1k\nR2 d 0 1k\nR3 e 0 1k\n"
    ));
    for (from, to, limit) in [
        ("v(a)", "v(b)", LIMIT),
        ("v(c)", "v(d)", 2.0 * LIMIT),
        ("v(a)", "v(f)", LIMIT),
        ("v(c)", "v(g)", 2.0 * LIMIT),
    ] {
        let d = deviation(&t, from, to, K);
        assert!(d <= limit, "{to}: {d}");
    }
    assert!(peak(&t, "v(e)") < 1e-9, "an instance without a source");
}

/// `.op` and `.dc`: a constant current induces nothing.
#[test]
fn constant_currents_induce_nothing() {
    let body = "V1 a 0 1\nR1 a p 1\nX1 p 0 b 0 generic_inductor_coupled\nR2 b 0 1k\n";
    let r = run_in(&library(), &format!("{body}.op\n"));
    assert_eq!(r.code, 0, "{}", r.err);
    let value = |name: &str| -> f64 {
        let start = format!("{name},");
        let line = r.out.lines().find_map(|l| l.strip_prefix(&start));
        let number = line.and_then(|l| l.split(',').next());
        number.and_then(|v| v.parse().ok()).expect("value")
    };
    assert!((value("v(p)") - 0.005 / 1.005).abs() < 1e-6, "{}", r.out);
    assert!(value("v(b)").abs() < 1e-9, "{}", r.out);
    let t = table(&format!("{body}.dc V1 1 3 1\n"));
    assert!(peak(&t, "v(b)") < 1e-9);
    assert!((peak(&t, "v(p)") - 3.0 * 0.005 / 1.005).abs() < 1e-6);
}

/// Runs that share the plan of the solver use the mutual inductance of their own values.
#[test]
fn steps_and_tolerance_runs_see_the_coupling() {
    let body = |l: &str, more: &str| {
        format!(
            "V1 s 0 SIN(0 1 100k)\n.tran 10n 20u\nR1 s a 1\n\
             X1 a 0 b 0 generic_inductor_coupled inductance={l}\nR2 b 0 10\n\
             .meas tran vb max v(b)\n{more}"
        )
    };
    let sweep = run_in(
        &library(),
        &body("{l}", ".param l=1u\n.step param l list 1u 3u 9u\n"),
    );
    assert_eq!(sweep.code, 0, "{}", sweep.err);
    let mut peaks = Vec::new();
    for (k, l) in ["1u", "3u", "9u"].iter().enumerate() {
        let own = run_in(&library(), &body(l, ""));
        assert_eq!(own.code, 0, "{}", own.err);
        let start = format!("{},", k + 1);
        let mine = sweep.out.lines().filter(|r| r.starts_with(&start));
        let mine: Vec<&str> = mine.filter_map(|r| r.splitn(3, ',').nth(2)).collect();
        let rows: Vec<&str> = own.out.lines().skip(1).collect();
        assert!(!rows.is_empty() && mine == rows, "{l}");
        peaks.push(peak(&Table::parse(&own.out), "v(b)"));
    }
    assert!(0.2 < peaks[0] && peaks[0] < peaks[1] && peaks[1] < peaks[2]);

    let mut s = Scratch::new();
    let path = s.write("mc.cir", &format!("t\n{}.end\n", body("3u", "")));
    let r = cli(&[
        "run",
        "--library",
        &library(),
        "--mc",
        "5",
        "--seed",
        "1",
        &path,
    ]);
    assert_eq!(r.code, 0, "{}", r.err);
    let mut lines = r.out.lines();
    let names: Vec<&str> = lines.next().expect("header").split(',').collect();
    let column = names.iter().position(|n| *n == "v(b)").expect("v(b)");
    let mut top = std::collections::BTreeMap::new();
    for l in lines {
        let cells: Vec<&str> = l.split(',').collect();
        let v: f64 = cells[column].parse().expect("number");
        let m = top.entry(cells[0].to_owned()).or_insert(0.0_f64);
        *m = m.max(v.abs());
    }
    assert_eq!(top.len(), 5);
    let near = |v: &f64| (v / peaks[1] - 1.0).abs() < 0.05;
    assert!(top.values().all(near), "{top:?} and {}", peaks[1]);
}

/// Library with one part, removed at the end.
struct OnePart(std::path::PathBuf);

impl OnePart {
    /// `generic_inductor_coupled` with `edits` (old, new).
    fn new(edits: &[(&str, &str)]) -> Self {
        let read = |file: &str| std::fs::read_to_string(format!("{ROOT}/library/{file}"));
        let mut text = read("parts/generic_inductor_coupled.toml").expect("part");
        for (old, new) in edits {
            assert!(text.contains(old), "{old}");
            text = text.replacen(old, new, 1);
        }
        let lib = Self(unique_temp_dir("lohuwika-287"));
        std::fs::create_dir_all(lib.0.join("parts")).expect("folder");
        let manifest = read("library.toml").expect("manifest");
        std::fs::write(lib.0.join("library.toml"), manifest).expect("manifest");
        std::fs::write(lib.0.join("parts/p.toml"), text).expect("part");
        lib
    }

    fn dir(&self) -> String {
        self.0.to_string_lossy().replace('\\', "/")
    }
}

impl Drop for OnePart {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const USE: &str = "X1 a 0 b 0 generic_inductor_coupled\nR2 b 0 1k\n";

#[test]
fn coupling_of_zero_is_no_coupling() {
    let lib = OnePart::new(&[("coupling = -0.6", "coupling = 0")]);
    let r = run_in(&lib.dir(), &format!("{SINE}{USE}"));
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert_eq!(peak(&Table::parse(&r.out), "v(b)"), 0.0);
}

/// C3: a coupling that the model cannot have is refused before the run.
#[test]
fn c3_a_part_with_one_inductor_is_refused() {
    let resistor = "name = \"L2\"\ntype = \"R\"\nnodes = [\"p2\", \"m2\"]\nparams = { r = 1 }";
    let lib = OnePart::new(&[(
        "name = \"L2\"\ntype = \"L\"\nnodes = [\"p2\", \"m2\"]\nparams = { l = \"{inductance}\" }",
        resistor,
    )]);
    let r = run_in(&lib.dir(), &format!("{SINE}{USE}"));
    let dir = lib.dir();
    let part = std::fs::read_to_string(lib.0.join("parts/p.toml")).expect("part");
    let line = part.lines().position(|l| l == "coupling = -0.6");
    let line = line.expect("coupling") + 1;
    let want = format!(
        "{dir}/parts/p.toml:{line}:12: error[E1371]: generic_inductor_coupled: coupling needs \
         exactly two `L` elements in [model], found 1\n\
         error[E0207]: {dir}: library fails validation (1 error)\n"
    );
    assert_eq!(r.err.replace('\\', "/"), want);
    assert_eq!(r.code, 1);
    assert!(r.out.is_empty(), "{}", r.out);
}

/// A winding that is switched off leaves nothing to couple: a warning, not silence.
#[test]
fn a_winding_that_is_off_gives_a_warning() {
    let lib = OnePart::new(&[
        (
            "[[features]]\n",
            "[[features]]\nname = \"second\"\ndescription = \"Winding 2\"\ndefault = true\n\n[[features]]\n",
        ),
        (
            "nodes = [\"p2\", \"m2\"]\n",
            "nodes = [\"p2\", \"m2\"]\nfeature = \"second\"\n",
        ),
    ]);
    let on = run_in(&lib.dir(), &format!("{SINE}{USE}"));
    // TC-328-2: coupled windings use `l_vs_current` (LoHuWiKa#328), so the warning of TC-316-1 is
    // gone.
    assert_eq!((on.code, on.err.as_str()), (0, ""));
    assert!((peak(&Table::parse(&on.out), "v(b)") - 0.6).abs() <= LIMIT);
    let card = USE.replace("coupled\n", "coupled -second\n");
    let off = run_in(&lib.dir(), &format!("{SINE}{card}"));
    assert_eq!(off.code, 0, "{}", off.err);
    assert_eq!(
        off.err,
        "t.cir:4: warning: coupling of part 'generic_inductor_coupled' has no effect: feature \
         'second' is off\n"
    );
    assert_eq!(peak(&Table::parse(&off.out), "v(b)"), 0.0);
}

/// The small-signal analysis (LoHuWiKa#065) sees the coupling: 0.6 of the voltage with the
/// opposite sign, and nothing at the winding of another instance.
#[test]
fn small_signal_analysis_sees_the_coupling() {
    let t = table(
        "V1 a 0 DC 0 AC 1\nX1 a 0 b 0 generic_inductor_coupled\nR2 b 0 1meg\n\
         X2 c 0 d 0 generic_inductor_coupled\nR3 c 0 1k\nR4 d 0 1k\n.ac lin 1 100k 100k",
    );
    let (size, phase) = (t.cols["mag_db(b)"][0], t.cols["phase_deg(b)"][0]);
    // 20 log10(0.6); the DCR takes 1 / 142000 of it and turns the phase by 0.15 deg.
    assert!((size + 4.436_975).abs() <= 1e-3, "{size}");
    assert!((phase.abs() - 180.0).abs() <= 0.2, "{phase}");
    assert_eq!(t.cols["mag_db(d)"][0], f64::NEG_INFINITY);
}
