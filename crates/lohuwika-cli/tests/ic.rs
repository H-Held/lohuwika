// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#182: `.ic` with and without `uic` in `lohuwika run`.

use crate::support;

use support::{cli, Run, Scratch, Table, NO_OP_WARNING, SOLVERS};

fn run(name: &str, netlist: &str) -> Run {
    let mut s = Scratch::new();
    let net = s.write(name, netlist);
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 0, "{}", r.err);
    r
}

fn ends(r: &Run, column: &str) -> (f64, f64) {
    let t = Table::parse(&r.out);
    let c = t.col(column);
    (c[0], *c.last().expect("rows"))
}

fn near(got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-3 * want.abs().max(1.0),
        "{got}, want {want}"
    );
}

#[test]
fn rc_charges_from_zero_and_discharges_from_its_initial_voltage() {
    for options in SOLVERS {
        let r = run(
            "ic_charge.cir",
            &format!(
                "a\nV1 in 0 1\nR1 in x 1k\nC1 x 0 1u\n.ic v(x)=0\n{options}.tran 10u 1m\n.end\n"
            ),
        );
        assert_eq!(r.err, "");
        let (first, last) = ends(&r, "v(x)");
        near(first, 0.0);
        near(last, 0.632_121);
        let r = run(
            "ic_discharge.cir",
            &format!("b\nR1 x 0 1k\nC1 x 0 1u\n.ic v(x)=5\n{options}.tran 10u 1m\n.end\n"),
        );
        assert_eq!(r.err, "");
        let (first, last) = ends(&r, "v(x)");
        near(first, 5.0);
        near(last, 1.839_397);
    }
}

#[test]
fn other_nets_follow_the_held_one() {
    let r = run(
        "ic_divider.cir",
        "c\nC1 x 0 1u\nR1 x y 1k\nR2 y 0 1k\n.ic v(x)=5\n.tran 10u 1m\n.end\n",
    );
    near(ends(&r, "v(y)").0, 2.5);
}

#[test]
fn held_net_without_a_dc_path_starts_there_without_a_warning() {
    let r = run(
        "ic_integrator.cir",
        "d\nI1 0 x 1u\nC1 x 0 10n\n.ic v(x)=2\n.tran 1u 1m\n.end\n",
    );
    assert_eq!(r.err, "");
    let (first, last) = ends(&r, "v(x)");
    near(first, 2.0);
    near(last, 2.1);
}

/// Negative: a voltage source wins, with a notice; its own value gives none.
#[test]
fn ic_at_a_voltage_source_is_ignored_with_a_notice() {
    let net = |v: &str, e: &str| {
        format!("e\nV1 in 0 1\nV2 up in 2\nE1 amp 0 in 0 2\nR1 up 0 1k\nR2 amp 0 1k\n.ic v({e})={v}\n.tran 10u 1m\n.end\n")
    };
    for (at, v, want) in [("in", "5", 1.0), ("up", "5", 3.0), ("amp", "5", 2.0)] {
        let r = run("ic_source.cir", &net(v, at));
        assert!(
            r.err.ends_with(&format!(
                "ic_source.cir:7: notice: .ic v({at})=5 ignored: the net is held by a voltage source\n"
            )),
            "{}",
            r.err
        );
        assert_eq!(r.err.lines().count(), 1);
        near(ends(&r, &format!("v({at})")).0, want);
    }
    assert_eq!(run("ic_same.cir", &net("3", "up")).err, "");
}

/// Negative: an ideal inductor to a source does not allow the voltage in DC; the run starts
/// from it all the same.
#[test]
fn value_the_operating_point_does_not_allow_is_the_start() {
    let r = run(
        "ic_lc.cir",
        "f\nV1 in 0 1\nL1 in x 1m\nC1 x 0 1u\nR1 x 0 1k\n.ic v(x)=0\n.tran 1u 100u\n.end\n",
    );
    assert_eq!(r.err, NO_OP_WARNING);
    let t = Table::parse(&r.out);
    assert_eq!(t.col("v(x)")[0], 0.0);
    // Ringing around 1 V: the peak is near 2 V.
    let peak = t.col("v(x)").iter().copied().fold(0.0, f64::max);
    assert!(peak > 1.8 && peak < 2.0, "{peak}");
}

/// Negative: `uic` and `.op` are unchanged.
#[test]
fn uic_and_op_are_unchanged() {
    let rc = "g\nV1 in 0 1\nR1 in x 1k\nC1 x 0 1u\n.ic v(x)=5\n";
    let r = run("ic_uic.cir", &format!("{rc}.tran 10u 1m uic\n.end\n"));
    let t = Table::parse(&r.out);
    assert_eq!((t.col("v(in)")[0], t.col("v(x)")[0]), (0.0, 5.0));
    let r = run("ic_op.cir", &format!("{rc}.op\n.end\n"));
    let x = r.out.lines().find_map(|l| l.strip_prefix("v(x),"));
    near(
        x.and_then(|v| v.strip_suffix(",V"))
            .expect("v(x)")
            .parse()
            .expect("number"),
        1.0,
    );
}
