// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! SPICE import (`lohuwika_spice::import`): positive cases and negative cases with the exact
//! report texts of the C++ importer (`engine/src/io/spice_import.cpp`, checked with the
//! C++ `lohuwika run` on the same netlists).

use lohuwika_core::sim::circuit::{LteMethod, Method, Settings};
use lohuwika_spice::import::{build_simulation, ImportError, ImportOptions, Simulation};
use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};

/// Read, flatten and import `text` as file `x.cir`.
fn build(text: &str, opt: &ImportOptions) -> Result<Simulation, ImportError> {
    let deck = read_spice_text(text, ".", "x.cir", &ReadOptions::default());
    let flat = flatten(&deck, &FlattenOptions::default());
    build_simulation(&flat, opt)
}

/// Error text of a netlist that must be rejected.
fn rejected(text: &str) -> String {
    match build(text, &ImportOptions::default()) {
        Ok(_) => panic!("netlist was accepted:\n{text}"),
        Err(e) => e.to_string(),
    }
}

const RC: &str = "rc\nV1 in 0 DC 1\nR1 in out 1k\nC1 out 0 1u\n.tran 1u 1m\n.end\n";

// ---- positive ---------------------------------------------------------------------------

#[test]
fn rc_netlist_maps_to_adaptive_settings_with_default_max_step() {
    let sim = build(RC, &ImportOptions::default()).expect("valid netlist");
    assert_eq!(sim.settings.stop, 1e-3);
    // ngspice default: min(tstep, (tstop - tstart) / 50) = min(1u, 1m / 50) = 1u.
    assert_eq!(sim.settings.max_step, 1e-6);
    assert!(sim.settings.adaptive);
    assert_eq!(sim.settings.lte_method, LteMethod::Predictor);
    assert_eq!(sim.settings.newton_max, 10);
    assert_eq!(sim.settings.newton_cut, 8.0);
    assert!(sim.settings.predict_guess);
    assert!(sim.settings.operating_point);
    assert_eq!(sim.start, 0.0);
    assert!(sim.warnings.is_empty());
}

#[test]
fn options_set_tolerances_and_method() {
    let text = "o\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.options reltol=1e-5 abstol=1e-12 method=gear\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("valid netlist");
    assert_eq!(sim.settings.rel_tol, 1e-5);
    assert_eq!(sim.settings.abs_tol, 1e-12);
    assert_eq!(sim.settings.method, Method::BDF2);

    let text = "o\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.options method=be\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("valid netlist");
    assert_eq!(sim.settings.method, Method::BackwardEuler);
}

#[test]
fn linexact_option_switches_exact_linear_steps() {
    // LoHuWiKa#081: `.options linexact=1` on, `linexact=0` and no option off.
    let on = "o\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.options linexact=1\n.end\n";
    assert!(
        build(on, &ImportOptions::default())
            .expect("valid netlist")
            .settings
            .linexact
    );
    let off = "o\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.options linexact=0\n.end\n";
    assert!(
        !build(off, &ImportOptions::default())
            .expect("valid netlist")
            .settings
            .linexact
    );
    assert!(
        !build(RC, &ImportOptions::default())
            .expect("valid netlist")
            .settings
            .linexact
    );
}

#[test]
fn reduce_option_switches_the_merge_of_elements() {
    // LoHuWiKa#358: `.options reduce=1` on, `reduce=0` and no option off.
    let reduce = |line: &str| {
        let text = format!("o\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n{line}.end\n");
        let sim = build(&text, &ImportOptions::default()).expect("valid netlist");
        sim.settings.reduce
    };
    assert!(reduce(".options reduce=1\n"));
    assert!(!reduce(".options reduce=0\n"));
    assert!(!reduce(""));
}

#[test]
fn fixed_step_option_keeps_step_control_defaults() {
    // TC-164-2: `..ImportOptions::default()` for the new fields `fast` and `max_step`
    // (LoHuWiKa#164); the checks are unchanged.
    let opt = ImportOptions {
        adaptive: false,
        ..ImportOptions::default()
    };
    let sim = build(RC, &opt).expect("valid netlist");
    assert!(!sim.settings.adaptive);
    // The adaptive-only step control is not applied: the core defaults stay.
    let defaults = Settings::default();
    assert_eq!(sim.settings.lte_method, defaults.lte_method);
    assert_eq!(sim.settings.newton_max, defaults.newton_max);
    assert!(!sim.settings.predict_guess);
}

#[test]
fn tran_tstart_and_tmax_are_mapped() {
    let text = "t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m 2e-4 5e-6\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("valid netlist");
    assert_eq!(sim.start, 2e-4);
    assert_eq!(sim.settings.max_step, 5e-6);
}

#[test]
fn uic_turns_off_the_operating_point() {
    let text = "t\nV1 a 0 1\nR1 a 0 1k\nC1 a 0 1u\n.tran 1u 1m uic\n.ic v(a)=0.5\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("valid netlist");
    assert!(!sim.settings.operating_point);
}

#[test]
fn ac_specification_is_a_warning_not_an_error() {
    let text = "t\nV1 a 0 DC 1 AC 1\nR1 a 0 1k\n.tran 1u 1m\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("valid netlist");
    let texts: Vec<String> = sim
        .warnings
        .iter()
        .map(|w| w.format_with("warning"))
        .collect();
    assert_eq!(
        texts,
        ["x.cir:2: warning: v1: ac specification ignored (transient only)"]
    );
}

#[test]
fn pulse_sine_and_pwl_sources_are_accepted_and_run() {
    let text = "t\nV1 a 0 pulse(0 1 0 1n 1n 0.5u 1u 3)\nR1 a 0 1k\n.tran 1u 1m\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("pulse accepted");
    sim.circuit.run(&sim.settings).expect("pulse runs");

    let text = "t\nV1 a 0 sin(0 1 1k)\nR1 a 0 1k\n.tran 1u 1m\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("sin accepted");
    sim.circuit.run(&sim.settings).expect("sin runs");

    let text = "t\nV1 a 0 pwl(0 0 1m 1)\nR1 a 0 1k\n.tran 1u 1m\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("pwl accepted");
    sim.circuit.run(&sim.settings).expect("pwl runs");
}

#[test]
fn controlled_gain_source_runs_with_the_expected_output() {
    let text = "e\nV1 a 0 1\nR1 a 0 1k\nE1 b 0 a 0 2\nR2 b 0 1k\n.tran 1u 10u\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("valid netlist");
    let result = sim.circuit.run(&sim.settings).expect("runs");
    let b = result.nodes.iter().position(|n| n == "b").expect("node b");
    let last = result.samples.last().expect("samples");
    assert!(
        (last.volts[b] - 2.0).abs() < 1e-9,
        "v(b) = {}",
        last.volts[b]
    );
}

#[test]
fn behavioural_expression_source_is_accepted() {
    let text = "b\nV1 a 0 1\nR1 a 0 1k\nB1 b 0 v={2*v(a)}\nR2 b 0 1k\n.tran 1u 10u\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("valid netlist");
    sim.circuit.run(&sim.settings).expect("runs");
}

// ---- negative (texts as the C++ `lohuwika run` prints them) --------------------------------

#[test]
fn missing_tran_is_rejected_with_the_cpp_text() {
    assert_eq!(
        rejected("t\nR1 a 0 1k\nV1 a 0 1\n.end\n"),
        "x.cir: error: no .tran directive; lohuwika run needs a transient analysis (.tran tstep tstop)"
    );
}

#[test]
fn floating_nets_are_named_with_their_first_use() {
    assert_eq!(
        rejected("t\nI1 x 0 1m\nR2 x y 1k\n.tran 1u 1m\n.end\n"),
        "x.cir:2: error: nodes 'x', 'y' have no DC path to ground (floating)"
    );
}

#[test]
fn tstep_must_be_positive() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\n.tran 0 1m\n.end\n"),
        "x.cir:4: error: .tran: tstep and tstop must be positive"
    );
}

#[test]
fn tstart_must_be_below_tstop() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m 2m\n.end\n"),
        "x.cir:4: error: .tran: tstart must be at least 0 and below tstop"
    );
}

#[test]
fn invalid_number_names_the_element() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 abc\n.tran 1u 1m\n.end\n"),
        "x.cir:3: error: r1: invalid number 'abc'"
    );
}

#[test]
fn invalid_source_value_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1 wobble\nR1 a 0 1k\n.tran 1u 1m\n.end\n"),
        "x.cir:2: error: v1: invalid number 'wobble'"
    );
}

#[test]
fn unknown_method_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.options method=foo\n.end\n"),
        "x.cir:5: error: .options method: expected trap, gear or euler, got 'foo'"
    );
}

#[test]
fn reltol_must_be_positive() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.options reltol=0\n.end\n"),
        "x.cir:5: error: .options reltol: must be positive"
    );
}

#[test]
fn option_without_value_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.options foo\n.end\n"),
        "x.cir:5: error: .options: option 'foo' needs a value (key=value)"
    );
}

#[test]
fn unknown_option_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.options foo=1\n.end\n"),
        "x.cir:5: error: .options: option 'foo' is not supported"
    );
}

#[test]
fn wrong_linexact_value_is_rejected() {
    for value in ["2", "yes", "-1"] {
        assert_eq!(
            rejected(&format!(
                "t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.options linexact={value}\n.end\n"
            )),
            "x.cir:5: error: .options linexact: expected 0 or 1"
        );
    }
}

#[test]
fn wrong_reduce_value_is_rejected() {
    for value in ["2", "yes", "-1"] {
        assert_eq!(
            rejected(&format!(
                "t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.options reduce={value}\n.end\n"
            )),
            "x.cir:5: error: .options reduce: expected 0 or 1"
        );
    }
}

#[test]
fn unsupported_directive_is_rejected() {
    assert_eq!(
        // TC-064-1: `.ac` instead of `.dc`, which works since LoHuWiKa#064.
        // TC-065-2: `.sens` instead of `.ac`, which works since LoHuWiKa#065.
        rejected("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.sens v(a)\n.end\n"),
        "x.cir:5: error: .sens: directive not supported"
    );
}

#[test]
fn malformed_ic_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.ic v(a)1\n.end\n"),
        "x.cir:5: error: .ic: expected v(net)=value"
    );
}

#[test]
fn ic_on_unknown_node_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.ic v(a)=1 v(zz)=2\n.end\n"),
        "x.cir:5: error: .ic: unknown node 'zz'"
    );
}

#[test]
fn pulse_with_too_many_values_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 pulse(0 1 0 1n 1n 1u 0.5u 3 9)\nR1 a 0 1k\n.tran 1u 1m\n.end\n"),
        "x.cir:2: error: v1: pulse expects 2 to 8 values (v1 v2 td tr tf pw per np)"
    );
}

#[test]
fn exp_source_function_is_not_supported() {
    assert_eq!(
        rejected("t\nV1 a 0 exp(0 1 0 1n)\nR1 a 0 1k\n.tran 1u 1m\n.end\n"),
        "x.cir:2: error: v1: source function exp is not supported"
    );
}

#[test]
fn pwl_times_must_not_decrease() {
    assert_eq!(
        rejected("t\nV1 a 0 pwl(1 0 0 1)\nR1 a 0 1k\n.tran 1u 1m\n.end\n"),
        "x.cir:2: error: v1: pwl times must be non-negative and non-decreasing"
    );
}

#[test]
fn unsupported_element_letter_is_rejected() {
    // Test-Change TC-331-2: F is supported since LoHuWiKa#331; H is the current-controlled
    // element that is still rejected, with the same message.
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\nH1 a 0 V1 2\n.tran 1u 1m\n.end\n"),
        "x.cir:4: error: h1: element type H is not supported by lohuwika run"
    );
}

#[test]
fn diode_model_parameter_must_be_supported() {
    assert_eq!(
        rejected(
            "t\nV1 a 0 1\nR1 a 0 1k\nD1 a 0 dm\n.model dm d (is=1e-14 xyz=3)\n.tran 1u 1m\n.end\n"
        ),
        "x.cir:4: error: d1: model parameter 'xyz' of model 'dm' is not supported"
    );
}

#[test]
fn diode_with_bjt_model_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\nD1 a 0 dm\n.model dm npn\n.tran 1u 1m\n.end\n"),
        "x.cir:4: error: d1: model 'dm' has type 'npn', not usable for element D"
    );
}

#[test]
fn mosfet_level_other_than_one_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\nM1 a a 0 0 nm w=1u l=0\n.model nm nmos level=2\n.tran 1u 1m\n.end\n"),
        "x.cir:4: error: m1: only level 1 MOSFET models are supported"
    );
}

#[test]
fn current_controlled_behavioural_source_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\nB1 a 0 v=i(V1)\n.tran 1u 1m\n.end\n"),
        "x.cir:4: error: b1: current control i(v1) is not supported by lohuwika run"
    );
}

#[test]
fn expression_syntax_error_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\nB2 b 0 v={1+\nR2 b 0 1k\n.tran 1u 1m\n.end\n"),
        "x.cir:4: error: b2: operand expected, found '<end>' at position 3 in '{1+'"
    );
}

#[test]
fn ac_only_source_without_value_is_rejected() {
    assert_eq!(
        rejected("t\nV1 a 0 1\nR1 a 0 1k\nV2 b 0 ac 1\nR2 b 0 1k\n.tran 1u 1m\n.end\n"),
        "x.cir:4: error: v2: value missing"
    );
}

// ---- LoHuWiKa#096: signals and function of a measurement (PDF report) -------------------

#[test]
fn measure_signals_and_function_for_the_report() {
    let text = "m\nV1 in 0 pulse(0 1 0 1u 1u 1m 2m)\nR1 in out 1k\nC1 out 0 1u\n.tran 1u 2m\n\
                .meas tran a pp v(in,out)\n\
                .meas tran b trig v(out) val=0.1 rise=1 targ v(out) val=0.9 rise=1\n\
                .meas tran c avg i(v1)\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("valid");
    let m = &sim.measures;
    assert_eq!(m[0].function(), "pp");
    let s = m[0].signals();
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].text, "v(in,out)");
    assert_eq!(s[0].nets, ["in", "out"]);
    assert!(s[0].voltage);
    // Trigger and target on the same signal: listed once.
    assert_eq!(m[1].function(), "trig/targ");
    assert_eq!(m[1].signals().len(), 1);
    assert_eq!(m[2].function(), "avg");
    let s = m[2].signals();
    assert!(!s[0].voltage, "current");
    assert_eq!(s[0].nets, ["v1"]);
}

#[test]
fn measure_signals_differ_for_trigger_and_target_on_other_signals() {
    let text = "m\nV1 in 0 pulse(0 1 0 1u 1u 1m 2m)\nR1 in out 1k\nC1 out 0 1u\n.tran 1u 2m\n\
                .meas tran d trig v(in) val=0.5 rise=1 targ v(out) val=0.5 rise=1\n.end\n";
    let sim = build(text, &ImportOptions::default()).expect("valid");
    let texts: Vec<String> = sim.measures[0]
        .signals()
        .into_iter()
        .map(|s| s.text)
        .collect();
    assert_eq!(texts, ["v(in)", "v(out)"]);
    assert_ne!(sim.measures[0].function(), "find");
}
