// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Parts `generic_relay` and `generic_button_push` (LoHuWiKa#015): `ctl015_cNN` is check CNN of
//! the ticket. Reference values: `data/relay_button/reference.py`.

use crate::balance;
use crate::part_file;
use crate::support;

use std::fs;

use balance::{
    broken, detected, energy, every_row, into, kcl, probes, square, Checked, Flow, OPEN,
};
use part_file::{
    close, finite, last, reference, refused, refuses_a_vendor_id, run, signal, table, value, Case,
    PartFile,
};
use support::{cli, Table, ROOT};

const RELAY: &str = "controls/generic_relay.toml";
const BUTTON: &str = "controls/generic_button_push.toml";
/// Largest error of the time of a state change. The result file has 10 digits.
const EXACT: f64 = 1e-9;
/// Coil pulse of 12 V from 1 ms to 31 ms.
const PULSE: &str = "pulse(0 12 1m 1u 1u 30m 1)";

/// Value of the reference at `at`.
fn want(at: &str) -> f64 {
    value(&reference("relay_button"), at)
}

/// Relay with the coil voltage `coil`, 10 V at `com` and 10 Ohm at both contacts.
fn relay(settings: &str, coil: &str, tran: &str) -> String {
    format!(
        "V1 c 0 {coil}\nV2 com 0 10\nX1 c 0 com no nc generic_relay {settings}\n\
         R1 no 0 10\nR2 nc 0 10\n{tran}"
    )
}

/// Button between 1 V and 1 Ohm.
fn button(settings: &str, stim: &str, tran: &str) -> String {
    format!("V1 a 0 1\nX1 a b generic_button_push {settings}\nR1 b 0 1\n{stim}\n{tran}")
}

const PRESS: &str = ".stim X1 pressed steps 0:0 1m:1 5m:0";

/// Changes of a column that has only whole numbers: time and new value. The row before has the
/// old value, both rows are at most 0.1 ns apart.
fn changes(t: &Table, column: &str) -> Vec<(f64, f64)> {
    let (time, y) = (t.col("time"), t.col(column));
    let k = (1..y.len()).filter(|&k| y[k] != y[k - 1]);
    k.map(|k| (time[k], y[k])).collect()
}

fn all(t: &Table, column: &str, value: f64) {
    let bad = t.col(column).iter().find(|v| **v != value);
    assert!(bad.is_none(), "{column} = {bad:?}");
}

#[test]
fn ctl015_c01_the_parts_are_in_the_library() {
    for (file, id, tests) in [
        (RELAY, "generic_relay", 2),
        (BUTTON, "generic_button_push", 3),
    ] {
        let text = fs::read_to_string(format!("{ROOT}/library/parts/{file}")).expect("part");
        assert!(text.contains(&format!("\nid = \"{id}\"\n")), "{id}");
        assert!(text.contains("\nquality = \"draft\"\n"), "{id}");
        let r = cli(&["library-test", &format!("{ROOT}/library"), "--part", id]);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", r.out);
        let last = format!(
            "library-test: {tests} passed, 0 failed, 0 parts skipped, 0 parts without test"
        );
        assert_eq!(r.out.lines().last(), Some(last.as_str()));
    }
}

#[test]
fn ctl015_c02_an_id_without_generic_is_refused() {
    refuses_a_vendor_id(BUTTON);
}

#[test]
fn ctl015_c06_unknown_probe() {
    let body = button("", ".probe s(X1.nothing)", ".tran 10u 1m");
    let r = run(&body);
    let text = "t.cir:5: error: .probe: expected v(net) or i(name)\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", text));
}

/// 0 to 0.4 V and back with 1 V/s, thresholds 0.2 V and 0.1 V.
#[test]
fn ctl015_c15_pull_in_and_drop_out() {
    let set = "v_pull_in=0.2 v_drop_out=0.1";
    let body = relay(set, "PWL(0 0 0.4 0.4 0.8 0)", ".tran 1m 0.8 0 1m");
    let t = table(&body);
    let at = |name: &str| want(&format!("/ramp/{name}"));
    let states = [
        (at("pull_in"), 1.0),
        (at("closes"), 2.0),
        (at("drop_out"), 3.0),
        (at("opens"), 0.0),
    ];
    let contact = [(at("closes"), 1.0), (at("opens"), 0.0)];
    for (column, want) in [
        ("s(x1.state)", states.as_slice()),
        ("s(x1.contact_closed)", contact.as_slice()),
    ] {
        let found = changes(&t, column);
        assert_eq!(found.len(), want.len(), "{found:?}");
        for (f, w) in found.iter().zip(want) {
            assert!((f.0 - w.0).abs() <= EXACT && f.1 == w.1, "{f:?}, not {w:?}");
        }
    }
    // The state changes where the current of the coil reaches the threshold.
    let amps = t.col("s(x1.coil_current)");
    let state = t.col("s(x1.state)");
    for (new, threshold) in [(1.0, 0.2 / 360.0), (3.0, 0.1 / 360.0)] {
        let k = state.iter().position(|s| *s == new).expect("state");
        close(amps[k], threshold, 1e-7);
    }
}

#[test]
fn ctl015_c16_between_the_thresholds() {
    // 6 V: above the drop-out voltage of 2 V, below the pull-in voltage of 8 V.
    let t = table(&relay("", "PWL(0 0 1m 6)", ".tran 0.1m 50m 0 0.1m"));
    all(&t, "s(x1.state)", 0.0);
    all(&t, "s(x1.contact_closed)", 0.0);
    close(last(&t, "s(x1.coil_current)"), 6.0 / 360.0, 1e-6);
    // The same voltage holds a relay that is operated.
    let t = table(&relay(
        "",
        "PWL(0 12 30m 12 30.1m 6)",
        ".tran 0.1m 60m 0 0.1m",
    ));
    assert_eq!(last(&t, "s(x1.state)"), 2.0);
    assert_eq!(last(&t, "s(x1.contact_closed)"), 1.0);
}

#[test]
fn ctl015_c17_time_constant_of_the_coil() {
    let t = table(&relay("", "pulse(0 12 0 1n 1n 1 2)", ".tran 5u 20m 0 5u"));
    let (time, amps) = (t.col("time"), t.col("s(x1.coil_current)"));
    let level = 12.0 / 360.0 * (1.0 - lohuwika_math::exp(-1.0));
    let k = amps.iter().position(|i| *i >= level).expect("level");
    let part = (level - amps[k - 1]) / (amps[k] - amps[k - 1]);
    let tau = time[k - 1] + part * (time[k] - time[k - 1]);
    close(tau, want("/tau"), 1e-3);
}

#[test]
fn ctl015_c18_drop_out_above_pull_in() {
    for volts in ["8", "9"] {
        let r = run(&relay(&format!("v_drop_out={volts}"), "0", ".tran 1m 10m"));
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
        assert!(r.err.contains(&format!("/library/parts/{RELAY}:")));
        let text = "error[E1472]: generic_relay: limit 'v_drop_out_below_v_pull_in': min must \
                    not be above max\n";
        assert!(r.err.ends_with(text), "{}", r.err);
        assert_eq!(r.err.lines().count(), 1, "{}", r.err);
    }
}

/// Bounces of the switch number `k` with the seed `seed`: times after the switch.
fn bounces(seed: u32, k: usize) -> Vec<f64> {
    let at = |n: usize| want(&format!("/bounce_seed_{seed}/{k}/{n}"));
    (0..6).map(at).collect()
}

/// The first switch and its bounces against the reference, then the second ones.
fn bounces_like(found: &[(f64, f64)], seed: u32, first: f64) {
    assert_eq!(found.len(), 14, "{found:?}");
    for (k, group) in found.chunks(7).enumerate() {
        let new = if k == 0 { first } else { 1.0 - first };
        assert_eq!(group[0].1, new);
        for (n, ((time, v), dt)) in group[1..].iter().zip(bounces(seed, k)).enumerate() {
            assert!((time - group[0].0 - dt).abs() <= EXACT, "{time}, {dt}");
            assert_eq!(*v, if n % 2 == 0 { 1.0 - new } else { new });
            assert!(time - group[0].0 < 1e-3);
        }
    }
}

#[test]
fn ctl015_c19_bounce_of_the_relay() {
    let body = relay(
        "+bounce bounce_count=3 seed=5",
        PULSE,
        ".tran 0.1m 50m 0 0.1m",
    );
    let (a, b) = (run(&body), run(&body));
    assert_eq!((a.code, a.err.as_str()), (0, ""));
    assert_eq!(a.out, b.out);
    let t = Table::parse(&a.out);
    bounces_like(&changes(&t, "s(x1.contact_closed)"), 5, 1.0);
    assert_eq!(t.at("s(x1.contact_closed)", 30e-3), 1.0);
    // The state does not bounce.
    assert_eq!(changes(&t, "s(x1.state)").len(), 4);
}

#[test]
fn ctl015_c20_another_seed_other_times() {
    let body = |seed| {
        relay(
            &format!("+bounce seed={seed}"),
            PULSE,
            ".tran 0.1m 50m 0 0.1m",
        )
    };
    let [five, six] = [5, 6].map(|s| changes(&table(&body(s)), "s(x1.contact_closed)"));
    bounces_like(&six, 6, 1.0);
    let differ =
        (1..7).filter(|k| ((five[*k].0 - five[0].0) - (six[*k].0 - six[0].0)).abs() > 1e-6);
    assert_eq!(differ.count(), 6);
}

/// Without the feature the contact switches once; its parameters warn.
#[test]
fn no_bounce_without_the_feature() {
    let t = table(&relay("", PULSE, ".tran 0.1m 50m 0 0.1m"));
    assert_eq!(changes(&t, "s(x1.contact_closed)").len(), 2);
    let r = run(&relay("seed=5", PULSE, ".tran 0.1m 50m"));
    let text = "t.cir:4: warning: parameter 'seed' of part 'generic_relay' has no effect: \
                feature 'bounce' is off\n";
    assert_eq!((r.code, r.err.as_str()), (0, text));
}

#[test]
fn ctl015_c21_loss_of_the_contact() {
    let body = "V1 c 0 12\nX1 c 0 com no nc generic_relay r_on=20m\nI1 0 com 1\nR1 no 0 1\n\
                R2 nc 0 1\n.tran 0.1m 20m 0 0.1m";
    let t = table(body);
    close(last(&t, "s(x1.i_contact)"), 1.0, 1e-3);
    close(last(&t, "s(x1.v_contact)"), 20e-3, 0.01);
    close(last(&t, "s(x1.p_contact)"), 20e-3, 0.01);
    all(&t, "s(x1.contact_overload)", 0.0);
}

#[test]
fn ctl015_c22_contact_overload() {
    // 10 V / 10 Ohm: 1 A.
    for (limit, over) in [("0.5", 1.0), ("1.1", 0.0)] {
        let set = format!("i_contact_max={limit}");
        let t = table(&relay(&set, "12", ".tran 0.1m 20m 0 0.1m"));
        assert_eq!(last(&t, "s(x1.contact_overload)"), over);
        if over == 0.0 {
            all(&t, "s(x1.contact_overload)", 0.0);
        }
    }
}

/// A coil that is on in the operating point: released there, pull-in at time 0.
#[test]
fn coil_on_from_the_start() {
    let t = table(&relay("", "12", ".tran 0.1m 20m 0 0.1m"));
    let found = changes(&t, "s(x1.state)");
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].0 <= EXACT && (found[1].0 - 7e-3).abs() <= EXACT);
}

/// A pulse shorter than `t_operate` does not move the contact; a gap shorter than `t_release`
/// does not either.
#[test]
fn short_pulse_and_short_gap() {
    let t = table(&relay(
        "",
        "pulse(0 12 1m 1u 1u 4m 1)",
        ".tran 0.1m 30m 0 0.1m",
    ));
    assert_eq!(changes(&t, "s(x1.state)").len(), 2);
    all(&t, "s(x1.contact_closed)", 0.0);
    let gap = "PWL(0 0 1m 12 30m 12 30.01m 0 33.5m 0 33.51m 24)";
    let t = table(&relay("", gap, ".tran 0.1m 60m 0 0.1m"));
    let states: Vec<f64> = changes(&t, "s(x1.state)").iter().map(|c| c.1).collect();
    assert_eq!(states, [1.0, 2.0, 3.0, 2.0]);
    assert_eq!(changes(&t, "s(x1.contact_closed)").len(), 1);
}

#[test]
fn ctl015_c33_button_pressed() {
    let t = table(&button("", PRESS, ".tran 0.1m 8m 0 0.1m"));
    let found = changes(&t, "s(x1.contact_closed)");
    assert_eq!(found.len(), 2, "{found:?}");
    for (f, w) in found.iter().zip([(1e-3, 1.0), (5e-3, 0.0)]) {
        assert!((f.0 - w.0).abs() <= EXACT && f.1 == w.1, "{f:?}");
    }
    let amps = t.at("s(x1.i_contact)", 3e-3);
    close(amps, 1.0 / 1.02, 1e-6);
    close(t.at("s(x1.v_contact)", 3e-3), amps * 20e-3, 0.01);
    close(t.at("s(x1.p_contact)", 3e-3), amps * amps * 20e-3, 0.01);
    assert_eq!(last(&t, "s(x1.n_transitions)"), 2.0);
}

#[test]
fn ctl015_c34_button_half_pressed() {
    let stim = ".stim X1 pressed ramp 0 0.5 1m 5m";
    let t = table(&button("", stim, ".tran 0.1m 8m 0 0.1m"));
    all(&t, "s(x1.contact_closed)", 0.0);
    all(&t, "s(x1.n_transitions)", 0.0);
}

/// Thresholds 0.6 and 0.4: a ramp of 0.25 per ms up and back.
#[test]
fn thresholds_of_the_button() {
    for (stim, time, closed) in [
        ("ramp 0 1 0 4m", 2.4e-3, 1.0),
        ("ramp 1 0 0 4m", 2.4e-3, 0.0),
    ] {
        let stim = format!(".stim X1 pressed {stim}");
        let t = table(&button("", &stim, ".tran 0.1m 5m 0 0.1m"));
        let (at, v) = *changes(&t, "s(x1.contact_closed)").last().expect("change");
        assert!((at - time).abs() <= EXACT && v == closed, "{at}");
    }
}

#[test]
fn ctl015_c35_normally_closed() {
    let t = table(&button(
        "normally_closed=true",
        PRESS,
        ".tran 0.1m 8m 0 0.1m",
    ));
    let closed = |time| t.at("s(x1.contact_closed)", time);
    assert_eq!([0.0, 0.9e-3, 3e-3, 6e-3].map(closed), [1.0, 1.0, 0.0, 1.0]);
    close(t.at("v(b)", 6e-3), 1.0 / 1.02, 1e-6);
    assert!(t.at("v(b)", 3e-3).abs() < 1e-8);
}

#[test]
fn bounce_of_the_button() {
    for (set, first) in [("", 1.0), ("normally_closed=true", 0.0)] {
        let set = format!("+bounce seed=5 {set}");
        let t = table(&button(&set, PRESS, ".tran 0.1m 8m 0 0.1m"));
        bounces_like(&changes(&t, "s(x1.contact_closed)"), 5, first);
        assert_eq!(last(&t, "s(x1.n_transitions)"), 14.0);
    }
}

#[test]
fn ctl015_c36_no_bounce_is_no_bounce_count() {
    let text = "error[E0202]: parameter 'bounce_count' = 0 outside [1, 50]";
    refused(
        &button("+bounce bounce_count=0", PRESS, ".tran 0.1m 8m"),
        3,
        text,
    );
    refused(
        &relay("+bounce bounce_count=0", "0", ".tran 0.1m 8m"),
        4,
        text,
    );
}

#[test]
fn ctl015_c43_signals() {
    let relay_names = [
        "coil_current",
        "coil_voltage",
        "p_coil",
        "state",
        "contact_closed",
        "i_contact",
        "v_contact",
        "p_contact",
        "contact_overload",
    ];
    let button_names = [
        "contact_closed",
        "i_contact",
        "v_contact",
        "p_contact",
        "n_transitions",
    ];
    let pressed = ".stim X1 pressed constant 1";
    for (body, names, powers) in [
        (
            relay("+bounce", "12", ".tran 10m 1"),
            relay_names.as_slice(),
            ["p_coil", "p_contact"].as_slice(),
        ),
        (
            button("+bounce", pressed, ".tran 10m 1"),
            button_names.as_slice(),
            ["p_contact"].as_slice(),
        ),
    ] {
        let t = table(&body);
        finite(&t);
        for name in names {
            assert!(t.names.contains(&format!("s(x1.{name})")), "{name}");
        }
        for power in powers {
            let p = t.col(&format!("s(x1.{power})"));
            assert!(p.iter().all(|p| *p >= 0.0), "{power}");
            assert!(p[p.len() - 1] > 0.0, "{power}");
        }
    }
}

/// The relay with a coil pulse of 0.5 ms.
fn switched_relay(set: &str) -> String {
    let probes = probes(&["coil_p", "coil_n", "com", "no", "nc"]);
    let lines = format!("{probes}\n.tran 10u 1m");
    relay(set, "pulse(0 12 0.1m 1u 1u 0.5m 1)", &lines)
}

/// The contact between `volts` with the current `amps` is `r_on` or `r_off`.
fn contact(t: &Table, c: &Case, volts: &[f64], amps: &[f64], closed: &[f64]) -> Checked {
    every_row(t, "contact resistance", |k| {
        let ohms = c.value(if closed[k] > 0.5 { "r_on" } else { "r_off" });
        (volts[k] - ohms * amps[k]).abs() <= 1e-6 * volts[k].abs() + ohms * OPEN + 2e-9
    })
}

/// Coil and contacts are two separate circuits. The energy into the coil is its heat and its
/// field; the contacts are resistors, so they only take power.
fn relay_rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["coil_p", "coil_n"], 1e-6, OPEN)?;
    kcl(t, &["com", "no", "nc"], 1e-6, OPEN)?;
    let i = into(t, "coil_p");
    let v = t.col("v(c)");
    let flow = Flow {
        taken: &|k| v[k] * i[k],
        given: &|k| c.value("r_coil") * square(i[k]),
        stored: &|k| 0.5 * c.value("l_coil") * square(i[k]),
    };
    energy("coil energy", t, &flow, 1e-3, 1e-15)?;
    let closed = signal(t, "contact_closed");
    let open: Vec<f64> = closed.iter().map(|x| 1.0 - x).collect();
    for (pin, closed) in [("no", closed), ("nc", &open)] {
        let (com, far, out) = (t.col("v(com)"), t.col(&format!("v({pin})")), into(t, pin));
        let volts: Vec<f64> = com.iter().zip(far).map(|(a, b)| a - b).collect();
        let amps: Vec<f64> = out.iter().map(|i| -i).collect();
        contact(t, c, &volts, &amps, closed)?;
    }
    Ok(())
}

fn probed_button(set: &str, stim: &str) -> String {
    button(set, stim, &format!("{}\n.tran 10u 1m", probes(&["a", "b"])))
}

fn button_rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["a", "b"], 1e-6, OPEN)?;
    let volts: Vec<f64> = t
        .col("v(a)")
        .iter()
        .zip(t.col("v(b)"))
        .map(|(a, b)| a - b)
        .collect();
    contact(t, c, &volts, into(t, "a"), signal(t, "contact_closed"))
}

/// The rules of the runs at the limits find a wrong part. The tests of `support/balance.rs` cover
/// the other rules.
#[test]
fn rules_detect_a_wrong_part() {
    let c = |file: &str, body: &str| PartFile::read(file).case(body);
    let body = switched_relay("l_coil=10m v_pull_in=1 v_drop_out=0.5 t_operate=1u");
    relay_rules(&c(RELAY, &body), &table(&body)).expect("the shipped part");
    for (old, new, rule) in [
        ("r = \"{r_coil}\"", "r = \"{1.01 * r_coil}\"", "coil energy"),
        ("l = \"{l_coil}\"", "l = \"{1.05 * l_coil}\"", "coil energy"),
        (
            "contact ? r_off : r_on",
            "contact ? r_off : 1.01 * r_on",
            "contact resistance",
        ),
    ] {
        let t = broken(RELAY, old, new, &body);
        detected(relay_rules(&c(RELAY, &body), &t), rule);
    }
    let body = probed_button("", ".stim X1 pressed steps 0:0 0.1m:1");
    button_rules(&c(BUTTON, &body), &table(&body)).expect("the shipped part");
    let old = "contact_closed ? r_on : r_off";
    let t = broken(BUTTON, old, "contact_closed ? r_on : 0.9 * r_off", &body);
    detected(button_rules(&c(BUTTON, &body), &t), "contact resistance");
}

/// One run per limit: 36 runs.
mod speed_medium {
    use super::*;

    /// The two coil voltages have to fit each other: a limit of one comes with a fitting other one.
    #[test]
    fn ctl015_c03_every_limit_of_every_parameter_and_drive() {
        let body = |set: &str, _: &str| {
            let extra = match set {
                "v_pull_in=1e-1" => "v_drop_out=0.05",
                "v_drop_out=4e2" => "v_pull_in=450",
                _ => "",
            };
            switched_relay(&format!("{set} {extra}"))
        };
        let runs = PartFile::read(RELAY).checked_at_every_limit(body, relay_rules);
        assert_eq!(runs, 2 * 12);
        let body = |set: &str, stim: &str| {
            let stim = match stim {
                "" => ".stim X1 pressed steps 0:0 0.1m:1 0.6m:0",
                stim => stim,
            };
            probed_button(set, stim)
        };
        let runs = PartFile::read(BUTTON).checked_at_every_limit(body, button_rules);
        assert_eq!(runs, 2 * (5 + 1));
    }
}
