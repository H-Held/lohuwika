// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#080: tool `peec`, PRIMA reduction of the PEEC network (eval C1 to C4, C6, C7 and the
//! error codes). C5 and the transient part of C6 run `lohuwika run`: `lohuwika-cli/tests/prima.rs`.
//!
//! References: the unreduced network, the `hf` tool of LoHuWiKa#049, closed forms. Limits come
//! from `tests/data/prima_limits.txt` (the values of the ticket).

mod common;

use std::f64::consts::PI;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{fixture, Dir};
use lohuwika_layout::peec::dense::C;
use lohuwika_layout::peec::prima::{self, StateSpace};
use lohuwika_layout::{board, config, run, LayoutError, Options};
use serde_json::Value;

fn limit(name: &str) -> f64 {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/prima_limits.txt");
    let text = std::fs::read_to_string(path).expect("limits file");
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == name)
        .and_then(|(_, v)| v.trim().parse().ok())
        .unwrap_or_else(|| panic!("no limit {name}"))
}

static RUNS: AtomicUsize = AtomicUsize::new(0);

const BOARD: &str = "prima_two_port.kicad_pcb";
const PORTS: &str = "J1.1:J2.1,J3.1:J2.1";
/// 1 mm segments: 126 segments, 83 node voltages.
const CONFIG: &str = "[hf]\npeec_grid_mm = 1.0\n";

struct Case {
    dir: Dir,
    opts: Options,
}

impl Case {
    fn new(board: &str, cfg: &str, order: &str, ports: &str) -> Self {
        let dir = Dir::new(&format!("prima-{}", RUNS.fetch_add(1, Ordering::Relaxed)));
        let path = dir.write("lohuwika-layout.toml", cfg);
        let mut opts = Options::new("peec", fixture(board));
        opts.config = Some(path);
        opts.reduce = Some(order.to_owned());
        opts.ports = Some(ports.to_owned());
        opts.out = Some(dir.path().join("model.cir"));
        opts.json = true;
        Self { dir, opts }
    }

    fn json(&self) -> Value {
        let out = run(&self.opts).expect("peec run");
        serde_json::from_str(&out.stdout).expect("JSON")
    }

    fn error(&self) -> LayoutError {
        let e = run(&self.opts).expect_err("error expected");
        assert!(!self.model_written(), "no model after {}", e.code);
        e
    }

    fn model_written(&self) -> bool {
        self.dir.path().join("model.cir").exists()
    }
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

fn full() -> prima::Full {
    let dir = Dir::new(&format!("prima-{}", RUNS.fetch_add(1, Ordering::Relaxed)));
    let cfg = dir.write("lohuwika-layout.toml", CONFIG);
    let (b, _) = board::read(&fixture(BOARD)).expect("board");
    let cfg = config::load(Some(&cfg), &fixture(BOARD)).expect("config");
    prima::full_network(&b, &cfg, PORTS).expect("network")
}

/// Smallest eigenvalue of the Hermitian part of a 2 x 2 matrix, closed form.
fn min_eig_2x2(z: &[C]) -> f64 {
    let (a, d) = (z[0].re, z[3].re);
    let (br, bi) = (0.5 * (z[1].re + z[2].re), 0.5 * (z[1].im - z[2].im));
    0.5 * (a + d) - {
        let h = 0.5 * (a - d);
        (h * h + br * br + bi * bi).sqrt()
    }
}

/// C1 (R1, R3): 2 ports, `--reduce 20`: sizes, error below 0.5 dB up to 1 GHz, run time, model.
#[test]
fn c1_twenty_states_of_two_ports_within_half_a_db() {
    let case = Case::new(BOARD, CONFIG, "20", PORTS);
    let v = case.json();
    let r = &v["results"];
    assert_eq!(r["network"]["segments"], 126);
    assert_eq!(r["network"]["nodes"], 83);
    assert_eq!(r["reduced"]["order"], 20);
    assert_eq!(r["reduced"]["node_voltages"], 2);
    assert_eq!(r["fmax_hz"], 1e9);
    let e = num(&r["max_error_db"]);
    assert!(e < limit("c1_error_db"), "error {e} dB");
    let list = r["errors"].as_array().expect("errors");
    // 0 Hz and 5 per decade from 1 kHz to 1 GHz.
    assert_eq!(list.len(), 32);
    assert_eq!(
        (num(&list[0]["freq_hz"]), num(&list[31]["freq_hz"])),
        (0.0, 1e9)
    );
    let worst = list.iter().map(|x| num(&x["error_db"])).fold(0.0, f64::max);
    assert_eq!(worst, e);
    assert!(num(&r["run_time_s"]) >= 0.0);
    assert_eq!(r["passivity"]["passive"], true);
    assert_eq!(r["model"], "model.cir");
    let pins = ["p_J1_1", "p_J2_1", "p_J3_1"];
    assert_eq!(r["reduced"]["pins"], serde_json::json!(pins));
    let text = std::fs::read_to_string(case.dir.path().join("model.cir")).expect("model");
    assert!(
        text.contains(".subckt peec_model p_J1_1 p_J2_1 p_J3_1\n"),
        "{text}"
    );
    assert!(text.ends_with(".ends\n"));
    // 20 dynamic states: one capacitor each.
    assert_eq!(text.lines().filter(|l| l.starts_with("Cs")).count(), 20);
}

/// C1 (R3): the full network of the report is the network of `hf`: same Z at 1 MHz and 100 MHz
/// for the port J1.1:J2.1 (source of 1 A at J1.1, sink at J2.1), within the JSON rounding of hf.
#[test]
fn c1_full_network_equals_hf() {
    let f = full();
    let dir = Dir::new(&format!("prima-{}", RUNS.fetch_add(1, Ordering::Relaxed)));
    let cfg = format!(
        "{CONFIG}\n[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
         [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n"
    );
    let path = dir.write("lohuwika-layout.toml", &cfg);
    let mut o = Options::new("hf", fixture(BOARD));
    o.config = Some(path);
    o.freq = Some("1e6,1e8".to_owned());
    o.json = true;
    let v: Value = serde_json::from_str(&run(&o).expect("hf").stdout).expect("json");
    for (k, freq) in [1e6, 1e8].into_iter().enumerate() {
        let p = &v["results"]["frequencies"][k]["ports"][0];
        assert_eq!(p["name"], "in");
        let hf = (
            num(&p["voltage_re_mv"]) * 1e-3,
            num(&p["voltage_im_mv"]) * 1e-3,
        );
        let z = f.impedance(freq).expect("Z")[0];
        for (a, b) in [(z.re, hf.0), (z.im, hf.1)] {
            let lim = limit("hf_rounding_ohm") + limit("hf_relative") * z.abs();
            assert!((a - b).abs() <= lim, "{freq} Hz: {a} vs {b}");
        }
    }
}

/// C2 (R1): `--reduce` = network size: E1140, exit 2, no file.
#[test]
fn c2_order_of_the_network_size_is_e1140() {
    let e = Case::new(BOARD, CONFIG, "126", PORTS).error();
    assert_eq!((e.code, e.exit), ("E1140", 2));
    assert_eq!(e.message, "--reduce 126 not below network size 126");
    let e = Case::new(BOARD, CONFIG, "500", PORTS).error();
    assert_eq!(e.message, "--reduce 500 not below network size 126");
    // One below: no E1140 (the Krylov space ends first, E1142).
    assert_ne!(Case::new(BOARD, CONFIG, "125", PORTS).error().code, "E1140");
}

/// C3 (R2): Re(Z) of the reduced model is positive semidefinite on a dense grid: 2000 points
/// from 1 Hz to 100 GHz and 0 Hz, smallest eigenvalue in closed form.
#[test]
fn c3_reduced_model_has_no_negative_real_part() {
    let f = full();
    for order in [2, 5, 20, 40] {
        let m = f.reduce(order, 1e9).expect("model");
        let p = prima::check_passive(&m, 1e9).expect("passive");
        assert_eq!(p.frequencies, prima::passivity_grid(1e9).len());
        assert!(p.min_eigenvalue >= 0.0);
        let mut grid = vec![0.0];
        grid.extend((0..2000).map(|k| lohuwika_math::powf(10.0, 11.0 * f64::from(k) / 1999.0)));
        for fr in grid {
            let z = m.impedance(fr).expect("Z");
            let lam = min_eig_2x2(&z);
            assert!(lam >= 0.0, "order {order}: {lam} ohm at {fr} Hz");
        }
    }
}

/// C4 (R2): the check of C3 rejects a hand-made model with a negative resistor and names the
/// frequency. -1 ohm parallel to 1 uH: Re(Z) = -1 / (1 + 1 / (w L)^2), 0 at 0 Hz, below 0 above;
/// the first grid point above 0 Hz is 1 kHz. The same model with +1 ohm passes.
#[test]
fn c4_negative_resistor_is_rejected_with_its_frequency() {
    let model = |g: f64| StateSpace {
        n: 2,
        ports: 1,
        g: vec![g, 1.0, -1.0, 0.0],
        c: vec![0.0, 0.0, 0.0, 1e-6],
        b: vec![1.0, 0.0],
    };
    let e = prima::check_passive(&model(-1.0), 1e9).expect_err("not passive");
    assert_eq!((e.code, e.exit), ("E1144", 1));
    let w = 2.0 * PI * 1e3 * 1e-6;
    let re = -1.0 / (1.0 + 1.0 / (w * w));
    assert_eq!(
        e.message,
        format!("model not passive: Re(Z) has eigenvalue {re:.4e} ohm at 1.000000e3 Hz")
    );
    let ok = prima::check_passive(&model(1.0), 1e9).expect("passive");
    assert!(ok.min_eigenvalue >= 0.0);
    // A plain -1 ohm fails at 0 Hz already.
    let r = StateSpace {
        n: 1,
        ports: 1,
        g: vec![-1.0],
        c: vec![0.0],
        b: vec![1.0],
    };
    let e = prima::check_passive(&r, 1e9).expect_err("not passive");
    assert_eq!(
        e.message,
        "model not passive: Re(Z) has eigenvalue -1.0000e0 ohm at 0 Hz"
    );
}

/// C6 (R3): `--reduce 2` is too small: the report says more than 3 dB.
#[test]
fn c6_two_states_report_more_than_3_db() {
    let v = Case::new(BOARD, CONFIG, "2", PORTS).json();
    let e = num(&v["results"]["max_error_db"]);
    assert!(e > limit("c6_error_db"), "error {e} dB");
    assert_eq!(v["results"]["max_error_at_hz"], 1e9);
}

/// C7: unknown port: E1141, exit 1, before any other check of the list.
#[test]
fn c7_unknown_port_is_e1141() {
    for ports in ["XYZ", "J1.1:XYZ", "J1.1:J2.1,XYZ:J2.1"] {
        let e = Case::new(BOARD, CONFIG, "20", ports).error();
        assert_eq!((e.code, e.exit), ("E1141", 1));
        assert_eq!(e.message, "port 'XYZ' not found on board");
    }
}

/// E1143: port list with a wrong form, a port twice, both ends the same, copper not connected.
#[test]
fn wrong_port_lists_are_e1143() {
    let cases = [
        ("J1.1", "port 'J1.1' needs the form <plus>:<minus>"),
        (
            "J1.1:J2.1:J3.1",
            "port 'J1.1:J2.1:J3.1' needs the form <plus>:<minus>",
        ),
        (
            "J1.1:J1.1",
            "port 'J1.1:J1.1' has the same terminal at both ends",
        ),
        ("J1.1:J2.1,J1.1:J2.1", "port 'J1.1:J2.1' is given twice"),
    ];
    for (ports, text) in cases {
        let e = Case::new(BOARD, CONFIG, "20", ports).error();
        assert_eq!((e.code, e.exit, e.message.as_str()), ("E1143", 1, text));
    }
    // Two bars without copper between them; ports are config areas.
    let cfg = "[hf]\npeec_grid_mm = 1.0\n\n[[dc_source]]\nname = \"a\"\nlayer = \"F.Cu\"\n\
               from = [5.0, 9.5]\nto = [6.0, 10.5]\ncurrent = 1.0\n\n[[dc_sink]]\nname = \"b\"\nlayer = \"F.Cu\"\n\
               from = [5.0, 12.5]\nto = [6.0, 13.5]\n";
    let e = Case::new("two_bars.kicad_pcb", cfg, "2", "a:b").error();
    assert_eq!(e.code, "E1143");
    assert_eq!(
        e.message,
        "port 'a:b': 'a' and 'b' are not connected by copper"
    );
}

/// E1142: order below the number of ports; the Krylov space ends before the order.
#[test]
fn reduction_failures_are_e1142() {
    let e = Case::new(BOARD, CONFIG, "1", PORTS).error();
    assert_eq!((e.code, e.exit), ("E1142", 1));
    assert_eq!(
        e.message,
        "reduction failed at order 1: order below the number of ports (2)"
    );
    // The currents that meet Kirchhoff's law at the 81 inner nodes span 126 - 81 = 45
    // dimensions; 100 states cannot be reached. Deflation stops between 45 and 100.
    let e = Case::new(BOARD, CONFIG, "100", PORTS).error();
    assert_eq!(e.code, "E1142");
    let rest = e
        .message
        .strip_prefix("reduction failed at order ")
        .expect("prefix");
    let (k, reason) = rest.split_once(": ").expect("order");
    let k: usize = k.parse().expect("number");
    assert!((45..100).contains(&k), "{k}");
    assert_eq!(reason, "Krylov space exhausted (all new vectors deflated)");
}

/// The reduction keeps Z(0) and, with the whole Kirchhoff space (45 states), Z at every
/// frequency.
#[test]
fn reduced_model_keeps_dc_and_converges_to_the_network() {
    let f = full();
    let z0 = f.impedance(0.0).expect("Z");
    let rel = |a: &[C], b: &[C]| {
        let d: f64 = a
            .iter()
            .zip(b)
            .map(|(x, y)| (*x - *y).abs())
            .fold(0.0, f64::max);
        d / b.iter().map(|x| x.abs()).fold(0.0, f64::max)
    };
    let small = f.reduce(2, 1e9).expect("model");
    assert!(rel(&small.impedance(0.0).expect("Z"), &z0) < 1e-12);
    let all = f.reduce(45, 1e9).expect("model");
    for fr in [0.0, 1e3, 1e6, 3e8, 1e9, 1e11] {
        let z = f.impedance(fr).expect("Z");
        assert!(rel(&all.impedance(fr).expect("Z"), &z) < 1e-9, "{fr} Hz");
    }
    // The small model is not the network at 1 GHz (wrong current distribution).
    let z = f.impedance(1e9).expect("Z");
    assert!(rel(&small.impedance(1e9).expect("Z"), &z) > 0.1);
}

/// `--fmax`: the error grid ends there; bad values and options of other tools are E0706.
#[test]
fn fmax_and_usage_errors() {
    let mut case = Case::new(BOARD, CONFIG, "10", PORTS);
    case.opts.fmax = Some("1e8".to_owned());
    let v = case.json();
    let list = v["results"]["errors"].as_array().expect("errors");
    assert_eq!(list.last().expect("last")["freq_hz"], 1e8);
    assert_eq!(v["results"]["fmax_hz"], 1e8);
    for (field, value, text) in [
        (
            "fmax",
            "0",
            "--fmax must be a frequency above 0 Hz, got '0'",
        ),
        (
            "fmax",
            "x",
            "--fmax must be a frequency above 0 Hz, got 'x'",
        ),
        (
            "reduce",
            "0",
            "--reduce must be a whole number of states, at least 1, got '0'",
        ),
        (
            "reduce",
            "2.5",
            "--reduce must be a whole number of states, at least 1, got '2.5'",
        ),
    ] {
        let mut case = Case::new(BOARD, CONFIG, "10", PORTS);
        match field {
            "fmax" => case.opts.fmax = Some(value.to_owned()),
            _ => case.opts.reduce = Some(value.to_owned()),
        }
        let e = case.error();
        assert_eq!((e.code, e.exit, e.message.as_str()), ("E0706", 2, text));
    }
    let mut case = Case::new(BOARD, CONFIG, "10", PORTS);
    case.opts.out = None;
    let e = case.error();
    assert_eq!(
        (e.code, e.message.as_str()),
        (
            "E0706",
            "peec needs --reduce <order>, --ports <plus>:<minus>,... and -o <model.cir>"
        )
    );
    let mut case = Case::new(BOARD, CONFIG, "10", PORTS);
    case.opts.tool = "hf".to_owned();
    case.opts.freq = Some("1".to_owned());
    let e = case.error();
    assert_eq!(
        e.message,
        "--reduce, --ports, --fmax and -o are options of the tool peec, not 'hf'"
    );
}

/// E1145: the model file cannot be written; the error names it.
#[test]
fn unwritable_model_is_e1145() {
    let mut case = Case::new(BOARD, CONFIG, "4", PORTS);
    let out = case.dir.path().join("no-such-dir").join("m.cir");
    case.opts.out = Some(out.clone());
    let e = run(&case.opts).expect_err("error");
    assert_eq!((e.code, e.exit), ("E1145", 1));
    let head = format!("cannot write model '{}': ", out.display());
    assert!(e.message.starts_with(&head), "{}", e.message);
    assert!(!out.exists());
}

/// Same input, same model file (the run time is only in the report).
#[test]
fn same_input_same_model() {
    let a = Case::new(BOARD, CONFIG, "12", PORTS);
    let b = Case::new(BOARD, CONFIG, "12", PORTS);
    a.json();
    b.json();
    let read = |c: &Case| std::fs::read(c.dir.path().join("model.cir")).expect("model");
    assert_eq!(read(&a), read(&b));
}

/// Ports that follow from the others make the model singular: refused.
#[test]
fn e1143_port_that_closes_a_loop() {
    for (ports, last) in [
        ("J1.1:J2.1,J2.1:J1.1", "J2.1:J1.1"),
        ("J1.1:J2.1,J2.1:J3.1,J1.1:J3.1", "J1.1:J3.1"),
    ] {
        let e = Case::new(BOARD, CONFIG, "20", ports).error();
        assert_eq!((e.code, e.exit), ("E1143", 1));
        assert_eq!(
            e.message,
            format!("port '{last}' closes a loop with the ports before it: its voltage follows from them")
        );
    }
}

/// Two ports on one piece of copper without a common terminal: the copper between them is not in
/// the model, one warning. With a common terminal: none.
#[test]
fn ports_without_a_common_terminal_warn() {
    let cfg = "[hf]\npeec_grid_mm = 1.0\n\n[[dc_source]]\nname = \"a\"\nlayer = \"F.Cu\"\n\
               from = [5.0, 9.5]\nto = [6.0, 10.5]\ncurrent = 1.0\n\n[[dc_source]]\nname = \"b\"\n\
               layer = \"F.Cu\"\nfrom = [10.0, 9.5]\nto = [11.0, 10.5]\ncurrent = 1.0\n\n\
               [[dc_sink]]\nname = \"c\"\nlayer = \"F.Cu\"\nfrom = [17.0, 9.5]\n\
               to = [18.0, 10.5]\n\n[[dc_sink]]\nname = \"d\"\nlayer = \"F.Cu\"\n\
               from = [24.0, 9.5]\nto = [25.0, 10.5]\n";
    let warnings = |ports: &str| {
        let v = Case::new("bar.kicad_pcb", cfg, "2", ports).json();
        v["warnings"].as_array().expect("warnings").clone()
    };
    let w = warnings("a:b,c:d");
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].to_string().contains(
            "ports 'a:b' and 'c:d' are on the same copper without a common terminal: the model \
             has no connection between them"
        ),
        "{w:?}"
    );
    assert!(warnings("a:b,c:b").is_empty());
}

/// SPICE names have no case: pins that differ only in case get a number.
#[test]
fn pin_names_differ_without_case() {
    let names = ["in".to_owned(), "IN".to_owned()];
    assert_eq!(prima::pin_names(&names), ["p_in", "p_IN_2"]);
}

/// The size guard counts the factors of all shifts that are kept: one factor of this network fits
/// below the limit, the eight of order 40 do not.
#[test]
fn size_guard_counts_every_kept_factor() {
    let f = prima::Full {
        segments: vec![(0, usize::MAX, 1.0); 12_000],
        inductance: Vec::new(),
        elements: Vec::new(),
        nodes: 1,
        port_nodes: vec![(0, usize::MAX)],
        ports: Vec::new(),
        terminals: Vec::new(),
        grid_mm: 0.1,
        warnings: Vec::new(),
    };
    let e = f.reduce(40, 1e9).expect_err("error");
    assert_eq!(e.code, "E0950");
}

/// LoHuWiKa#414: 126 segments, 83 unknown nodes, 2 of them ports: 126 - 83 + 2 = 45 independent
/// currents meet Kirchhoff's law. Order 45 is exact, there is no 46th state.
#[test]
fn orders_above_the_independent_currents_are_e1142() {
    let v = Case::new(BOARD, CONFIG, "45", PORTS).json();
    let e = num(&v["results"]["max_error_db"]);
    assert!(e < 0.01, "{e} dB");
    for order in ["46", "50", "59"] {
        let e = Case::new(BOARD, CONFIG, order, PORTS).error();
        assert_eq!(
            (e.code, e.message.as_str()),
            (
                "E1142",
                "reduction failed at order 45: Krylov space exhausted (all new vectors deflated)"
            )
        );
    }
}

/// LoHuWiKa#414: a source on a pad and the pad itself are one copper node, so one pin.
#[test]
fn two_names_of_one_node_are_one_pin() {
    let cfg = format!(
        "{CONFIG}\n[[dc_source]]\nname = \"VIN\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
         [[dc_sink]]\nname = \"OUT\"\npad = \"J2.1\"\n"
    );
    let v = Case::new(BOARD, &cfg, "10", "VIN:J2.1,J1.1:J3.1").json();
    let r = &v["results"]["reduced"];
    assert_eq!(r["pins"], serde_json::json!(["p_VIN", "p_J2_1", "p_J3_1"]));
    assert_eq!(r["ports"][1]["name"], "J1.1:J3.1");
    assert_eq!(r["ports"][1]["plus_pin"], "p_VIN");
    let e = Case::new(BOARD, &cfg, "10", "VIN:J1.1").error();
    assert_eq!(
        e.message,
        "port 'VIN:J1.1': 'VIN' and 'J1.1' are the same copper node"
    );
}

/// LoHuWiKa#414: a frequency near the smallest number of the machine made an endless grid.
#[test]
fn fmax_outside_its_range_is_a_usage_error() {
    for value in ["1e-320", "1e-4", "1e16", "1e300"] {
        let mut case = Case::new(BOARD, CONFIG, "20", PORTS);
        case.opts.fmax = Some(value.to_owned());
        let e = case.error();
        assert_eq!((e.code, e.exit), ("E0706", 2));
        assert_eq!(
            e.message,
            format!("--fmax must be from 1e-3 Hz to 1e15 Hz, got '{value}'")
        );
    }
}
