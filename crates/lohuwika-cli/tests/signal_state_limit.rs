// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#150: `min` and `max` of a signal with `tau`, limits of its low-pass state.

use crate::support;

use support::{cli, meas_value, Run, Scratch, Table, ROOT};

/// `generic_sig_test`: signal `x`, target `V(in)`, `tau` 1 ms, limits as in `limits`.
fn part(limits: &str) -> String {
    let pin = |n: &str| format!("[[pins]]\nname = \"{n}\"\nrole = \"analog\"\n\n");
    let number = |n: &str, v: &str| {
        format!(
            "[[parameters]]\nname = \"{n}\"\ntype = \"real\"\nunit = \"V\"\ndefault = \"{v}\"\n\n"
        )
    };
    format!(
        "format_version = \"0.2\"\n[part]\nid = \"generic_sig_test\"\nname = \"Signal\"\n\
         version = \"0.1.0\"\ncategory = \"analog/filter\"\ndescription = \"Test part.\"\n\
         author = \"The LoHuWiKa Authors\"\nlicense = \"CC-BY-4.0\"\nquality = \"draft\"\n\
         [part.source]\nkind = \"estimate\"\ntitle = \"Test fixture\"\n\n{}{}{}{}\
         [model]\nkind = \"behavioral\"\n\n[[model.signals]]\nname = \"x\"\nexpr = \"V(in)\"\n\
         tau = \"1 ms\"\n{limits}unit = \"V\"\n\n[[model.outputs]]\nname = \"o\"\n\
         source = \"voltage\"\nnodes = [\"out\", \"0\"]\nexpr = \"x\"\n",
        pin("in"),
        pin("out"),
        pin("sup"),
        number("top", "5 V") + &number("low", "-2 V"),
    )
}

/// `run` of `body` with the part, `in` driven by `drive`.
fn run(limits: &str, card: &str, drive: &str, lines: &str) -> Run {
    let mut s = Scratch::new();
    let dir = s.path("lib");
    std::fs::create_dir_all(dir.join("parts")).expect("folder");
    let manifest = format!("{ROOT}/crates/lohuwika-cli/tests/data/limits/lib/library.toml");
    std::fs::copy(manifest, dir.join("library.toml")).expect("manifest");
    std::fs::write(dir.join("parts/generic_sig_test.toml"), part(limits)).expect("part");
    let net = s.write(
        "t.cir",
        &format!(
            "t\nV1 in 0 {drive}\nV2 sup 0 PWL(0 4 10m 4 11m 3)\nX1 in out sup generic_sig_test \
             {card}\nR1 out 0 1k\n{lines}"
        ),
    );
    let r = cli(&["run", "--library", &dir.to_string_lossy(), &net]);
    std::fs::remove_dir_all(&dir).expect("remove");
    r
}

/// Times and values of the signal.
fn signal(r: &Run) -> Vec<(f64, f64)> {
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let t = Table::parse(&r.out);
    let column = |name: &str| &t.cols[name];
    let (time, x) = (column("time"), column("s(x1.x)"));
    assert_eq!(x, column("v(out)"));
    time.iter().copied().zip(x.iter().copied()).collect()
}

/// 10 V from 0 on, -10 V from 3 ms on.
const STEP: &str = "PWL(0 0 1n 10 3m 10 3.00001m -10)";
const TRAN: &str = ".tran 10u 8m\n";
const BOTH: &str = "min = \"-2 V\"\nmax = \"5 V\"\n";

/// Exact signal of the drive [`STEP`] with the limits -2 V and 5 V.
fn exact(t: f64) -> f64 {
    let e = |t: f64| lohuwika_math::exp(-t / 1e-3);
    if t < 3e-3 {
        (10.0 * (1.0 - e(t))).min(5.0)
    } else {
        (-10.0 + 15.0 * e(t - 3e-3)).max(-2.0)
    }
}

#[test]
fn c1_the_signal_stops_at_its_limits() {
    for (limits, card) in [
        (BOTH, ""),
        ("min = \"{low}\"\nmax = \"{top}\"\n", ""),
        ("min = \"{low}\"\nmax = \"{top}\"\n", "top=5 low=-2"),
    ] {
        let x = signal(&run(limits, card, STEP, TRAN));
        for &(t, v) in &x {
            assert!((-2.0..=5.0).contains(&v), "{t}: {v}");
            assert!((v - exact(t)).abs() < 0.01, "{t}: {v} {}", exact(t));
        }
        let at = |v: f64| x.iter().filter(|p| p.1 == v).count();
        assert!(at(5.0) > 10 && at(-2.0) > 10);
    }
}

#[test]
fn one_limit_leaves_the_other_side_free() {
    let x = signal(&run("max = \"5 V\"\n", "", STEP, TRAN));
    assert!(x.iter().all(|p| p.1 <= 5.0));
    assert!(x.iter().any(|p| p.1 < -9.0));
    let x = signal(&run("min = \"-2 V\"\n", "", STEP, TRAN));
    assert!(x.iter().all(|p| p.1 >= -2.0));
    assert!(x.iter().any(|p| p.1 > 9.0));
}

#[test]
fn c2_without_limits_the_state_winds_up() {
    let x = signal(&run("", "", STEP, TRAN));
    let top = x.iter().map(|p| p.1).fold(0.0, f64::max);
    assert!(
        (top - 10.0 * (1.0 - lohuwika_math::exp(-3.0))).abs() < 0.01,
        "{top}"
    );
    assert!(x.iter().any(|&(t, v)| (v - exact(t)).abs() > 1.0));
}

#[test]
fn a_limit_follows_the_supply() {
    let limits = "min = \"0 V\"\nmax = \"{V(sup) - 1}\"\n";
    let x = signal(&run(limits, "", "10", ".tran 10u 12m\n"));
    for &(t, v) in &x {
        let supply = 4.0 - ((t - 10e-3) / 1e-3).clamp(0.0, 1.0);
        assert!((v - (supply - 1.0)).abs() < 1e-6, "{t}: {v}");
    }
}

#[test]
fn a_limit_follows_a_current() {
    // The output drives 1 kOhm: V(out) = x, so x = 1 + 500 Ohm * x / 1 kOhm = 2 V at the limit.
    let limits = "max = \"{1 - 500 * I(out)}\"\n";
    let x = signal(&run(limits, "", "10", ".tran 10u 12m\n"));
    let last = x.last().expect("row").1;
    assert!((last - 2.0).abs() < 1e-6, "{last}");
}

#[test]
fn the_operating_point_is_the_limited_target() {
    for (drive, want) in [("10", 5.0), ("3", 3.0), ("-7", -2.0)] {
        let r = run(BOTH, "", drive, ".op\n");
        let line = r.out.lines().find_map(|l| l.strip_prefix("v(out),"));
        let v: f64 = line
            .expect("v(out)")
            .split(',')
            .next()
            .expect("value")
            .parse()
            .expect("number");
        assert!((v - want).abs() < 1e-6, "{drive}: {v}");
    }
}

#[test]
fn limits_that_cross_while_running_are_their_middle() {
    // max = V(sup) - 5 = -1 V below min = 0 V.
    let x = signal(&run(
        "min = \"0 V\"\nmax = \"{V(sup) - 5}\"\n",
        "",
        "10",
        TRAN,
    ));
    assert!(x.iter().all(|p| (p.1 + 0.5).abs() < 1e-6), "{x:?}");
}

#[test]
fn c3_parameters_that_cross_are_an_error() {
    let r = run("min = \"{low}\"\nmax = \"{top}\"\n", "low=6", STEP, TRAN);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let text = "error[E0211]: min of signal 'x' must not be above max\n";
    assert!(r.err.ends_with(text), "{}", r.err);
}

/// Errors of the format check. A test here, not fixtures in `library/tests/invalid`: the old C++
/// program does not know the keys, and at most a quarter of its comparison may be left out.
#[test]
fn c3_errors_of_the_part_file() {
    let above = "error[E0034]: `min` of signal `x` is above its `max`";
    let old = "error[E0003]: `min` of signal `x` needs format_version `0.2`";
    let no_state = "error[E0004]: `max` of signal `x` needs `tau`: there is no state to limit";
    let unit = "error[E0031]: ";
    for (key, from, to, want) in [
        ("min", "min = \"-2 V\"", "min = \"6 V\"", above),
        (
            "min",
            "format_version = \"0.2\"",
            "format_version = \"0.1\"",
            old,
        ),
        ("max", "tau = \"1 ms\"\nmin = \"-2 V\"\n", "", no_state),
        ("max", "max = \"5 V\"", "max = \"5 A\"", unit),
    ] {
        let mut s = Scratch::new();
        let text = part(BOTH).replacen(from, to, 1);
        assert_ne!(text, part(BOTH));
        let file = s.write("generic_sig_test.toml", &text);
        let line = 1 + text
            .lines()
            .position(|l| l.starts_with(&format!("{key} = ")))
            .expect("key");
        let mut found = lohuwika_libformat::diag::Diagnostics::new();
        lohuwika_libformat::part::check_part_file(&file, "p.toml", &mut found);
        let all: Vec<String> = found
            .items()
            .iter()
            .filter(|d| d.severity == lohuwika_libformat::diag::Severity::Error)
            .map(|d| {
                format!(
                    "{}:{}: error[{}]: {}",
                    d.loc.file, d.loc.line, d.code, d.message
                )
            })
            .collect();
        assert_eq!(all.len(), 1, "{all:?}");
        assert!(
            all[0].starts_with(&format!("p.toml:{line}: {want}")),
            "{all:?}"
        );
    }
}

/// Gain 10, 10 ms with ten times the input the output can follow, then 0.1 V at 1 kHz.
fn overdrive(library: &str) -> Run {
    let mut s = Scratch::new();
    let net = s.write(
        "o.cir",
        "t\nVP vp 0 15\nVN vn 0 -15\nVI a 0 PWL(0 13.5 10m 13.5 10.0001m 0)\n\
         VS in a SIN(0 0.1 1k 10.0001m)\nX1 in inn out vp vn generic_opamp\nR1 inn 0 1k\n\
         R2 out inn 9k\n.tran 1u 13m\n.meas tran first find v(out) at=10.1001m\n\
         .meas tran up max v(out) from=11m to=13m\n.meas tran down min v(out) from=11m to=13m\n",
    );
    cli(&["run", "--library", library, &net])
}

#[test]
fn c4_c5_c6_opamp_after_an_overdrive() {
    let shipped = format!("{ROOT}/library");
    let r = overdrive(&shipped);
    assert_eq!(r.code, 0, "{}", r.err);
    // 100 us after the overdrive: 1 V * sin(36 deg).
    let first = meas_value(&r.err, "first");
    assert!((first - 0.5878).abs() < 0.02, "{first}");
    let peak = (meas_value(&r.err, "up"), meas_value(&r.err, "down"));
    assert!((peak.0 - peak.1 - 2.0).abs() < 0.01, "{peak:?}");
    // C5: the limit after the pole, as before, is still saturated 3 ms later.
    let s = Scratch::new();
    let dir = s.path("lib");
    std::fs::create_dir_all(dir.join("parts")).expect("folder");
    let manifest = format!("{ROOT}/crates/lohuwika-cli/tests/data/limits/lib/library.toml");
    std::fs::copy(manifest, dir.join("library.toml")).expect("manifest");
    let text =
        std::fs::read_to_string(format!("{shipped}/parts/generic_opamp.toml")).expect("part");
    let old = text
        .replacen(
            "min = \"{V(vneg) + v_headroom}\"\nmax = \"{V(vpos) - v_headroom}\"\n",
            "",
            1,
        )
        .replacen(
            "expr = \"v_target\"",
            "expr = \"limit(v_target, V(vneg) + v_headroom, V(vpos) - v_headroom)\"",
            1,
        );
    std::fs::write(dir.join("parts/generic_opamp.toml"), old).expect("copy");
    let r = overdrive(&dir.to_string_lossy());
    let test = cli(&[
        "library-test",
        &dir.to_string_lossy(),
        "--part",
        "generic_opamp",
    ]);
    std::fs::remove_dir_all(&dir).expect("remove");
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(meas_value(&r.err, "down") > 13.0, "{}", r.err);
    assert_eq!(test.code, 1);
    let failed = "error[E0206]: part generic_opamp test overdrive_recovery probe V(out): got 13.4";
    assert!(
        test.out.contains(failed) || test.err.contains(failed),
        "{}",
        test.out
    );
}
