// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#316: `l_vs_current` and the bead tables of a library part count in a netlist.
//!
//! References are calculated by hand from the tables of the parts, never with the engine.

mod support;

use std::f64::consts::PI;
use std::fmt::Write as _;

use support::{cli, unique_temp_dir, Run, Scratch, Table, ROOT, SOLVERS};

/// `l_vs_current` of `generic_inductor_gapped_ferrite` in A and H.
const GAPPED: [(f64, f64); 5] = [
    (0.0, 10e-6),
    (2.0, 9.7e-6),
    (3.0, 9.3e-6),
    (4.0, 8e-6),
    (5.0, 6e-6),
];
/// Flux of the gapped inductor at 5 A: 19.7 + 9.5 + 8.65 + 7 uVs.
const FLUX_5A: f64 = 44.85e-6;
/// Current at 50 uVs: 5 A + (50 - 44.85) / 6 A.
const PEAK: f64 = 5.0 + 5.15 / 6.0;
const NOTE: &str =
    " A above the last l_vs_current point (5 A); inductance of the last point used\n";

fn library() -> String {
    format!("{ROOT}/library")
}

fn run_with(library: &str, options: &[&str], body: &str) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("t\n{body}\n.end\n"));
    let mut args = vec!["run", "--library", library];
    args.extend(options);
    args.push(&path);
    let mut r = cli(&args);
    r.err = r.err.replace(&path, "t.cir");
    r
}

fn run(body: &str) -> Run {
    let r = run_with(&library(), &[], body);
    assert_eq!(r.code, 0, "{}", r.err);
    r
}

fn last(t: &Table, name: &str) -> f64 {
    *t.cols[name].last().expect("rows")
}

/// Flux of the gapped inductor by the trapezoids of its table, odd in the current.
fn flux(amps: f64) -> f64 {
    let x = amps.abs();
    let mut sum = 0.0;
    for w in GAPPED.windows(2) {
        let ((i0, l0), (i1, l1)) = (w[0], w[1]);
        let to = x.clamp(i0, i1);
        let l = l0 + (l1 - l0) * (to - i0) / (i1 - i0);
        sum += 0.5 * (l0 + l) * (to - i0);
    }
    (sum + 6e-6 * (x - 5.0).max(0.0)).copysign(amps)
}

/// Library with the part `id` of the shipped library, changed; removed at the end.
struct OnePart(std::path::PathBuf);

impl OnePart {
    fn new(id: &str, edits: &[(&str, &str)]) -> Self {
        let read = |file: &str| std::fs::read_to_string(format!("{ROOT}/library/{file}"));
        let mut text = read(&format!("parts/{id}.toml")).expect("part");
        for (old, new) in edits {
            assert!(text.contains(old), "{old}");
            text = text.replacen(old, new, 1);
        }
        let lib = Self(unique_temp_dir("lohuwika-316"));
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

const TABLE: &str = "l_vs_current = [[\"0 A\", \"10 uH\"], [\"2 A\", \"9.7 uH\"], \
                     [\"3 A\", \"9.3 uH\"], [\"4 A\", \"8 uH\"], [\"5 A\", \"6 uH\"]]\n";
const RAMP: &str = "V1 a 0 1\nX1 a 0 generic_inductor_gapped_ferrite -dcr\n.tran 100n 50u uic\n";

/// C1: the netlist of the report, for each solver and both signs; the note comes once.
#[test]
fn c1_the_current_follows_the_flux_of_the_table() {
    assert!((flux(5.0) - FLUX_5A).abs() < 1e-15);
    for solver in SOLVERS {
        for (nodes, sign) in [("a 0", 1.0), ("0 a", -1.0)] {
            let r = run(&format!(
                "{}{solver}",
                RAMP.replace("a 0 gen", &format!("{nodes} gen"))
            ));
            let i = last(&Table::parse(&r.out), "i(x1.l1)");
            assert!(
                (i - sign * PEAK).abs() < 1e-3 * PEAK,
                "{solver}{nodes}: {i}"
            );
            assert_eq!(r.err.lines().count(), 1, "{}", r.err);
            assert!(r.err.starts_with("notice: x1.l1: current 5."), "{}", r.err);
            assert!(r.err.ends_with(NOTE), "{}", r.err);
        }
    }
}

/// C5: a table without a slope, and a part without a table, give the 5 A of a constant 10 uH.
#[test]
fn c5_a_constant_table_gives_the_constant_inductance() {
    let flat = "l_vs_current = [[\"0 A\", \"10 uH\"], [\"9 A\", \"10 uH\"]]\n";
    for table in [flat, ""] {
        let lib = OnePart::new("generic_inductor_gapped_ferrite", &[(TABLE, table)]);
        for solver in SOLVERS {
            let r = run_with(&lib.dir(), &[], &format!("{RAMP}{solver}"));
            assert_eq!((r.code, r.err.as_str()), (0, ""));
            let i = last(&Table::parse(&r.out), "i(x1.l1)");
            assert!((i - 5.0).abs() < 1e-3, "{table}{solver}: {i}");
        }
    }
}

/// Over a cycle +1 V, -1 V, +1 V the current goes to +peak, -peak and back to 0. The energy at
/// the peak is the integral of i L(i): 19.6 + 23.71667 + 30.16667 + 31.33333 uJ up to 5 A
/// (Simpson, exact for these cubics) and 3 (peak^2 - 25) uJ above. Nothing is left at the end.
#[test]
fn a_closed_current_cycle_has_no_net_energy() {
    let stored = (19.6 + 23.0 + 43.0 / 60.0 + 30.0 + 1.0 / 6.0 + 31.0 + 1.0 / 3.0) * 1e-6
        + 3e-6 * (PEAK * PEAK - 25.0);
    let body = "V1 a 0 PWL(0 1 50u 1 50.001u -1 150u -1 150.001u 1 200u 1)\n\
                X1 a 0 generic_inductor_gapped_ferrite -dcr\n.tran 50n 200u uic\n\
                .options reltol=1e-6\n";
    // Trapezoid sum of i dPhi: T h^2 / 12 max|i''|, with i'' = -L'/L^3 at 1 V, L' = 2 uH/A.
    let quadrature = 200e-6 * 50e-9 * 50e-9 / 12.0 * 2e-6 / (6e-6 * 6e-6 * 6e-6);
    let limit = quadrature + 1e-5 * stored;
    for solver in SOLVERS {
        let t = Table::parse(&run(&format!("{body}{solver}")).out);
        let (time, v, i) = (t.col("time"), t.col("v(a)"), t.col("i(x1.l1)"));
        let (mut energy, mut at_peak) = (0.0, None);
        for k in 1..time.len() {
            let volts = 0.5 * (v[k] + v[k - 1]);
            energy += volts * 0.5 * (i[k] + i[k - 1]) * (time[k] - time[k - 1]);
            if at_peak.is_none() && time[k] >= 50e-6 {
                at_peak = Some(energy);
            }
        }
        let at_peak = at_peak.expect("a row at 50 us");
        assert!((at_peak - stored).abs() < limit, "{solver}: {at_peak} J");
        assert!(energy.abs() < limit, "{solver}: {energy} J left");
        assert!(last(&t, "i(x1.l1)").abs() < 1e-3, "{solver}");
        let low = i.iter().copied().fold(0.0, f64::min);
        assert!((low + PEAK).abs() < 1e-3 * PEAK, "{solver}: {low}");
    }
}

/// `--shoot`: around 4 A the flux of the table rises as the integral of the voltage, in every
/// row of the steady state. With a constant 10 uH it would not.
#[test]
fn shooting_uses_the_table() {
    let body = "V1 in 0 PULSE(2 6 0 1n 1n 4.999u 10u)\nR1 in a 1\n\
                X1 a 0 generic_inductor_gapped_ferrite -dcr\n.tran 10n 20u\n";
    let r = run_with(&library(), &["--shoot", "10u"], body);
    assert_eq!(r.code, 0, "{}", r.err);
    let text: Vec<&str> = r.out.lines().filter(|l| !l.starts_with('#')).collect();
    let t = Table::parse(&text.join("\n"));
    let (time, v, i) = (t.col("time"), t.col("v(a)"), t.col("i(x1.l1)"));
    let (mut volt_seconds, mut worst, mut linear) = (0.0, 0.0_f64, 0.0_f64);
    for k in 1..time.len() {
        volt_seconds += 0.5 * (v[k] + v[k - 1]) * (time[k] - time[k - 1]);
        worst = worst.max((flux(i[k]) - flux(i[0]) - volt_seconds).abs());
        linear = linear.max((10e-6 * (i[k] - i[0]) - volt_seconds).abs());
    }
    // About 2 V for 5 us: 8 uVs up and down.
    assert!(worst < 0.02e-6, "{worst} Vs");
    assert!(linear > 1e-6, "{linear} Vs");
    assert!(volt_seconds.abs() < 0.02e-6, "steady: {volt_seconds} Vs");
}

/// A given `inductance` is the value at 0 A, the table scales with it: at 20 uH, 50 uVs are
/// 39.4 up to 2 A and 10.6 = 19.4 x - 0.4 x^2 above.
#[test]
fn a_given_inductance_scales_the_table() {
    let above = (19.4 - (19.4_f64 * 19.4 - 1.6 * 10.6).sqrt()) / 0.8;
    let r = run(&format!(
        "{}.param l=10u\n.step param l list 10u 20u\n",
        RAMP.replace("-dcr", "inductance={l} -dcr")
    ));
    let mut ends = std::collections::BTreeMap::new();
    let mut lines = r.out.lines();
    let names: Vec<&str> = lines.next().expect("header").split(',').collect();
    let column = names
        .iter()
        .position(|n| *n == "i(x1.l1)")
        .expect("current");
    for l in lines {
        let cells: Vec<&str> = l.split(',').collect();
        ends.insert(
            cells[0].to_owned(),
            cells[column].parse::<f64>().expect("number"),
        );
    }
    assert!((ends["1"] - PEAK).abs() < 1e-3 * PEAK, "{ends:?}");
    assert!((ends["2"] - 2.0 - above).abs() < 1e-3 * 2.55, "{ends:?}");
}

/// Magnitude in ohms at the current source of 1 A `ac`, and the messages.
fn ohms(hz: &str, amps: &str, part: &str) -> (f64, String) {
    let r = run(&format!(
        "I1 0 a DC {amps} AC 1\nX1 a 0 {part}\n.ac lin 1 {hz} {hz}\n"
    ));
    let db = last(&Table::parse(&r.out), "mag_db(a)");
    (lohuwika_math::powf(10.0, db / 20.0), r.err)
}

/// `.ac`: the inductance of the table at the operating point; above the table one note.
#[test]
fn small_signal_inductance_at_the_operating_point() {
    let w = 2.0 * PI * 1e5;
    let part = "generic_inductor_gapped_ferrite -dcr";
    for (amps, henries) in [("0", 10e-6), ("3", 9.3e-6), ("-3", 9.3e-6), ("4.5", 7e-6)] {
        let (z, err) = ohms("100k", amps, part);
        assert!((z / (w * henries) - 1.0).abs() < 1e-6, "{amps}: {z}");
        assert_eq!(err, "");
    }
    let (z, err) = ohms("100k", "6", part);
    assert!((z / (w * 6e-6) - 1.0).abs() < 1e-6, "{z}");
    assert_eq!(err, format!("notice: x1.l1: current 6{NOTE}"));
}

/// C2: the bead of the report at 100 MHz, and between and outside of the points.
#[test]
fn c2_bead_impedance_of_the_tables() {
    let bead = "generic_ferrite_bead -dcr";
    for (hz, amps, want) in [
        ("100meg", "0", 105.0),
        ("100meg", "1", 15.0),
        ("100meg", "3", 4.0),
        ("100meg", "-3", 4.0),
        ("10meg", "0", 40.0),
        ("10meg", "2", 40.0 * 6.0 / 105.0),
    ] {
        let (z, err) = ohms(hz, amps, bead);
        assert!((z / want - 1.0).abs() < 1e-6, "{hz} {amps}: {z}");
        assert_eq!(err, "");
    }
    // The DC resistance comes on top. The phase is that of 0.5 uH parallel to 120 Ohm: the
    // resistance has the part X / sqrt(X^2 + R^2) of the impedance.
    let x = 2.0 * PI * 1e8 * 0.5e-6;
    let real = 4.0 * x / (x * x + 120.0 * 120.0).sqrt();
    let want = (16.0 + 2.0 * real * 0.05 + 0.05 * 0.05).sqrt();
    let (z, _) = ohms("100meg", "3", "generic_ferrite_bead");
    assert!((z / want - 1.0).abs() < 1e-6, "{z}");
    // Twice the values of the model: twice the table.
    let (z, _) = ohms(
        "100meg",
        "3",
        &format!("{bead} inductance=1u resistance=240"),
    );
    assert!((z / 8.0 - 1.0).abs() < 1e-6, "{z}");
    // Below 1 MHz the factor of 1 MHz holds: 5 Ohm / |j X parallel to R|.
    let x = 2.0 * PI * 1e6 * 0.5e-6;
    let factor = 5.0 * (x * x + 120.0 * 120.0).sqrt() / (x * 120.0);
    let (z, _) = ohms("1k", "0", bead);
    assert!((z / (x * 1e-3 * factor) - 1.0).abs() < 1e-6, "{z}");
}

#[test]
fn a_bead_above_its_table_is_noted_once() {
    let (z, err) = ohms("100meg", "5", "generic_ferrite_bead -dcr");
    assert!((z / 4.0 - 1.0).abs() < 1e-6, "{z}");
    let want = "notice: x1: current 5 A above the last z_vs_current point (3 A); impedance of \
                the last point used\n";
    assert_eq!(err, want);
}

/// Nyquist: a passive two-pole has the noise 4 k T Re(Z). Re(Z) at 3 A as in C2.
#[test]
fn bead_noise_belongs_to_its_impedance() {
    let r = run("I1 0 a 3\nX1 a 0 generic_ferrite_bead -dcr\n.noise v(a) I1 lin 1 100meg 100meg\n");
    let x = 2.0 * PI * 1e8 * 0.5e-6;
    let real = 4.0 * x / (x * x + 120.0 * 120.0).sqrt();
    let want = (4.0 * 1.380_649e-23 * 300.15 * real).sqrt();
    let got = last(&Table::parse(&r.out), "onoise_v_per_rthz");
    assert!((got / want - 1.0).abs() < 1e-6, "{got} and {want}");
}

const BEAD: &str = ": warning: x1: z_vs_frequency and z_vs_current of part \
                    'generic_ferrite_bead' have no effect: ";

/// C3: a transient cannot use the bead tables; `.op` does not need them.
#[test]
fn c3_bead_tables_in_a_transient_give_a_warning() {
    let body = "V1 a 0 1\nR1 a b 1\nX1 b 0 generic_ferrite_bead\nX2 b 0 generic_ferrite_bead\n";
    let r = run(&format!("{body}.tran 1n 10n\n"));
    let why = "a transient has no impedance over frequency, L and R of the model count\n";
    let one = format!("t.cir:4{BEAD}{why}");
    let two = one.replace("cir:4", "cir:5").replace("x1:", "x2:");
    assert_eq!(r.err, format!("{one}{two}"));
    assert_eq!(run(&format!("{body}.op\n")).err, "");
}

/// C3: a bead whose model is no L parallel to R.
#[test]
fn c3_bead_with_another_model_gives_a_warning() {
    let lib = OnePart::new(
        "generic_ferrite_bead",
        &[(
            "type = \"R\"\nnodes = [\"p\", \"n1\"]",
            "type = \"R\"\nnodes = [\"p\", \"n\"]",
        )],
    );
    let body = "I1 0 a 3 AC 1\nX1 a 0 generic_ferrite_bead\n.ac lin 1 1meg 1meg\n";
    let r = run_with(&lib.dir(), &[], body);
    let why = "the model needs one L and one R parallel to it\n";
    assert_eq!((r.code, r.err), (0, format!("t.cir:3{BEAD}{why}")));
}

const COUPLED: &str = "V1 a 0 SIN(0 100 100k){ac}\nX1 a 0 b 0 generic_inductor_coupled -dcr\n\
                       R2 b 0 1k\n";

/// C3: the engine couples only constant inductances; `coupling = 0` leaves two single ones.
#[test]
fn c3_coupled_windings_keep_their_inductance_with_a_warning() {
    let want = "t.cir:3: warning: x1: l_vs_current of part 'generic_inductor_coupled' has no \
                effect: coupled inductances are constant\n";
    for (ac, analysis) in [("", ".tran 10n 10u\n"), (" AC 1", ".ac lin 1 1k 1k\n")] {
        let r = run(&format!("{}{analysis}", COUPLED.replace("{ac}", ac)));
        assert_eq!(r.err, want, "{analysis}");
    }
    assert_eq!(
        run(&format!("{}.op\n", COUPLED.replace("{ac}", ""))).err,
        ""
    );

    // 1 V for 40 us: 20.65 uVs to 7 A, 8.55 to 10 A, 7.8 to 13 A, 3 left: 2.4 x - 0.075 x^2.
    let lib = OnePart::new(
        "generic_inductor_coupled",
        &[("coupling = -0.6", "coupling = 0")],
    );
    let body =
        "V1 a 0 1\nX1 a 0 b 0 generic_inductor_coupled -dcr\nR2 b 0 1k\n.tran 100n 40u uic\n";
    let above = (2.4 - (2.4_f64 * 2.4 - 0.3 * 3.0).sqrt()) / 0.15;
    for solver in SOLVERS {
        let r = run_with(&lib.dir(), &[], &format!("{body}{solver}"));
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        let i = last(&Table::parse(&r.out), "i(x1.l1)");
        assert!((i - 13.0 - above).abs() < 1e-3 * i, "{solver}: {i}");
    }
}

/// C3: a table that belongs to no single inductor.
#[test]
fn c3_a_table_for_two_inductors_gives_a_warning() {
    let second = "[[model.elements]]\nname = \"L2\"\ntype = \"L\"\nnodes = [\"p\", \"n1\"]\n\
                  params = { l = \"1 H\" }\n\n[[model.elements]]\n";
    let lib = OnePart::new(
        "generic_inductor_gapped_ferrite",
        &[("[[model.elements]]\n", second)],
    );
    let r = run_with(&lib.dir(), &[], RAMP);
    let want = "t.cir:3: warning: x1: l_vs_current of part 'generic_inductor_gapped_ferrite' \
                has no effect: the model needs one element of type L, it has 2\n";
    assert_eq!((r.code, r.err.as_str()), (0, want));
}

/// `library-test` and `lohuwika test` see the table: 5.858 A passes, 5 A fails.
#[test]
fn both_test_commands_use_the_table() {
    let bench = |amps: &str| {
        format!(
            "[[tests]]\nname = \"ramp\"\nanalysis = \"tran\"\nstop = \"50 us\"\nstep = \"100 ns\"\n\
             features = {{ dcr = false }}\n\n\
             [[tests.stimulus]]\nname = \"v\"\nnodes = [\"p\", \"0\"]\nsource = \"voltage\"\n\
             waveform = \"pulse\"\nv1 = 0\nv2 = \"1 V\"\ndelay = 0\nrise = \"1 ns\"\n\
             fall = \"1 ns\"\nwidth = \"1 s\"\nperiod = \"2 s\"\n\n\
             [[tests.stimulus]]\nname = \"g\"\nnodes = [\"n\", \"0\"]\nsource = \"voltage\"\n\
             waveform = \"dc\"\nvalue = 0\n\n\
             [[tests.expect]]\nprobe = \"I(p)\"\nat = \"50 us\"\nvalue = \"{amps} A\"\n\
             rel_tol = 0.002\n\n[[tests]]\nname = \"rl_step\"\n"
        )
    };
    let mut s = Scratch::new();
    s.write("ramp.cir", &format!("t\n{RAMP}.end\n"));
    for (amps, code) in [("5.8583", 0), ("5", 1)] {
        let new = bench(amps);
        let lib = OnePart::new(
            "generic_inductor_gapped_ferrite",
            &[("[[tests]]\nname = \"rl_step\"\n", &new)],
        );
        let r = cli(&["library-test", &lib.dir()]);
        assert_eq!(r.code, code, "{}", r.out);
        let passed = r
            .out
            .contains("PASS generic_inductor_gapped_ferrite ramp\n");
        assert_eq!(passed, code == 0, "{}", r.out);

        let mut text = "netlist = \"ramp.cir\"\n".to_owned();
        let _ = write!(
            text,
            "\n[[tests]]\nname = \"peak\"\nrun = {{ analysis = \"tran\", stop = \"50 us\" }}\n\
             expect = [{{ probe = \"i(x1.l1)\", at = \"50 us\", min = \"{} A\", max = \"{} A\" }}]\n",
            amps.parse::<f64>().expect("number") * 0.998,
            amps.parse::<f64>().expect("number") * 1.002,
        );
        let project = s.write("p.lohuwika.toml", &text);
        let r = cli(&["test", "--library", &library(), &project]);
        assert_eq!(r.code == 0, code == 0, "{}{}", r.out, r.err);
    }
}
