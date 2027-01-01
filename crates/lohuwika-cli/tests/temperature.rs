// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#218: `.temp`, `--temp` and the circuit temperature in every command. The formulas are
//! checked on unrounded values in `lohuwika-spice/tests/temperature.rs`; here a divider of
//! 1 kOhm and 1 kOhm with `tc1=1m` shows which temperature a command has used.

use crate::support;

use lohuwika_core::power_monitor::DIETEMP;
use lohuwika_core::sim::circuit::{Settings, Transient};
use lohuwika_spice::import::ImportOptions;
use lohuwika_spice::netlist::{read_spice_text, ReadOptions};
use lohuwika_spice::parts::{build_simulation_with_parts, PartLibrary};
use support::{broken_links, cli, repo_doc, Run, Scratch, ROOT};

const DIVIDER: &str = "t\nV1 a 0 5\nR1 a b 1k\nR2 b 0 1k tc1=1m\n";

/// `lohuwika <command> t.cir <more>`; the file is `t.cir` in the messages.
fn command(name: &str, text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let mut args = vec![name, f.as_str()];
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir");
    r.out = r.out.replace(&f, "t.cir");
    r
}

fn run(text: &str, more: &[&str]) -> Run {
    command("run", text, more)
}

fn accepted(text: &str, more: &[&str]) -> Run {
    let r = run(text, more);
    assert_eq!(r.code, 0, "{}", r.err);
    r
}

/// Voltage of the divider at `celsius`.
fn divider(celsius: f64) -> f64 {
    let r = 1e3 * (1.0 + 1e-3 * (celsius - 27.0));
    5.0 * r / (1e3 + r)
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 2e-9 * want.abs(), "{got} for {want}");
}

/// Value of `name` in the table of `.op`.
fn op(r: &Run, name: &str) -> f64 {
    let start = format!("{name},");
    let line = r.out.lines().find_map(|l| l.strip_prefix(&start));
    let line = line.unwrap_or_else(|| panic!("no {name} in {}", r.out));
    line.split(',')
        .next()
        .expect("value")
        .parse()
        .expect("number")
}

/// Rows of a CSV table without its header.
fn rows(text: &str) -> Vec<Vec<f64>> {
    let row = |l: &str| l.split(',').map(|v| v.parse().expect("number")).collect();
    text.lines().skip(1).map(row).collect()
}

#[test]
fn c1_line_and_option() {
    let text = "t\nI1 0 a 1m\nR1 a 0 1k tc1=1e-3 tc2=1e-6\n.temp 100\n.op\n";
    near(op(&accepted(text, &[]), "v(a)"), 1.078_329);
    let plain = text.replace(".temp 100\n", "");
    near(op(&accepted(&plain, &["--temp", "100"]), "v(a)"), 1.078_329);
    // Without both 27 degC, and no message.
    let r = accepted(&plain, &[]);
    near(op(&r, "v(a)"), 1.0);
    assert_eq!(r.err, "");
    assert_eq!(accepted(&plain, &["--temp", "27"]).out, r.out);
    // The option wins and says so.
    let r = accepted(text, &["--temp", "-40"]);
    near(op(&r, "v(a)"), 1.0 - 0.067 + 0.004_489);
    assert_eq!(
        r.err,
        "t.cir:4: notice: .temp is not used, --temp sets the temperature\n"
    );
    assert_eq!(accepted(text, &["--temp", "100"]).err, "");
}

/// Exit code 1, the message, no table and no file.
fn refused(text: &str, more: &[&str], code: i32, message: &str) {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let csv = s.path("out.csv");
    let mut args = vec!["run", f.as_str(), "-o", csv.to_str().expect("path")];
    args.extend(more);
    let r = cli(&args);
    let err = r.err.replace(&f, "t.cir");
    let err = err.replace("Run 'lohuwika --help' for usage.\n", "");
    assert_eq!((r.code, err), (code, format!("{message}\n")));
    assert_eq!(r.out, "");
    assert!(!csv.exists());
}

#[test]
fn c2_below_absolute_zero() {
    let text = |t: &str| format!("{DIVIDER}.temp {t}\n.op\n");
    refused(
        &text("-300"),
        &[],
        1,
        "t.cir:5: error E0510: temperature below absolute zero: -300",
    );
    refused(
        &text("-273.15"),
        &[],
        1,
        "t.cir:5: error E0510: temperature below absolute zero: -273.15",
    );
    // Wrong lines stay wrong with the option.
    refused(
        &text("-300"),
        &["--temp", "27"],
        1,
        "t.cir:5: error E0510: temperature below absolute zero: -300",
    );
    let r = text("27");
    refused(
        &r,
        &["--temp", "-300"],
        2,
        "lohuwika: error E0510: temperature below absolute zero: -300",
    );
    for wrong in [&["--temp"][..], &["--temp", "warm"], &["--temp", "nan"]] {
        refused(
            &r,
            wrong,
            2,
            "lohuwika: error: option --temp needs a temperature in degC",
        );
    }
    refused(
        &text("25 85"),
        &[],
        1,
        "t.cir:5: error: .temp: expected one temperature in degC",
    );
    refused(
        &text("warm"),
        &[],
        1,
        "t.cir:5: error: .temp: invalid number 'warm'",
    );
    // Just above.
    let cold = "t\nI1 0 a 1m\nR1 a 0 1k tc1=1m\n.temp -273.1\n.op\n";
    near(op(&accepted(cold, &[]), "v(a)"), 1.0 - 0.3001);
}

#[test]
fn c3_two_lines() {
    let text = format!("{DIVIDER}.temp 50\n.op\n.temp 85\n");
    refused(
        &text,
        &[],
        1,
        "t.cir:7: error E0511: .temp given twice (line 5, line 7)",
    );
    refused(
        &text,
        &["--temp", "50"],
        1,
        "t.cir:7: error E0511: .temp given twice (line 5, line 7)",
    );
    refused(
        &text.replace("85", "50"),
        &[],
        1,
        "t.cir:7: error E0511: .temp given twice (line 5, line 7)",
    );
    assert_eq!(accepted(&format!("{DIVIDER}.temp 50\n.op\n"), &[]).err, "");
}

#[test]
fn dc_sweep_of_the_temperature() {
    let text = format!("{DIVIDER}.dc temp -40 85 62.5\n");
    let r = accepted(&text, &[]);
    assert_eq!(r.err, "");
    let table = rows(&r.out);
    let temps: Vec<f64> = table.iter().map(|r| r[0]).collect();
    assert_eq!(temps, [-40.0, 22.5, 85.0]);
    for row in &table {
        near(row[2], divider(row[0]));
    }
    // The sweep wins and says so.
    let notice = "notice: .dc temp sets the temperature, not .temp or --temp\n";
    let other = accepted(&text, &["--temp", "50"]);
    assert_eq!(
        (other.out, other.err),
        (r.out.clone(), format!("t.cir:5: {notice}"))
    );
    let other = accepted(&format!("{text}.temp 50\n"), &[]);
    assert_eq!(
        (other.out, other.err),
        (r.out, format!("t.cir:5: {notice}"))
    );
    refused(
        &format!("{DIVIDER}.dc temp 0 -300 -100\n"),
        &[],
        1,
        "t.cir:5: error E0510: .dc temp: temperature below absolute zero: -300",
    );
    // Another sweep keeps the temperature of the circuit.
    let r = accepted(&format!("{DIVIDER}.dc V1 5 5 1\n.temp 85\n"), &[]);
    near(rows(&r.out)[0][2], divider(85.0));
}

#[test]
fn ac_and_noise() {
    let text = "t\nV1 a 0 0 ac 5\nR1 a b 1k\nR2 b 0 1k tc1=1m\n.ac lin 1 1k 1k\n.temp 85\n";
    let db = |volts: f64| 20.0 * lohuwika_math::ln(volts) / std::f64::consts::LN_10;
    let row = rows(&accepted(text, &[]).out).remove(0);
    assert!(
        row.iter().any(|v| (v - db(divider(85.0))).abs() < 1e-8),
        "{row:?}"
    );
    let off = accepted(&text.replace(".temp 85\n", ""), &[]);
    assert!(rows(&off.out)[0].iter().any(|v| (v - db(2.5)).abs() < 1e-8));

    // sqrt(4 k T R(T)).
    let text = "t\nI1 out 0 0\nR1 out 0 1k tc1=1m\n.noise v(out) I1 dec 1 1 1k\n";
    let density = |r: &Run| rows(&r.out)[0][1];
    let want = |t: f64, r: f64| (4.0 * 1.380_649e-23 * (t + 273.15) * r).sqrt();
    let hot = accepted(text, &["--temp", "127"]);
    assert!(
        (density(&hot) / want(127.0, 1100.0) - 1.0).abs() < 1e-8,
        "{}",
        hot.out
    );
    assert_eq!(hot.err.matches("notice").count(), 0, "{}", hot.err);
    assert!((density(&accepted(text, &[])) / want(27.0, 1e3) - 1.0).abs() < 1e-8);
}

/// `.pz` works at the operating point of the temperature.
#[test]
fn poles_follow_the_temperature() {
    let pole = |text: &str, t: &str| {
        let r = accepted(text, &["--temp", t]);
        let line = r.out.lines().find_map(|l| l.strip_prefix("pole,"));
        let hz = line.and_then(|l| l.split(',').next()).expect("pole");
        (hz.parse::<f64>().expect("number"), r.err)
    };
    let hz = |siemens: f64| -siemens / (2.0 * std::f64::consts::PI * 1e-6);
    // The resistor with `tc1`.
    let text = format!("{DIVIDER}C1 b 0 1u\n.pz a 0 b 0 vol pol\n");
    for (t, r2) in [("27", 1000.0), ("127", 1100.0)] {
        let (got, err) = pole(&text, t);
        assert!((got / hz(1e-3 + 1.0 / r2) - 1.0).abs() < 1e-8, "{got}");
        assert_eq!(err, "");
    }
    // 1 mA through a diode: (I + Is) / Vt, Is is far below.
    let text = "t\nI1 0 a 1m\nD1 a 0 d\nC1 a 0 1u\n.model d d(is=1e-15)\n.pz a 0 a 0 cur pol\n";
    for (t, kelvin) in [("27", 300.15), ("77", 350.15)] {
        let vt = 0.02585 / 300.15 * kelvin;
        let (got, _) = pole(text, t);
        assert!((got / hz(1e-3 / vt) - 1.0).abs() < 1e-6, "{got}");
    }
    // Devices without a temperature are named here too.
    let (_, err) = pole(
        &format!("{DIVIDER}C1 b 0 1u\nQ1 0 0 0 q\n.model q npn\n.pz a 0 b 0 vol pol\n"),
        "85",
    );
    assert!(
        err.contains("the temperature has no effect on q1 (q)"),
        "{err}"
    );
    let cold = format!("{DIVIDER}C1 b 0 1u\n.pz a 0 b 0 vol pol\n.temp -300\n");
    refused(
        &cold,
        &[],
        1,
        "t.cir:7: error E0510: temperature below absolute zero: -300",
    );
}

/// Measurements without stored rows (LoHuWiKa#321) give the values of the full run.
#[test]
fn runs_that_keep_no_rows() {
    let library = format!("{ROOT}/library");
    let text =
        format!("{DIVIDER}X1 a 0 generic_resistor\nD1 b 0 d\n.model d d(is=1e-9)\n{TRANSIENT}");
    let vb = |more: &[&str]| {
        let all = [&["--library", library.as_str()], more].concat();
        measured(&accepted(&text, &all))
    };
    let hot = vb(&["--temp", "85"]);
    assert_eq!(hot, vb(&["--temp", "85", "--record", "none"]));
    let cold = vb(&["--record", "none"]);
    assert!(cold[0] - hot[0] > 0.05, "{cold:?} {hot:?}");
}

const TRANSIENT: &str = ".tran 1u 100u\n.meas tran vb avg v(b)\n";

/// Results of `vb`, one per run.
fn measured(r: &Run) -> Vec<f64> {
    let all = format!("{}{}", r.err, r.out);
    let cells = |l: &str| {
        l.split('|')
            .map(|c| c.trim().to_owned())
            .collect::<Vec<_>>()
    };
    let value = |l: &str| {
        let c = cells(l);
        let k = c.iter().position(|c| c == "vb")?;
        c.get(k + 1)?.parse().ok()
    };
    all.lines().filter_map(value).collect()
}

fn close(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g / w - 1.0).abs() < 1e-5, "{got:?} for {want:?}");
    }
}

#[test]
fn transient_fast_and_steps() {
    let text = format!("{DIVIDER}{TRANSIENT}");
    for more in [&["--temp", "85"][..], &["--temp", "85", "--fast"]] {
        close(&measured(&accepted(&text, more)), &[divider(85.0)]);
    }
    close(&measured(&accepted(&text, &[])), &[divider(27.0)]);
    // A stepped parameter in `.temp`; the notice about q1 comes once.
    let steps = format!(
        "{text}.param t=27\n.temp {{t}}\n.step param t list 27 50 85\nQ1 0 0 0 q\n.model q npn\n"
    );
    let r = accepted(&steps, &[]);
    close(&measured(&r), &[27.0, 50.0, 85.0].map(divider));
    let notice = "t.cir:8: notice: the temperature has no effect on q1 (q)\n";
    assert_eq!(r.err.matches(notice).count(), 1, "{}", r.err);
    // The option holds for all steps, and says so.
    let r = accepted(&steps, &["--temp", "85"]);
    close(&measured(&r), &[divider(85.0); 3]);
    assert!(
        r.err
            .contains("t.cir:8: notice: .temp is not used, --temp sets the temperature\n"),
        "{}",
        r.err
    );
    // Steps of a value keep the temperature.
    let r = accepted(
        &format!(
            "{}.temp 85\n.param r=1k\n.step param r list 1k 1k\n",
            text.replace("R2 b 0 1k", "R2 b 0 {r}")
        ),
        &[],
    );
    close(&measured(&r), &[divider(85.0); 2]);
}

/// The value stays, only its coefficient changes: the steps must not reuse the circuit.
#[test]
fn steps_of_a_coefficient() {
    let text = DIVIDER.replace("tc1=1m", "tc1={k}");
    let r = accepted(
        &format!("{text}{TRANSIENT}.param k=1m\n.step param k list 1m 2m\n.temp 127\n"),
        &[],
    );
    let vb = |r2: f64| 5.0 * r2 / (1e3 + r2);
    close(&measured(&r), &[vb(1100.0), vb(1200.0)]);
}

/// The resistor with `tc1` has a tolerance too, and keeps its temperature.
#[test]
fn monte_carlo_and_worst_case() {
    let text = format!("{DIVIDER}{TRANSIENT}.tol r1 0\n.tol r2 10\n");
    for (more, runs) in [(&["--wc"][..], 2), (&["--mc", "4"], 4)] {
        let all = [more, &["--temp", "127"]].concat();
        let r = accepted(&text, &all);
        assert!(r.out.starts_with("run,r1,r2,time,v(a),v(b),"), "{}", r.out);
        let mut table = rows(&r.out);
        table.retain(|row| row[3] > 0.0);
        let mut values: Vec<f64> = table.iter().map(|row| row[2]).collect();
        values.dedup();
        assert_eq!(values.len(), runs, "{values:?}");
        for row in &table {
            // The column has the value at 27 degC.
            let r2 = 1.1 * row[2];
            assert!((899.9..1100.1).contains(&row[2]) && row[1] == 1000.0);
            assert!(
                (row[5] / (5.0 * r2 / (1e3 + r2)) - 1.0).abs() < 1e-8,
                "{row:?}"
            );
        }
    }
}

/// Tolerance of a part parameter (LoHuWiKa#336): the drawn value belongs to 27 degC.
#[test]
fn tolerance_of_a_part_parameter() {
    let library = format!("{ROOT}/library");
    let text = format!(
        "t\nV1 a 0 5\nR1 a b 1k\nX1 b 0 generic_resistor +thermal resistance=1k tc1=1m\n\
         Q1 0 0 0 q\n.model q npn\n{TRANSIENT}.tol r1 0\n.tol X1.resistance 10\n.temp 127\n"
    );
    for (more, runs) in [(&["--wc"][..], 2), (&["--mc", "3"], 3)] {
        let all = [more, &["--library", library.as_str()]].concat();
        let r = accepted(&text, &all);
        let mut head = r.out.lines().next().expect("header").split(',');
        let part = head.position(|c| c == "x1.resistance").expect("column");
        let mut head = r.out.lines().next().expect("header").split(',');
        let out = head.position(|c| c == "v(b)").expect("column");
        let table = rows(&r.out);
        let mut values: Vec<f64> = table.iter().map(|row| row[part]).collect();
        values.dedup();
        assert_eq!(values.len(), runs, "{values:?}");
        for row in &table {
            let hot = 1.1 * row[part];
            assert!(
                (row[out] / (5.0 * hot / (1e3 + hot)) - 1.0).abs() < 1e-7,
                "{row:?}"
            );
        }
        let notice = "notice: the temperature has no effect on q1 (q)\n";
        assert_eq!(r.err.matches(notice).count(), 1, "{}", r.err);
    }
}

/// The circuit of LoHuWiKa#330 stays below its source at other temperatures too.
#[test]
fn step_control_at_other_temperatures() {
    let text = "t\n.model ss34 d(is=2e-6 n=1.05 rs=0.04 cjo=300p eg=0.69 xti=2)\n\
                V5 v5 0 PWL(0 5.15 1 5.15 1.001 0)\nD12 sc bak ss34\nCsc sc 0 0.45\n\
                .ic V(sc)=4.7 V(bak)=4.8 V(v5)=5.15\nCb bak 0 1m\n\
                Bl bak 0 I=min(max(v(bak) - 1, 0), 1)*0.3\n.tran 0.2m 3 0 0.2m uic\n\
                .meas tran vb max v(bak)\n";
    for t in ["-40", "27", "85", "125"] {
        close(&measured(&accepted(text, &["--temp", t])), &[4.8]);
    }
}

/// Another temperature is another result: no entry of the cache fits.
#[test]
fn cache_knows_the_temperature() {
    let mut s = Scratch::new();
    let f = s.write("t.cir", &format!("{DIVIDER}C1 b 0 1n\n.tran 10n 40u\n"));
    s.write(
        "t.lohuwika.toml",
        "[simulation]\ncache_min_seconds = 0\ncache_dir = \"cache\"\n",
    );
    let one = |more: &[&str]| {
        let mut args = vec!["run", f.as_str(), "--cache"];
        args.extend(more);
        let r = cli(&args);
        assert_eq!(r.code, 0, "{}", r.err);
        (r.err.starts_with("cache: hit"), r.out)
    };
    let cold = one(&[]);
    let hot = one(&["--temp", "85"]);
    assert!(!cold.0 && !hot.0 && cold.1 != hot.1);
    assert_eq!(one(&["--temp", "85"]), (true, hot.1));
    assert_eq!(one(&["--temp", "27"]), (true, cold.1));
}

#[test]
fn devices_without_a_temperature() {
    let text = "t\nV1 a 0 5\nR1 a b 1k\nD1 b 0 d\n.model d d\nQ1 a b 0 q\n.model q npn\n\
                S1 a 0 b 0 s\n.model s sw(ron=1k vt=9)\n.op\n";
    let r = accepted(text, &["--temp", "85"]);
    assert_eq!(
        r.err,
        "t.cir: notice: the temperature has no effect on q1 (q), s1 (s)\n"
    );
    assert_eq!(accepted(text, &[]).err, "");
    let r = accepted(&text.replace(".op", ".temp 85\n.dc temp 0 50 50"), &[]);
    assert!(
        r.err
            .contains("t.cir:11: notice: the temperature has no effect on q1 (q), s1 (s)\n"),
        "{}",
        r.err
    );
}

/// A part with a drive for its temperature is not warmed twice.
#[test]
fn part_with_its_own_temperature() {
    let library = format!("{ROOT}/library");
    let text = "t\nV1 a 0 5\nR1 a b 220\nX1 b 0 generic_led +thermal tc_vf=-2m\nX2 a 0 generic_resistor\n.op\n";
    let at = |text: &str, t: &str| accepted(text, &["--library", &library, "--temp", t]);
    let (cold, hot) = (at(text, "27"), at(text, "85"));
    assert_eq!((cold.err.as_str(), &hot.out), ("", &cold.out));
    assert_eq!(hot.err, "t.cir: notice: these drives do not follow the circuit temperature, set them with .stim: x1.ambient_temp\n");
    // The drive is given: no notice, and the voltage falls as the part says.
    let r = at(&format!("{text}.stim X1 ambient_temp constant 85\n"), "85");
    assert_eq!(r.err, "");
    assert!(op(&r, "v(b)") < op(&cold, "v(b)"));
    // A part without any temperature.
    let r = at(
        "t\nV1 a 0 5\nX1 a 0 a a b generic_opamp\nR1 b 0 1k\n.op\n",
        "85",
    );
    assert!(
        r.err
            .contains("the temperature has no effect on x1 (generic_opamp)"),
        "{}",
        r.err
    );
}

/// Register of the die temperature, 7.8125 mK per step.
#[test]
fn power_monitor_measures_the_circuit_temperature() {
    let text = "t\nV1 bus 0 12\nVS vs 0 3.3\nXU1 bus load bus vs 0 generic_power_monitor_20bit\n\
                Rshunt bus load 0.5m\nI1 load 0 10\n.tran 1m 100m\n";
    let library = PartLibrary::load(&[format!("{ROOT}/library")]).expect("library");
    let die = |lines: &str| {
        let deck = read_spice_text(
            &format!("{text}{lines}"),
            ".",
            "t.cir",
            &ReadOptions::default(),
        );
        let opt = ImportOptions::default();
        let net = opt.flatten(&deck, true, &[]);
        let sim = build_simulation_with_parts(&net, &library, &opt).expect("simulation");
        assert!(sim.temperature_notices.is_empty());
        let settings = Settings {
            stop: 0.1,
            max_step: 1e-3,
            operating_point: true,
            ..Settings::default()
        };
        let mut t = Transient::new();
        t.start(&sim.circuit, &settings).expect("start");
        t.advance_to(0.05).expect("run");
        let raw = t.power_monitor("xu1").expect("monitor").read(DIETEMP);
        raw.expect("register") as f64 * 7.812_5e-3
    };
    assert_eq!(die(".temp 85\n"), 85.0);
    assert_eq!(die(""), 27.0);
}

#[test]
fn robust_and_test_take_the_line() {
    let text = format!(
        "{DIVIDER}{TRANSIENT}.check vb min=2.56 max=2.58\n.temp 85\nQ1 0 0 0 q\n.model q npn\n"
    );
    let notice = "t.cir:8: notice: the temperature has no effect on q1 (q)\n";
    let baseline = |r: &Run| r.out.lines().nth(1).map(str::to_owned);
    let r = command("robust", &text, &["--parts", "r2", "--faults", "drift"]);
    assert!(
        baseline(&r).is_some_and(|l| l.ends_with("| pass")),
        "{}{}",
        r.err,
        r.out
    );
    assert_eq!(r.err.matches(notice).count(), 1, "{}", r.err);
    assert_eq!(r.out.matches("breaks: vb").count(), 2, "{}", r.out);
    // At 27 degC the circuit without a fault fails.
    let r = command(
        "robust",
        &text.replace(".temp 85", ".temp 27"),
        &["--parts", "r2", "--faults", "drift"],
    );
    assert!(
        !baseline(&r).is_some_and(|l| l.ends_with("| pass")),
        "{}{}",
        r.err,
        r.out
    );

    let mut s = Scratch::new();
    let f = s.write("t.cir", &text);
    s.write("cold.cir", &text.replace(".temp 85", ".temp 27"));
    let file = |net: &str| {
        format!(
            "netlist = \"{net}\"\n\n[[tests]]\nname = \"hot\"\nrun = {{ analysis = \"tran\", stop = \"10 us\" }}\n\
             expect = [{{ probe = \"v(b)\", at = \"5 us\", min = \"2.56 V\", max = \"2.58 V\" }}]\n"
        )
    };
    let hot = cli(&["test", &s.write("hot.lohuwika.toml", &file("t.cir"))]);
    assert_eq!(hot.code, 0, "{}{}", hot.err, hot.out);
    assert!(hot.err.replace(&f, "t.cir").contains(notice), "{}", hot.err);
    let cold = cli(&["test", &s.write("cold.lohuwika.toml", &file("cold.cir"))]);
    assert_eq!(cold.code, 3, "{}{}", cold.err, cold.out);
}

/// Current of a resistor of 1 kOhm at 127 degC: the fitted value belongs to the temperature of
/// the netlist, and only the resistor next to the part has one.
#[test]
fn fit_takes_the_line() {
    let mut s = Scratch::new();
    let library = format!("{ROOT}/library");
    let measured = s.write(
        "m.csv",
        "time[ms],i[A]\n0,-0.0025\n1,-0.0025\n2,-0.0025\n3,-0.0025\n",
    );
    let mut fitted = |temp: &str| {
        let net = s.write("t.cir", &format!("t\nV1 a 0 5\nR1 a b 1k tc1=1m\nX1 b 0 generic_resistor resistance=500\nQ1 0 0 0 q\n.model q npn\n.temp {temp}\n.tran 10u 3m\n"));
        let r = cli(&[
            "fit",
            &net,
            "--library",
            &library,
            "--measurement",
            &measured,
            "--param",
            "X1.resistance",
            "--target",
            "i(V1)=i",
        ]);
        assert_eq!(r.code, 0, "{}{}", r.err, r.out);
        let line = r
            .out
            .lines()
            .find_map(|l| l.strip_prefix("X1.resistance = "));
        let value = line.and_then(|l| l.split(' ').next()).expect("value");
        let notices = r.err.matches("the temperature has no effect on").count();
        (value.parse::<f64>().expect("number"), notices)
    };
    let (r, notices) = fitted("127");
    assert!((r - 900.0).abs() < 0.1 && notices == 1, "{r} {notices}");
    let (r, notices) = fitted("27");
    assert!((r - 1000.0).abs() < 0.1 && notices == 0, "{r} {notices}");
}

#[test]
fn c11_c12_pages() {
    let (library, _) = repo_doc("docs/api/library.md");
    let old = "have no effect: the engine";
    assert!(!library.contains(old));
    assert!(library.contains("](temperature.md"));
    let (doc, base) = repo_doc("docs/api/temperature.md");
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
    let bad = doc.replacen("](noise-analysis.md", "](no-such-page.md", 1);
    assert_eq!(broken_links(&bad, &base), ["no-such-page.md"]);
    for word in ["E0510", "E0511", "tc1", "xti", "phi", "BJT", "ngspice"] {
        assert!(doc.contains(word), "{word}");
    }
}
