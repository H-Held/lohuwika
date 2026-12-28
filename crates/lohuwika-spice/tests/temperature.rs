// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#218: resistor, diode and MOSFET over the temperature, on the unrounded operating
//! point. The references are calculated here, in another form than in the engine, from the
//! formulas and sources in `docs/api/temperature.md`. No simulator was the reference.

use lohuwika_core::sim::circuit::OpOutcome;
use lohuwika_math::{exp, ln, powf};
use lohuwika_spice::import::{build_simulation, ImportError, ImportOptions, Simulation};
use lohuwika_spice::netlist::{read_spice_text, ReadOptions};
use lohuwika_spice::parts::{build_simulation_with_parts, PartLibrary};

/// Limit of the ticket.
const LIMIT: f64 = 1e-9;
/// Conductance the engine adds to nonlinear branches.
const GMIN: f64 = 1e-12;
/// Helper conductance of every node to ground (`docs/api/operating-point.md`), not a device.
const NODE_LEAK: f64 = 1e-12;
const BOLTZMANN: f64 = 1.380_649e-23;
const CHARGE: f64 = 1.602_176_634e-19;

fn build(text: &str, temperature: Option<f64>) -> Result<Simulation, ImportError> {
    let deck = read_spice_text(text, ".", "t.cir", &ReadOptions::default());
    let opt = ImportOptions {
        temperature,
        ..ImportOptions::default()
    };
    build_simulation(&opt.flatten(&deck, false, &[]), &opt)
}

/// Current out of the plus pole of the source `name` into the devices. The source is the first
/// line, so its node is the first one.
fn current(sim: &Simulation, name: &str) -> f64 {
    let op = match sim.circuit.operating_point(&sim.settings) {
        Ok(OpOutcome::Converged(op)) => op,
        other => panic!("no operating point: {other:?}"),
    };
    let found = op.currents.iter().find(|c| c.0 == format!("i({name})"));
    -found.expect("current").1 - NODE_LEAK * op.voltages[0].1
}

fn amps(text: &str, temperature: Option<f64>) -> f64 {
    current(&build(text, temperature).expect("netlist"), "v1")
}

fn within(got: f64, want: f64) -> bool {
    (got - want).abs() <= LIMIT * want.abs()
}

fn near(got: f64, want: f64) {
    assert!(within(got, want), "{got:e} for {want:e}");
}

fn kelvin(celsius: f64) -> f64 {
    celsius + 273.15
}

/// Thermal voltage of the engine.
fn vt(celsius: f64) -> f64 {
    0.02585 / 300.15 * kelvin(celsius)
}

/// `Is(T) / Is(tnom)`: the exponent as a difference of two inverse thermal voltages.
fn diode_ratio(celsius: f64, tnom: f64, n: f64, eg: f64, xti: f64) -> f64 {
    powf(kelvin(celsius) / kelvin(tnom), xti / n)
        * exp(eg / n * (1.0 / vt(tnom) - 1.0 / vt(celsius)))
}

fn band_gap(k: f64) -> f64 {
    1.16 - 7.02e-4 * k * k / (k + 1108.0)
}

/// Surface potential over the intrinsic density at 300.15 K, as the MathWorks page has it.
fn surface_potential(phi: f64, tnom: f64, t: f64) -> f64 {
    let v = BOLTZMANN / CHARGE;
    let part = |k: f64| 3.0 * ln(k / 300.15) + (1.115 / 300.15 - band_gap(k) / k) / v;
    t / tnom * (phi + v * tnom * part(tnom)) - v * t * part(t)
}

/// `(kp, vto)` at `celsius`; `kind`: 1 NMOS, -1 PMOS.
fn mosfet(kp: f64, vto: f64, phi: f64, kind: f64, celsius: f64, tnom: f64) -> (f64, f64) {
    let (t, t0) = (kelvin(celsius), kelvin(tnom));
    let bent = (surface_potential(phi, t0, t) - phi) / 2.0;
    let gap = (band_gap(t0) - band_gap(t)) / 2.0;
    (kp * powf(t0 / t, 1.5), vto + kind * bent + gap)
}

#[test]
fn c1_c13_resistor() {
    let text = "t\nV1 a 0 1\nR1 a 0 1k tc1=1e-3 tc2=1e-6\n.temp 100\n.op\n";
    let got = 1.0 / amps(text, None);
    near(got, 1e3 * (1.0 + 0.073 + 0.005_329));
    // C13: without tc2 the check fails.
    assert!(!within(got, 1e3 * 1.073));
    // Cold, with its own reference temperature, limits and parameters.
    let text = "t\n.param a=2m\nV1 a 0 1\nR1 a 0 1k pmax=1 tc1={a} tnom=25\n.temp -40\n.op\n";
    near(1.0 / amps(text, None), 1e3 * (1.0 - 65.0 * 2e-3));
    // Without coefficients the temperature changes nothing.
    let text = "t\nV1 a 0 1\nR1 a 0 1k\n.op\n";
    assert_eq!(amps(text, Some(100.0)), amps(text, None));
}

#[test]
fn c4_c5_reverse_current_of_a_diode() {
    let text = "t\nV1 k 0 5\nD1 0 k d\n.model d d(is=1e-6 bv=50)\n.op\n";
    let leak = |t: f64| amps(text, Some(t)) - GMIN * 5.0;
    let ratio = leak(100.0) / leak(25.0);
    let formula =
        |xti| diode_ratio(100.0, 27.0, 1.0, 1.11, xti) / diode_ratio(25.0, 27.0, 1.0, 1.11, xti);
    near(ratio, formula(3.0));
    // C5: a checker without xti refuses the value.
    assert!(!within(ratio, formula(0.0)));
    // The value itself, not only the ratio.
    near(leak(100.0), 1e-6 * diode_ratio(100.0, 27.0, 1.0, 1.11, 3.0));
}

#[test]
fn diode_parameters_and_forward_voltage() {
    let text = "t\nV1 a 0 0.5\nD1 a 0 d\n.model d d(is=1e-12 n=1.8 eg=0.69 xti=2 tnom=50)\n.op\n";
    for t in [-40.0, 27.0, 50.0, 125.0] {
        let is = 1e-12 * diode_ratio(t, 50.0, 1.8, 0.69, 2.0);
        let want = is * (exp(0.5 / (1.8 * vt(t))) - 1.0);
        near(amps(text, Some(t)) - GMIN * 0.5, want);
    }
    // About -2 mV/K at a constant current.
    let text = "t\nI1 0 a 1m\nR1 a b 1\nV1 b c 0\nD1 c 0 d\n.model d d(is=1e-14)\n.op\n";
    let volts = |t: f64| {
        let sim = build(text, Some(t)).expect("netlist");
        match sim.circuit.operating_point(&sim.settings) {
            Ok(OpOutcome::Converged(op)) => op.voltages.iter().find(|v| v.0 == "c").expect("c").1,
            other => panic!("{other:?}"),
        }
    };
    let slope = (volts(77.0) - volts(27.0)) / 50.0;
    assert!((-2.5e-3..-1.5e-3).contains(&slope), "{slope}");
}

#[test]
fn c6_c7_mosfet() {
    let nmos = "t\nV1 d 0 5\nV2 g 0 3\nM1 d g 0 0 m w=20u l=2u\n.model m nmos(kp=5e-5 vto=1 lambda=0.01)\n.op\n";
    let id = |kp: f64, vto: f64| 10.0 * kp / 2.0 * (3.0 - vto) * (3.0 - vto) * (1.0 + 0.01 * 5.0);
    let amps = |text: &str, t: f64| amps(text, Some(t)) - GMIN * 5.0;
    near(amps(nmos, 27.0), id(5e-5, 1.0));
    let (kp, vto) = mosfet(5e-5, 1.0, 0.6, 1.0, 125.0, 27.0);
    near(amps(nmos, 125.0), id(kp, vto));
    // C7: the rule for kp or vto left out.
    assert!(!within(amps(nmos, 125.0), id(5e-5, vto)));
    assert!(!within(amps(nmos, 125.0), id(kp, 1.0)));
    assert!(!within(amps(nmos, 125.0), id(5e-5, 1.0)));
    // `phi` and `tnom` of the model.
    let own = nmos.replace("lambda=0.01", "lambda=0.01 phi=0.8 tnom=50");
    for t in [-40.0, 50.0, 125.0] {
        let (kp, vto) = mosfet(5e-5, 1.0, 0.8, 1.0, t, 50.0);
        near(amps(&own, t), id(kp, vto));
    }
}

#[test]
fn pmos_has_the_other_sign() {
    let text = "t\nV1 s 0 5\nV2 g 0 2\nM1 0 g s s m\n.model m pmos(kp=1e-4 vto=-1)\n.op\n";
    for t in [-40.0, 27.0, 125.0] {
        let (kp, vto) = mosfet(1e-4, -1.0, 0.6, -1.0, t, 27.0);
        let over = 3.0 + vto;
        near(amps(text, Some(t)) - GMIN * 5.0, kp / 2.0 * over * over);
        // With the sign of an NMOS the check fails.
        if t != 27.0 {
            let (kp, vto) = mosfet(1e-4, -1.0, 0.6, 1.0, t, 27.0);
            let over = 3.0 + vto;
            assert!(!within(amps(text, Some(t)), kp / 2.0 * over * over));
        }
    }
}

/// One part file in a library of its own.
fn library(dir: &std::path::Path, model: &str) -> PartLibrary {
    std::fs::create_dir_all(dir.join("parts")).expect("folder");
    let manifest = "format_version = \"0.1\"\n\n[library]\nname = \"t218\"\nversion = \"0.1.0\"\n\
                    description = \"Test\"\nlicense = \"CC-BY-4.0\"\nauthors = [\"The LoHuWiKa Authors\"]\n\
                    parts = [\"parts/*.toml\"]\n";
    std::fs::write(dir.join("library.toml"), manifest).expect("manifest");
    let part = format!(
        "format_version = \"0.1\"\n\n[part]\nid = \"generic_t218\"\nname = \"Test\"\nversion = \"0.1.0\"\n\
         category = \"passive/resistor\"\ndescription = \"Test\"\nauthor = \"The LoHuWiKa Authors\"\n\
         license = \"CC-BY-4.0\"\nquality = \"draft\"\n\n[part.source]\nkind = \"textbook\"\n\
         title = \"Made for this test\"\n\n[[pins]]\nname = \"p\"\nrole = \"analog\"\n\n[[pins]]\n\
         name = \"n\"\nrole = \"analog\"\n\n[model]\n{model}"
    );
    std::fs::write(dir.join("parts/t218.toml"), part).expect("part");
    let library = PartLibrary::load(&[dir.to_string_lossy()]).expect("library");
    let errors: Vec<String> = library.errors().map(ToString::to_string).collect();
    assert!(errors.is_empty(), "{errors:?}");
    library
}

/// `generic_t218` with `model` at a source V1 with the value `source`.
fn with_part(name: &str, model: &str, source: &str, lines: &str) -> Simulation {
    let dir = std::env::temp_dir().join(format!("lhw218-{name}-{}", std::process::id()));
    let library = library(&dir, model);
    std::fs::remove_dir_all(&dir).expect("clean");
    let text = format!("t\nV1 a 0 {source}\nX1 a 0 generic_t218\n{lines}");
    let deck = read_spice_text(&text, ".", "t.cir", &ReadOptions::default());
    let opt = ImportOptions::default();
    let flat = opt.flatten(&deck, true, &[]);
    build_simulation_with_parts(&flat, &library, &opt).expect("netlist")
}

/// Current of `generic_t218` with `model` at `volts`, and the notices.
fn part(name: &str, model: &str, volts: f64, lines: &str) -> (f64, Vec<String>) {
    let sim = with_part(name, model, &volts.to_string(), &format!("{lines}.op\n"));
    let notices = sim.temperature_notices.iter();
    let notices = notices.map(|d| d.format_with("notice")).collect();
    (current(&sim, "v1"), notices)
}

#[test]
fn c8_c14_temp_in_a_part() {
    let model =
        "kind = \"subcircuit\"\n\n[[model.elements]]\nname = \"B1\"\nnodes = [\"p\", \"n\"]\n\
                 type = \"B\"\nsource = \"current\"\nexpr = \"temp * 1e-3\"\n";
    let (got, notices) = part("temp50", model, 1.0, ".temp 50\n");
    near(got, 0.05);
    assert!(notices.is_empty(), "{notices:?}");
    // C14: without `.temp` 27, not 50.
    let (got, _) = part("temp27", model, 1.0, "");
    near(got, 0.027);
}

#[test]
fn elements_of_a_part() {
    let one = |letter: &str, nodes: &str, params: &str| {
        format!("kind = \"primitive\"\nelement = \"{letter}\"\nnodes = [{nodes}]\nparams = {{ {params} }}\n")
    };
    let r = one("R", "\"p\", \"n\"", "r = 100, tc1 = 1e-3, tc2 = 1e-6");
    near(part("r", &r, 1.0, ".temp 100\n").0, 0.01 / 1.078_329);
    let d = one("D", "\"p\", \"n\"", "is = 1e-9, n = 1.5, eg = 0.9, xti = 2");
    let is = 1e-9 * diode_ratio(100.0, 27.0, 1.5, 0.9, 2.0);
    let want = is * (exp(0.3 / (1.5 * vt(100.0))) - 1.0);
    near(part("d", &d, 0.3, ".temp 100\n").0 - 0.3 * GMIN, want);
}

/// The charge models of LoHuWiKa#216: 1 V/ms at 1 uF that grows by 0.1 % per K.
#[test]
fn charge_of_a_part() {
    let farads = "1e-6 * (1 + 1e-3 * (temp - 27))";
    let element =
        "kind = \"subcircuit\"\n\n[[model.elements]]\nname = \"E1\"\nnodes = [\"p\", \"n\"]\n";
    let charge = format!("{element}type = \"charge\"\nq = \"{farads} * V(p, n)\"\n");
    let ddt = format!(
        "{element}type = \"B\"\nsource = \"current\"\nexpr = \"{farads} * ddt(V(p, n))\"\n"
    );
    let amps = |name: &str, model: &str, line: &str| {
        let lines = format!("{line}.tran 1u 1m 0 1u\n");
        let sim = with_part(name, model, "PWL(0 0 2m 2)", &lines);
        assert!(sim.temperature_notices.is_empty(), "{name}");
        let r = sim.circuit.run(&sim.settings).expect("run");
        let k = r
            .currents
            .iter()
            .position(|c| c == "i(v1)")
            .expect("current");
        -r.samples.last().expect("sample").amps[k]
    };
    for (name, model) in [("charge", &charge), ("ddt", &ddt)] {
        let hot = amps(name, model, ".temp 127\n");
        assert!((hot / 1.1e-3 - 1.0).abs() < 1e-6, "{name}: {hot}");
        let cold = amps(name, model, "");
        assert!((cold / 1e-3 - 1.0).abs() < 1e-6, "{name}: {cold}");
    }
    // A charge without `temp` does not follow the temperature: notice.
    let fixed = charge.replace(farads, "1e-6");
    let sim = with_part("fixed", &fixed, "1", ".temp 127\n.op\n");
    let text = "the temperature has no effect on x1 (generic_t218)";
    assert_eq!(sim.temperature_notices.len(), 1);
    assert_eq!(sim.temperature_notices[0].message, text);
}

/// `bv` and `ibv` keep their meaning at every temperature, also with `nbv` = `n`
/// (LoHuWiKa#222): the diode carries `ibv` at `bv`.
#[test]
fn breakdown_voltage_stays() {
    for model in [
        "n=2 bv=5 ibv=5m",
        "n=1.2 nbv=1.7 bv=5 ibv=5m",
        "bv=5 ibv=5m",
    ] {
        let text = format!("t\nV1 k 0 5\nD1 0 k d\n.model d d(is=1e-14 {model})\n.op\n");
        for t in [-40.0, 27.0, 85.0] {
            let got = amps(&text, Some(t));
            // The knee is found with a tolerance of 1e-3.
            assert!((got / 5e-3 - 1.0).abs() < 2e-3, "{model} {t}: {got}");
        }
    }
    let text = "t\nV1 k 0 5\nD1 0 k d\n.model d d(nbv=0 bv=5)\n.op\n";
    let error = build(text, Some(85.0)).err().expect("refused").to_string();
    assert_eq!(error, "t.cir:3: error E0545: diode d: nbv must be > 0");
}

/// A MOSFET that is off: the current is the one of its body diode.
#[test]
fn leakage_of_a_fet() {
    let model = "kind = \"primitive\"\nelement = \"M\"\npolarity = \"nmos\"\n\
                 nodes = [\"p\", \"n\", \"n\"]\nparams = { vto = 3, kp = 1e-3, is = 1e-9 }\n";
    let leak = |name, line| part(name, model, 5.0, line).0 - 2.0 * GMIN * 5.0;
    near(leak("fet27", ""), 1e-9);
    // Is(T) ~ exp(-Eg(T) / (k T / q)).
    let v = |k: f64| BOLTZMANN * k / CHARGE;
    let (t0, t) = (kelvin(27.0), kelvin(125.0));
    let want = 1e-9 * exp(band_gap(t0) / v(t0) - band_gap(t) / v(t));
    let hot = leak("fet125", ".temp 125\n");
    near(hot, want);
    assert!(hot > 1e3 * 1e-9, "{hot}");
    assert!(!within(hot, 1e-9));
}

#[test]
fn temper_in_expressions() {
    let at = |lines: &str, t| amps(&format!("t\nV1 a 0 1\n{lines}\n.op\n"), t);
    let r = ".param r={1000+temper}\nR1 a 0 {r}";
    near(1.0 / at(r, None), 1027.0);
    near(1.0 / at(r, Some(85.0)), 1085.0);
    near(1.0 / at(&format!("{r}\n.temp 50"), None), 1050.0);
    near(1.0 / at(&format!("{r}\n.temp 50"), Some(85.0)), 1085.0);
    near(
        at("B1 a 0 i=v(a)*temper\n.temp {t}\n.param t=60", None),
        60.0,
    );
    // Own parameter with this name.
    near(
        1.0 / at(".param temper=5\nR1 a 0 {temper}\n.temp 50", None),
        5.0,
    );
    let error = |text: &str| match build(text, None) {
        Ok(_) => panic!("accepted"),
        Err(e) => e.to_string(),
    };
    let circle = error("t\nV1 a 0 1\nR1 a 0 1\n.temp {temper+1}\n.op\n");
    assert!(
        circle.contains("t.cir:4: error: ")
            && circle.contains("the value depends on the temperature itself"),
        "{circle}"
    );
}

#[test]
fn wrong_values() {
    let error = |text: &str, t| match build(&format!("t\nV1 a 0 1\n{text}\n.op\n"), t) {
        Ok(_) => panic!("accepted: {text}"),
        Err(e) => e.to_string(),
    };
    let r = "R1 a 0 1k";
    for (text, t, want) in [
        (
            "R1 a 0 1k tc1=1m tnom=-300",
            None,
            "t.cir:3: error E0510: r1: tnom: temperature below absolute zero: -300",
        ),
        (
            "D1 a 0 d\n.model d d(tnom=-274)",
            None,
            "t.cir:3: error E0510: d1: tnom: temperature below absolute zero: -274",
        ),
        (
            r,
            Some(-300.0),
            "t.cir: error E0510: temperature below absolute zero: -300",
        ),
        (
            "R1 a 0 1k tc1=-20m",
            Some(127.0),
            "t.cir:3: error: r1: resistance -1000 at 127 degC",
        ),
        (
            "R1 a 0 1k tc3=1",
            None,
            "t.cir:3: error: r1: unexpected argument 'tc3'",
        ),
        (
            "R1 a 0 1k tc1=x",
            None,
            "t.cir:3: error: r1 tc1: invalid number 'x'",
        ),
        (
            "R1 a 0 1k 2k",
            None,
            "t.cir:3: error: r1: unexpected argument '2k'",
        ),
        (
            "Q1 a a 0 q\n.model q npn(xti=3)",
            None,
            "t.cir:3: error: q1: model parameter 'xti' of model 'q' is not supported",
        ),
    ] {
        assert_eq!(error(text, t), want, "{text}");
    }
}

/// New values of a tolerance run keep the temperature.
#[test]
fn new_values_have_the_temperature() {
    let mut sim = build("t\nV1 a 0 1\nR1 a 0 1k tc1=1e-3\n.op\n", Some(127.0)).expect("netlist");
    near(1.0 / current(&sim, "v1"), 1100.0);
    assert!(sim.set_values(&[(1, 2e3)]));
    near(1.0 / current(&sim, "v1"), 2200.0);
    assert!(!sim.set_values(&[(1, f64::MAX)]));
}
