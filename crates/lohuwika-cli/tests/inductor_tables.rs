// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#316: `l_vs_current` and the bead tables of a library part count in a netlist.
//!
//! References are calculated by hand from the tables of the parts, never with the engine.

use crate::support;

use std::f64::consts::PI;
use std::fmt::Write as _;

use lohuwika_math::complex::Complex;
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

/// `.loop`: T = 100 R / (R + Z) with R = 1 Ohm and Z of the table at the DC current.
#[test]
fn the_loop_gain_uses_the_tables() {
    let gain = |part: &str, amps: &str, hz: &str| {
        let body = format!(
            "E1 a 0 0 x 100\nX1 a b {part} -dcr\nR1 b 0 1\nI1 b 0 {amps}\nVp b x 0\n.loop Vp\n\
             .ac lin 1 {hz} {hz}\n"
        );
        let r = run_with(&library(), &["--ac-format", "ri"], &body);
        assert_eq!(r.code, 0, "{}", r.err);
        let t = Table::parse(&r.out);
        let got = Complex::new(last(&t, "re(loop)"), last(&t, "im(loop)"));
        let notes = r.err.lines().filter(|l| !l.contains(" margin: "));
        (got, notes.map(|l| format!("{l}\n")).collect::<String>())
    };
    let of = |z: Complex| Complex::from(100.0) / (Complex::ONE + z);
    let gapped = "generic_inductor_gapped_ferrite";
    let note = format!("notice: x1.l1: current 6{NOTE}");
    for (amps, henries, notes) in [
        ("0", 10e-6, ""),
        ("3", 9.3e-6, ""),
        ("6", 6e-6, note.as_str()),
    ] {
        let (got, err) = gain(gapped, amps, "100k");
        let want = of(Complex::new(0.0, 2.0 * PI * 1e5 * henries));
        assert!(
            (got - want).abs() < 1e-6 * want.abs(),
            "{amps}: {got:?} {want:?}"
        );
        assert_eq!(err, notes);
    }
    // The bead at 100 MHz: the magnitude of the table, the phase of 0.5 uH parallel to 120 Ohm.
    let x = Complex::new(0.0, 2.0 * PI * 1e8 * 0.5e-6);
    let plain = x * 120.0 / (x + Complex::from(120.0));
    for (amps, ohms) in [("0", 105.0), ("3", 4.0)] {
        let (got, err) = gain("generic_ferrite_bead", amps, "100meg");
        let want = of(plain * (ohms / plain.abs()));
        assert!(
            (got - want).abs() < 1e-6 * want.abs(),
            "{amps}: {got:?} {want:?}"
        );
        assert_eq!(err, "");
    }
}

/// Poles and zeros in rad/s, and the messages.
fn roots(library: &str, body: &str) -> ([Vec<Complex>; 2], String) {
    let r = run_with(library, &[], body);
    assert_eq!(r.code, 0, "{}", r.err);
    let list = |kind: &str| {
        let rows = r.out.lines().filter(|l| l.starts_with(kind));
        let number = |t: &str| 2.0 * PI * t.parse::<f64>().expect("number");
        rows.map(|l| {
            let cells: Vec<&str> = l.split(',').collect();
            Complex::new(number(cells[1]), number(cells[2]))
        })
        .collect()
    };
    ([list("pole"), list("zero")], r.err)
}

/// The two roots of `s^2 + b s + c` by their sum and product.
#[track_caller]
fn quadratic(got: &[Complex], b: f64, c: f64) {
    assert_eq!(got.len(), 2, "{got:?}");
    let (sum, product) = (got[0] + got[1], got[0] * got[1]);
    assert!((sum + Complex::from(b)).abs() < 1e-6 * b, "{got:?}");
    assert!((product - Complex::from(c)).abs() < 1e-6 * c, "{got:?}");
}

const POLES: &str = "poles and zeros need constant elements, L and R of the model count\n";

/// `.pz`: a filter with a bead keeps its poles, those of L and R of the model, at every DC
/// current, also above the table; one warning per bead and no notice about the table.
/// Rs + s L R / (s L + R) + 1 / (s C) = 0 gives s^2 L C (Rs + R) + s (Rs R C + L) + R = 0, and
/// the zero is at -R / L.
#[test]
fn poles_of_a_filter_with_a_bead_are_those_of_its_model() {
    let (l, r, c, rs) = (0.5e-6, 120.0, 100e-9, 10.05);
    for amps in ["0", "3", "5"] {
        let ([poles, zeros], err) = roots(
            &library(),
            &format!(
                "V1 in 0 0\nR1 in a 10\nX1 a out generic_ferrite_bead\nC1 out 0 100n\n\
                 I1 out 0 {amps}\n.pz in 0 out 0 vol pz\n"
            ),
        );
        let first = l * c * (rs + r);
        quadratic(&poles, (rs * r * c + l) / first, r / first);
        assert_eq!(zeros.len(), 1, "{zeros:?}");
        let zero = zeros[0] + Complex::from(r / l);
        assert!(zero.abs() < 1e-6 * r / l, "{zeros:?}");
        assert_eq!(err, format!("t.cir:4{BEAD}{POLES}"));
    }
}

/// `.pz`: the inductance of `l_vs_current` at the operating point, s^2 L C + s R C + 1 = 0;
/// above the table one notice.
#[test]
fn poles_with_the_inductance_at_the_operating_point() {
    let note = format!("notice: x1.l1: current 6{NOTE}");
    for (amps, henries, notes) in [
        ("0", 10e-6, ""),
        ("3", 9.3e-6, ""),
        ("6", 6e-6, note.as_str()),
    ] {
        let ([poles, zeros], err) = roots(
            &library(),
            &format!(
                "V1 in 0 0\nR1 in a 1\nX1 a out generic_inductor_gapped_ferrite -dcr\n\
                 C1 out 0 1u\nI1 out 0 {amps}\n.pz in 0 out 0 vol pz\n"
            ),
        );
        quadratic(&poles, 1.0 / henries, 1.0 / (henries * 1e-6));
        assert!(zeros.is_empty(), "{zeros:?}");
        assert_eq!(err, notes);
    }
}

/// `.pz`: both tables in one part. The bead tables have no effect, `l_vs_current` counts:
/// 0.25 uH at 3 A, and its notice above 4 A.
#[test]
fn poles_of_a_bead_with_l_vs_current() {
    let table = "l_vs_current = [[\"0 A\", \"0.5 uH\"], [\"3 A\", \"0.25 uH\"], \
                 [\"4 A\", \"0.2 uH\"]]\n[[features]]\n";
    let lib = OnePart::new("generic_ferrite_bead", &[("[[features]]\n", table)]);
    let above = "notice: x1.l1: current 5 A above the last l_vs_current point (4 A); inductance \
                 of the last point used\n";
    for (amps, henries, note) in [("3", 0.25e-6, ""), ("5", 0.2e-6, above)] {
        let ([_, zeros], err) = roots(
            &lib.dir(),
            &format!(
                "V1 in 0 0\nX1 in out generic_ferrite_bead -dcr\nR1 out 0 10\n\
                 I1 out 0 {amps}\n.pz in 0 out 0 vol pz\n"
            ),
        );
        let want = 120.0 / henries;
        assert_eq!(zeros.len(), 1, "{zeros:?}");
        assert!(
            (zeros[0] + Complex::from(want)).abs() < 1e-6 * want,
            "{zeros:?}"
        );
        assert_eq!(err, format!("t.cir:3{BEAD}{POLES}{note}"));
    }
}

/// LoHuWiKa#346: `.ac`, `.loop` and `.noise` use the bead tables and say that `l_vs_current` of
/// the same part does not count. The result is that of the part without `l_vs_current`.
#[test]
fn small_signal_of_a_bead_with_l_vs_current_gives_a_warning() {
    let table = "l_vs_current = [[\"0 A\", \"0.5 uH\"], [\"3 A\", \"0.25 uH\"]]\n[[features]]\n";
    let both = OnePart::new("generic_ferrite_bead", &[("[[features]]\n", table)]);
    let bead = OnePart::new("generic_ferrite_bead", &[]);
    let want = "t.cir:3: warning: x1: l_vs_current of part 'generic_ferrite_bead' has no effect: \
                the bead tables of the part count\n";
    let noise = "t.cir:4: notice: .noise: library parts only have the noise of their resistors, \
                 diodes, transistors and switches, an op-amp has no input noise\n\
                 integrated output noise: ";
    for (analysis, more) in [
        (".ac lin 1 100meg 100meg", ""),
        (".noise v(a) I1 lin 1 100meg 100meg", noise),
    ] {
        let body = format!("I1 0 a 3 AC 1\nX1 a 0 generic_ferrite_bead\n{analysis}\n");
        let r = run_with(&both.dir(), &[], &body);
        let plain = run_with(&bead.dir(), &[], &body);
        assert_eq!((r.code, plain.code), (0, 0), "{analysis}");
        assert_eq!(r.err, format!("{want}{}", plain.err), "{analysis}");
        assert!(plain.err.starts_with(more), "{}", plain.err);
        assert_eq!(plain.err.is_empty(), more.is_empty(), "{}", plain.err);
        assert_eq!(r.out, plain.out, "{analysis}");
    }
    // Without an L parallel to an R the bead tables do not count: the curve does.
    let other = "type = \"R\"\nnodes = [\"p\", \"n1\"]";
    let edits = [
        ("[[features]]\n", table),
        (other, &other.replace("n1", "n")),
    ];
    let lib = OnePart::new("generic_ferrite_bead", &edits);
    let body = "I1 0 a 3 AC 1\nX1 a 0 generic_ferrite_bead\n.ac lin 1 1meg 1meg\n";
    let r = run_with(&lib.dir(), &[], body);
    let why = "the model needs one L and one R parallel to it\n";
    assert_eq!((r.code, r.err), (0, format!("t.cir:3{BEAD}{why}")));
}

/// `.pz`: what has no poles is named, not the bead before it; tables that no analysis can use
/// give their one warning.
#[test]
fn pole_zero_messages_of_other_parts() {
    let body = "V1 in 0 0\nX1 in a generic_ferrite_bead\nR1 a 0 1k\n\
                E1 out 0 a 0 laplace=exp(-s*1m)\nR2 out 0 1k\n.pz in 0 out 0 vol pz\n";
    let r = run_with(&library(), &[], body);
    let want = format!(
        "t.cir:3{BEAD}{POLES}t.cir: error E1182: .pz: element e1 (model e) has a delay or an own \
         function of the frequency: no finite list of poles and zeros\n"
    );
    assert_eq!((r.code, r.err, r.out), (1, want, String::new()));

    let body = "V1 in 0 0\nR1 in a 1\nX1 a 0 b 0 generic_inductor_coupled -dcr\nR2 b 0 1k\n\
                .pz in 0 b 0 vol pol\n";
    // TC-328-1: coupled windings use the table, so no warning is left.
    assert_eq!(roots(&library(), body).1, "");

    let other = [(
        "type = \"R\"\nnodes = [\"p\", \"n1\"]",
        "type = \"R\"\nnodes = [\"p\", \"n\"]",
    )];
    let lib = OnePart::new("generic_ferrite_bead", &other);
    let body = "V1 in 0 0\nX1 in b generic_ferrite_bead\nR1 b 0 1\n.pz in 0 b 0 vol pol\n";
    assert_eq!(roots(&lib.dir(), body).1, format!("t.cir:3{BEAD}{POLES}"));
}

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

/// C3: `coupling = 0` leaves two single inductors, each with the table.
/// TC-328-1: coupled windings follow the table too (LoHuWiKa#328). 100 V at 100 kHz give 318 uVs,
/// far above the 45.4 uVs at 17 A, so a transient has the notice of each flux and no warning.
#[test]
fn c3_coupled_windings_use_the_table_without_a_warning() {
    let r = run(&format!("{}.tran 10n 10u\n", COUPLED.replace("{ac}", "")));
    let names: Vec<_> = r.err.lines().map(|l| l.split(':').nth(1)).collect();
    assert_eq!(
        names,
        [Some(" x1.l1 with x1.l2"), Some(" x1.l1")],
        "{}",
        r.err
    );
    for (ac, analysis) in [(" AC 1", ".ac lin 1 1k 1k\n"), ("", ".op\n")] {
        let r = run(&format!("{}{analysis}", COUPLED.replace("{ac}", ac)));
        assert_eq!(r.err, "", "{analysis}");
    }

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

/// `l_vs_current` of `generic_inductor_coupled` in A and H.
const COUPLED_TABLE: [(f64, f64); 5] = [
    (0.0, 3e-6),
    (7.0, 2.9e-6),
    (10.0, 2.8e-6),
    (13.0, 2.4e-6),
    (17.0, 1.8e-6),
];

/// Flux of the coupled part's table by its trapezoids, odd in the current.
fn coupled_flux(amps: f64) -> f64 {
    let x = amps.abs();
    let mut sum = 1.8e-6 * (x - 17.0).max(0.0);
    for w in COUPLED_TABLE.windows(2) {
        let ((i0, l0), (i1, l1)) = (w[0], w[1]);
        let to = x.clamp(i0, i1);
        let l = l0 + (l1 - l0) * (to - i0) / (i1 - i0);
        sum += 0.5 * (l0 + l) * (to - i0);
    }
    sum.copysign(amps)
}

/// LoHuWiKa#328 C1: winding 2 open, both windings driven alike and against each other. With
/// k = -0.6 equal currents cancel in the core and only 40 % of the flux is left; opposite ones
/// add up there.
#[test]
fn coupled_windings_follow_the_flux_of_the_table() {
    let close = |got: f64, want: f64, what: &str| {
        assert!((got - want).abs() < 2e-3 * want.abs(), "{what}: {got}");
    };
    for solver in SOLVERS {
        let end = "generic_inductor_coupled -dcr\n.tran 20n";
        let open = run(&format!(
            "V1 a 0 1\nR2 b 0 1meg\nX1 a 0 b 0 {end} 40u uic\n{solver}"
        ));
        let t = Table::parse(&open.out);
        close(coupled_flux(last(&t, "i(x1.l1)")), 40e-6, "open");
        close(last(&t, "v(b)"), -0.6, "open");
        for (sign, stop, turns) in [(1.0, "8u", 0.0), (-1.0, "30u", 2.0)] {
            let r = run(&format!(
                "V1 a 0 1\nV2 b 0 {sign}\nX1 a 0 b 0 {end} {stop} uic\n{solver}"
            ));
            let t = Table::parse(&r.out);
            let i = last(&t, "i(x1.l1)");
            assert!((last(&t, "i(x1.l2)") - sign * i).abs() < 1e-6 * i);
            let seconds = if sign > 0.0 { 8e-6 } else { 30e-6 };
            let phi = 0.4 * coupled_flux(i) + 0.6 * coupled_flux(turns * i);
            close(phi, seconds, stop);
        }
    }
}

/// LoHuWiKa#328: at 15 A in both windings the core has no flux (3 uH) and each leakage path has
/// 2.1 uH, so L = 0.4 * 2.1 + 0.6 * 3 = 2.64 uH and M = -1.8 uH.
#[test]
fn coupled_windings_have_their_inductance_at_the_operating_point() {
    let body = "V1 in 0 15 AC 1\nR1 in a 1\nI2 0 b 15\nR2 b 0 1meg\n\
                X1 a 0 b 0 generic_inductor_coupled -dcr\n";
    let r = run(&format!("{body}.ac lin 1 10k 10k\n"));
    assert_eq!(r.err, "");
    let t = Table::parse(&r.out);
    let ratio = t.cols["mag_db(b)"][0] - t.cols["mag_db(a)"][0];
    let want = 20.0 * (1.8_f64 / 2.64).log10();
    assert!((ratio - want).abs() < 1e-3, "{ratio} {want}");
    // The slow pole is -R1 / L1; that of winding 2 is far away at 1 megohm.
    let (list, err) = roots(&library(), &format!("{body}.pz in 0 b 0 vol pol\n"));
    assert_eq!(err, "");
    let slow = list[0]
        .iter()
        .map(|z| z.abs())
        .fold(f64::INFINITY, f64::min);
    assert!((slow * 2.64e-6 - 1.0).abs() < 1e-3, "{slow}");
}

/// LoHuWiKa#328: the steady state of `--shoot` has the flux of the table in every row.
#[test]
fn shooting_uses_the_table_of_coupled_windings() {
    let body = "V1 in 0 PULSE(10 18 0 1n 1n 4.999u 10u)\nR1 in a 1\nR2 b 0 0.5\n\
                X1 a 0 b 0 generic_inductor_coupled -dcr\n.tran 10n 20u\n";
    let r = run_with(&library(), &["--shoot", "10u"], body);
    assert_eq!(r.code, 0, "{}", r.err);
    let text: Vec<&str> = r.out.lines().filter(|l| !l.starts_with('#')).collect();
    let t = Table::parse(&text.join("\n"));
    let (time, v) = (t.col("time"), t.col("v(a)"));
    let (one, two) = (t.col("i(x1.l1)"), t.col("i(x1.l2)"));
    let phi = |k: usize| 0.4 * coupled_flux(one[k]) + 0.6 * coupled_flux(one[k] - two[k]);
    let (mut volt_seconds, mut worst, mut linear) = (0.0, 0.0_f64, 0.0_f64);
    for k in 1..time.len() {
        volt_seconds += 0.5 * (v[k] + v[k - 1]) * (time[k] - time[k - 1]);
        worst = worst.max((phi(k) - phi(0) - volt_seconds).abs());
        let constant = 3e-6 * (one[k] - one[0]) - 1.8e-6 * (two[k] - two[0]);
        linear = linear.max((constant - volt_seconds).abs());
    }
    assert!(worst < 0.02e-6, "{worst} Vs");
    assert!(linear > 0.5e-6, "{linear} Vs");
    assert!(volt_seconds.abs() < 0.02e-6, "steady: {volt_seconds} Vs");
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
