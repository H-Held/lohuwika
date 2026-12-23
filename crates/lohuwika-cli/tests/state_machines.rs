// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! State machines of library parts (LoHuWiKa#229): `lib229_cNN` is check CNN of the ticket.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use support::{cli, meas_value, unique_temp_dir, Run, Scratch, Table};

const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/loads/machines");
const RECEIVER: &str = "parts/generic_test_receiver.toml";
const SEQUENCER: &str = "parts/generic_test_sequencer.toml";
/// Largest error of the time of a state change.
const EXACT: f64 = 1e-9;

fn run_with(options: &[&str], library: &str, body: &str) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
    let mut args = vec!["run", "--library", library];
    args.extend(options);
    args.push(&path);
    let mut r = cli(&args);
    let shown = library.replace('\\', "/");
    r.err = r.err.replace(&path, "t.cir").replace(&shown, "lib");
    r
}

fn table(body: &str) -> Table {
    let r = run_with(&[], LIB, body);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    Table::parse(&r.out)
}

/// Receiver with the voltage `wave` at its input.
fn receiver(wave: &str, tran: &str) -> String {
    format!("V1 din 0 {wave}\nV2 vdd 0 5\nX1 din vdd 0 generic_test_receiver\n{tran}")
}

/// Edge that crosses 2.5 V at 1.0005 ms.
const EDGE: &str = "PWL(0 0 1m 0 1.001m 5)";

/// Sequencer with 1 V/ms at `ctl`.
fn sequencer(settings: &str, rest: &str) -> String {
    format!(
        "V1 ctl 0 PWL(0 0 5m 5)\nV2 p 0 1\nX1 ctl p 0 generic_test_sequencer {settings}\n{rest}"
    )
}

/// Times at which the column changes by more than `step`, with the new value.
fn changes(t: &Table, column: &str, step: f64) -> Vec<(f64, f64)> {
    let y = t.col(column);
    let hits = (1..y.len()).filter(|&k| (y[k] - y[k - 1]).abs() > step);
    hits.map(|k| (t.col("time")[k], y[k])).collect()
}

fn near(found: &[(f64, f64)], expected: &[(f64, f64)], seconds: f64) {
    let same = |(f, e): (&(f64, f64), &(f64, f64))| {
        (f.0 - e.0).abs() <= seconds && (f.1 - e.1).abs() <= 1e-6 * e.1.abs()
    };
    assert!(
        found.len() == expected.len() && found.iter().zip(expected).all(same),
        "{found:?}, expected {expected:?}"
    );
}

/// Copy of the test library with one text replaced, removed at the end.
struct Lib(PathBuf);

impl Lib {
    fn changed(file: &str, old: &str, new: &str) -> Self {
        let lib = Self(unique_temp_dir("lohuwika-lib229"));
        fs::create_dir_all(lib.0.join("parts")).expect("folder");
        for f in ["library.toml", RECEIVER, SEQUENCER] {
            fs::copy(Path::new(LIB).join(f), lib.0.join(f)).expect("copy");
        }
        let path = lib.0.join(file);
        let text = fs::read_to_string(&path).expect("file");
        assert!(text.contains(old), "{file} has no {old}");
        fs::write(&path, text.replacen(old, new, 1)).expect("write");
        lib
    }

    fn dir(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }

    /// Error text of the operating point of the part in `file`, and nothing else.
    fn refused(&self, body: &str) -> String {
        let r = run_with(&[], &self.dir(), body);
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
        r.err
    }
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lib229_c05_busy_after_an_edge() {
    let t = table(&receiver(EDGE, ".tran 1m 4m 0 1m"));
    let (time, amps) = (t.col("time"), t.col("s(x1.supply)"));
    let (edge, end) = (1.0005e-3, 2.0005e-3);
    let mut seen = [0, 0];
    for (&t, &a) in time.iter().zip(amps) {
        let busy = t > edge + EXACT && t < end - EXACT;
        if busy || t < edge - EXACT || t > end + EXACT {
            let want = if busy { 10e-3 } else { 2e-3 };
            assert!((a - want).abs() < 1e-9, "{a} A at {t} s, not {want} A");
            seen[usize::from(busy)] += 1;
        }
    }
    assert!(seen[0] > 1 && seen[1] > 1, "{seen:?}");
    assert!((t.at("i(v2)", 1.5e-3) + 10e-3).abs() < 1e-9);
    assert_eq!(t.at("s(x1.edges)", 3e-3), 1.0);
}

#[test]
fn lib229_c06_transition_to_an_unknown_state() {
    let old = "to = \"idle\"\nafter";
    let lib = Lib::changed(RECEIVER, old, "to = \"idel\"\nafter");
    let err = lib.refused(&receiver("0", ".tran 1m 4m"));
    let text = "error[E0100]: unknown state `idel` in `to` of \
                [[model.state_machine.transitions]] entry 2";
    assert!(err.contains(text), "{err}");
}

#[test]
fn lib229_c07_threshold_of_a_ramp() {
    // 2.5 V at 0.5 ms, whatever the largest step.
    for tran in [
        ".tran 1m 1.4m 0 1m",
        ".tran 1m 1.4m 0 0.3m",
        ".tran 1m 1.4m 0 7u",
    ] {
        let t = table(&receiver("PWL(0 0 1m 5)", tran));
        near(&changes(&t, "s(x1.state)", 0.5), &[(5e-4, 1.0)], EXACT);
    }
}

#[test]
fn lib229_c08_timeout_after_the_threshold() {
    let t = table(&receiver("PWL(0 0 1m 5)", ".tran 1m 4m 0 1m"));
    let times = [(5e-4, 1.0), (1.5e-3, 0.0)];
    near(&changes(&t, "s(x1.state)", 0.5), &times, EXACT);
}

#[test]
fn lib229_c09_no_change_inside_of_the_hysteresis() {
    let t = table(&receiver("PWL(0 0 1m 2)", ".tran 10u 4m"));
    assert!(t.col("s(x1.state)").iter().all(|&s| s == 0.0));
    assert!(t.at("v(din)", 3e-3) > 1.99);
}

#[test]
fn lib229_c16_a_state_that_is_never_reached() {
    let old = "[[model.state_machine.transitions]]\nfrom = \"idle\"";
    let new = format!("[[model.state_machine.states]]\nname = \"lost\"\nfinal = true\n\n{old}");
    let lib = Lib::changed(RECEIVER, old, &new);
    let err = lib.refused(&receiver("0", ".tran 1m 4m"));
    let text = "error[E0101]: state `lost` cannot be reached from the initial state `idle`";
    assert!(err.contains(text), "{err}");
}

#[test]
fn lib229_c17_two_states_that_switch_each_other() {
    let lib = Lib::changed(RECEIVER, "after = \"{t_busy}\"", "when = \"1\"");
    let dir = lib.dir();
    let old = "on = \"rising(data)\"";
    let text = fs::read_to_string(lib.0.join(RECEIVER)).expect("part");
    fs::write(
        lib.0.join(RECEIVER),
        text.replacen(old, "when = \"data\"", 1),
    )
    .expect("write");
    let start = Instant::now();
    for options in [&[][..], &["--fixed-step"]] {
        let r = run_with(
            options,
            &dir,
            &receiver("PWL(0 0 1m 5)", ".tran 1m 4m 0 1m"),
        );
        let text = "t.cir: error[E0234]: state machine 'x1': transition loop without time \
                    advance (>1000 transitions at t=";
        // Only the time is not exact.
        let at = r.err.lines().last().and_then(|l| l.strip_prefix(text));
        let at = at.and_then(|l| l.strip_suffix(')')).expect(&r.err);
        assert!((at.parse::<f64>().expect(at) - 5e-4).abs() <= EXACT, "{at}");
        assert_eq!(r.code, 1);
    }
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn lib229_c20_state_column() {
    let t = table(&receiver(EDGE, ".tran 1m 4m 0 1m"));
    assert_eq!(t.col("s(x1.state)")[0], 0.0);
    let times = [(1.0005e-3, 1.0), (2.0005e-3, 0.0)];
    near(&changes(&t, "s(x1.state)", 0.5), &times, EXACT);
    // Order of the columns: state, variables, branches.
    let last = &t.names[t.names.len() - 3..];
    assert_eq!(last, ["s(x1.state)", "s(x1.edges)", "s(x1.supply)"]);
}

#[test]
fn lib229_c21_value_of_an_unknown_branch() {
    let new = "values = { suply = \"2 mA\" }";
    let lib = Lib::changed(RECEIVER, "values = { supply = \"2 mA\" }", new);
    let mut s = Scratch::new();
    let csv = s.write("out.csv", "");
    fs::remove_file(&csv).expect("only the name");
    let body = receiver("0", ".tran 1m 4m");
    let r = run_with(&["-o", &csv], &lib.dir(), &body);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(
        r.err.contains("error[E0103]: ") && r.err.contains("`suply`"),
        "{}",
        r.err
    );
    assert!(!Path::new(&csv).exists());
}

/// Priority, `after` with `when` and `guard`, `"*"`, order of the actions and `time_in_state`.
#[test]
fn triggers_and_actions() {
    for step in ["10u", "1u"] {
        let t = table(&sequencer("", &format!(".tran 1m 5m 0 {step}")));
        let state = changes(&t, "s(x1.state)", 0.5);
        // `right` wins over `left`; `guard` holds from 2 ms on, `*` from 3 ms on.
        assert_eq!(state.len(), 3, "{state:?}");
        near(&state[..1], &[(1e-3, 2.0)], EXACT);
        near(&state[1..], &[(2e-3, 1.0), (3e-3, 3.0)], 11e-6);
        assert!(state[1].0 >= 2e-3 && state[2].0 >= 3e-3, "{state:?}");
        // on_exit, actions, on_enter.
        assert_eq!(t.at("s(x1.order)", 4e-3), 123.0);
        let stay = t.at("s(x1.stay)", 4e-3);
        assert!((1e-3..1e-3 + 1e-12).contains(&stay), "{stay}");
        for (at, amps) in [(0.5e-3, 1e-3), (1.5e-3, 4e-3), (2.5e-3, 2e-3), (4e-3, 1e-3)] {
            let got = t.at("s(x1.ohms)", at);
            assert!((got - amps).abs() < 1e-9, "{got} A at {at} s");
        }
    }
}

#[test]
fn instances_have_their_own_state() {
    let second = "X2 ctl p 0 generic_test_sequencer t_step=1.5m\n.tran 1m 1.9m";
    let t = table(&sequencer("", second));
    near(&changes(&t, "s(x1.state)", 0.5), &[(1e-3, 2.0)], EXACT);
    near(&changes(&t, "s(x2.state)", 0.5), &[(1.5e-3, 2.0)], EXACT);
}

/// The same machine with every method, step control and start.
#[test]
fn methods_and_step_control() {
    let gear = ".options method=gear\n.tran 1m 4m 0 1m";
    let trap = ".tran 1m 4m 0 1m";
    let uic = ".tran 1m 4m 0 1m uic";
    let cases: [(&[&str], &str); 5] = [
        (&[], gear),
        (&["--fixed-step"], trap),
        (&["--fast"], trap),
        (&[], uic),
        (&["--fixed-step"], uic),
    ];
    for (options, tran) in cases {
        let r = run_with(options, LIB, &receiver(EDGE, tran));
        assert_eq!(r.code, 0, "{options:?} {tran}: {}", r.err);
        let found = changes(&Table::parse(&r.out), "s(x1.state)", 0.5);
        near(&found, &[(1.0005e-3, 1.0), (2.0005e-3, 0.0)], EXACT);
    }
}

/// `.op` and `.dc` show the initial state.
#[test]
fn operating_point_is_the_initial_state() {
    let r = run_with(&[], LIB, &receiver("5", ".op"));
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert!(r.out.contains("s(x1.state),0,"), "{}", r.out);
    assert!(r.out.contains("s(x1.supply),0.002,"), "{}", r.out);
}

#[test]
fn step_and_monte_carlo_start_again_each_time() {
    let sweep =
        ".param t=1m\n.step param t list 1m 1.5m 3m\n.tran 10u 1.9m\n.meas tran low min i(v2)";
    let r = run_with(&[], LIB, &sequencer("t_step={t}", sweep));
    assert_eq!(r.code, 0, "{}", r.err);
    // 1 kOhm at the start, 250 Ohm after t: 3 ms is after the end.
    let text = &r.err;
    assert_eq!(text.matches("-0.004").count(), 2, "{text}");
    assert_eq!(text.matches("-0.001").count(), 1, "{text}");
    let mc = "R1 p 0 1k\n.tol R1 1\n.tran 10u 1.9m\n.meas tran low min i(v2)";
    let r = run_with(&["--mc", "3", "--seed", "1"], LIB, &sequencer("", mc));
    assert_eq!(r.code, 0, "{}", r.err);
    // 4 mA of the machine and 1 mA +- 1 % of R1.
    let text = format!("{}{}", r.out, r.err);
    assert!(
        text.contains("-0.0050") || text.contains("-0.0049"),
        "{text}"
    );
}

/// `--steady` finds the cycle that a machine drives.
#[test]
fn steady_state_of_a_periodic_machine() {
    let wave = "PULSE(0 5 0.1m 1u 1u 1m 2m)";
    let body = receiver(wave, ".tran 10u 20m");
    // A counter that goes on never settles.
    let lib = Lib::changed(RECEIVER, "edges + 1", "1");
    let r = run_with(&["--steady", "v(din)", "--steady-stop"], &lib.dir(), &body);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.contains("steady: settled at"), "{}", r.err);
    assert!(r.err.contains("period=0.002 s"), "{}", r.err);
}

/// A limit can read the state machine.
#[test]
fn limit_on_the_time_in_a_state() {
    let body = sequencer("", ".tran 1m 4m 0 10u");
    let r = run_with(&[], LIB, &body);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let lib = Lib::changed(SEQUENCER, "max = \"10 ms\"", "max = \"0.5 ms\"");
    let r = run_with(&[], &lib.dir(), &body);
    assert_eq!(r.code, 3, "{}", r.err);
    assert!(
        r.err.contains("E1470") && r.err.contains("left_time"),
        "{}",
        r.err
    );
    assert_eq!(r.err.lines().filter(|l| l.contains("E1470")).count(), 1);
    assert!(!r.out.contains("#("), "hidden nets stay hidden");
}

#[test]
fn values_the_engine_refuses() {
    let body = sequencer("", ".op");
    let refused = |old: &str, new: &str| Lib::changed(SEQUENCER, old, new).refused(&body);
    for (old, new, text) in [
        (
            "value = \"1 kOhm\"\n",
            "",
            "error[E0209]: branch 'ohms' has no resistance in state 'dead'",
        ),
        (
            "ohms = \"250 Ohm\"",
            "ohms = \"{250 - 250}\"",
            "error[E0211]: resistance of branch 'ohms' in state 'right' must be positive",
        ),
        (
            "after = \"{t_step}\"",
            "after = \"{0 - t_step}\"",
            "error[E0211]: after of transition 1 must not be negative",
        ),
        (
            "name = \"stay\"\n",
            "name = \"state\"\n",
            "error[E0209]: 'state' of the state machine: another value has the same name, both \
             are one result column",
        ),
    ] {
        let mut err = refused(old, new);
        if new.contains("state") {
            let lib = Lib::changed(SEQUENCER, old, new);
            let path = lib.0.join(SEQUENCER);
            let part = fs::read_to_string(&path).expect("part");
            fs::write(&path, part.replace("stay = time", "state = time")).expect("write");
            err = lib.refused(&body);
        }
        assert!(err.contains(text), "{err}, not {text}");
    }
}

/// LoHuWiKa#280: one problem, one message.
#[test]
fn variable_named_state_is_reported_once() {
    let lib = Lib::changed(SEQUENCER, "name = \"stay\"\n", "name = \"state\"\n");
    let path = lib.0.join(SEQUENCER);
    let part = fs::read_to_string(&path).expect("part");
    fs::write(&path, part.replace("stay = time", "state = time")).expect("write");
    let err = lib.refused(&sequencer("", ".op"));
    assert_eq!(err.matches("E0209").count(), 1, "{err}");
    let text = "error[E0209]: 'state' of the state machine: another value has the same name";
    assert!(err.contains(text), "{err}");
}

/// A measurement at an edge of the state.
#[test]
fn measure_of_a_state_machine() {
    let tran = ".tran 1m 4m 0 1m\n.meas tran q integ i(v2)";
    let r = run_with(&[], LIB, &receiver(EDGE, tran));
    assert_eq!(r.code, 0, "{}", r.err);
    // 2 mA for 3 ms and 10 mA for 1 ms.
    let q = meas_value(&r.err, "q");
    assert!((q + 16e-6).abs() < 1e-9, "{q}");
}
