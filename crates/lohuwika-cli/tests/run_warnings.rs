// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#151: `lohuwika run` and `lohuwika test` print the warnings of the engine.
#![allow(clippy::unwrap_used)]

use crate::fake;
use crate::support;

use fake::{Fake, Script};
use support::{cli, Scratch, NO_OP_WARNING as NO_OP};

const COARSE: &str =
    "warning: Coarse fixed step: fast dynamics may be lost; use adaptive mode or smaller step.\n";

/// RC low pass; `tran` with a maximum step above a fifth of the stop time is coarse.
fn rc(tran: &str) -> String {
    format!("* rc\nV1 in 0 1\nR1 in out 1k\nC1 out 0 1u\n.tran {tran}\n.end\n")
}

/// No operating point: the source turns off when its output is high.
fn no_op(tran: &str) -> String {
    format!("* no op\nB1 b 0 V=v(c)>0.5 ? 0 : 1\nR1 b c 1k\nC1 c 0 1u\n.tran {tran}\n.end\n")
}

/// Exit code, standard output and error of `lohuwika run <args> <netlist>`.
fn run(text: &str, args: &[&str]) -> (i32, String, String) {
    let mut s = Scratch::new();
    let net = s.write("c.cir", text);
    let mut all = vec!["run"];
    all.extend(args);
    all.push(&net);
    let r = cli(&all);
    (r.code, r.out, r.err.replace(&net, "c.cir"))
}

#[test]
fn c1_coarse_fixed_step() {
    let (code, out, err) = run(&rc("1m 2m 0 1m"), &["--fixed-step"]);
    assert_eq!((code, err.as_str()), (0, COARSE));
    assert!(out.starts_with("time,"), "{out}");
    // Negative: adaptive, and a step that is fine enough.
    assert_eq!(run(&rc("1m 2m 0 1m"), &[]).2, "");
    assert_eq!(run(&rc("1m 10m 0 1m"), &["--fixed-step"]).2, "");
}

#[test]
fn c2_start_from_0_v() {
    let (code, out, err) = run(&no_op("1u 100u"), &[]);
    assert_eq!((code, err.as_str()), (0, NO_OP));
    assert!(out.starts_with("time,"), "{out}");
}

#[test]
fn both_warnings_are_printed() {
    let (code, _, err) = run(&no_op("50u 100u 0 50u"), &["--fixed-step"]);
    assert_eq!((code, err), (0, format!("{NO_OP}{COARSE}")));
}

#[test]
fn c3_with_cosim() {
    let fake = Fake::start(Script::default());
    let mut s = Scratch::new();
    let cfg = s.write(
        "c.toml",
        &format!(
            "[[endpoint]]\nname = \"u1\"\naddress = \"{}\"\nencoding = \"json\"\n\
             [[endpoint.pin]]\npin = \"LED\"\nnet = \"led\"\nmode = \"out\"\n\
             v_high = 3.3\nv_low = 0.0\nr_out = 25.0\n",
            fake.address()
        ),
    );
    let net = rc("1m 2m 0 1m").replace(".tran", "R2 led 0 1k\n.tran");
    let (code, _, err) = run(&net, &["--fixed-step", "--cosim", &cfg]);
    fake.finish();
    assert_eq!((code, err.as_str()), (0, COARSE));
}

#[test]
fn c4_test_names_the_test() {
    let mut s = Scratch::new();
    s.write("c.cir", &no_op("1u 100u"));
    let project = s.write(
        "c.lohuwika.toml",
        "netlist = \"c.cir\"\n\n[[tests]]\nname = \"ramp\"\n\
         run = { analysis = \"tran\", stop = \"100 us\" }\n\
         expect = [{ probe = \"v(c)\", at = \"100 us\", min = \"0.09 V\" }]\n",
    );
    let r = cli(&["test", &project]);
    assert_eq!((r.code, r.err), (0, format!("ramp: {NO_OP}")));
    assert!(r.out.starts_with("PASS ramp"), "{}", r.out);
}

#[test]
fn c6_warning_before_the_failure() {
    let args = ["--fixed-step", "--max-steps", "1"];
    let (code, out, err) = run(&rc("1m 2m 0 1m"), &args);
    let rest = err.strip_prefix(COARSE).unwrap_or_else(|| panic!("{err}"));
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        rest.starts_with("c.cir: error: simulation failed: maximum step count 1 exceeded"),
        "{err}"
    );
    assert_eq!(rest.lines().count(), 1, "{err}");
}

#[test]
fn json_report_stays_valid() {
    let mut s = Scratch::new();
    let report = s.write("r.json", "");
    let (code, _, err) = run(&no_op("1u 100u"), &["--report", "json", &report]);
    assert_eq!((code, err.as_str()), (0, NO_OP));
    let text = std::fs::read_to_string(&report).unwrap();
    serde_json::from_str::<serde_json::Value>(&text).unwrap();
}

/// LoHuWiKa#161: with `-o` the CSV is written during the run; the warnings stay.
#[test]
fn warnings_with_output_file() {
    let mut s = Scratch::new();
    let net = s.write("c.cir", &rc("1m 2m 0 1m"));
    let csv = s.path("out.csv").to_string_lossy().into_owned();
    let r = cli(&["run", "--fixed-step", &net, "-o", &csv]);
    assert_eq!((r.code, r.err.as_str()), (0, COARSE));
    let streamed = std::fs::read_to_string(&csv).unwrap();
    let r = cli(&["run", "--fixed-step", &net]);
    assert_eq!(streamed, r.out);
    let net = s.write("n.cir", &no_op("1u 100u"));
    let r = cli(&["run", &net, "-o", &csv]);
    assert_eq!((r.code, r.err.as_str()), (0, NO_OP));
}
