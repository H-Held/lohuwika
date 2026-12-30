// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#323: options that only a `.tran` run uses are refused with every other analysis.

mod support;

use support::{cli, Scratch};

const USAGE: &str = "Run 'lohuwika --help' for usage.\n";

/// One netlist per analysis without `.tran`.
fn others(s: &mut Scratch) -> Vec<(&'static str, String)> {
    let net = "Vp in a 0\nR1 a out 1k\nC1 out 0 1u\n";
    [
        ("op", ".op"),
        ("dc", ".dc V1 0 1 0.5"),
        ("ac", ".ac dec 10 1 1k"),
        ("loop", ".ac dec 10 1 1k\n.loop Vp"),
        ("noise", ".noise v(out) V1 dec 10 1 1k"),
        ("pz", ".pz in 0 out 0 vol pz"),
    ]
    .map(|(name, line)| {
        let source = if name == "ac" { "1 ac 1" } else { "1" };
        let text = format!("t\nV1 in 0 {source}\n{net}{line}\n.end\n");
        (name, s.write(&format!("{name}.cir"), &text))
    })
    .to_vec()
}

/// C1: an error also when the file does not exist; nothing is written.
#[test]
fn t323_reuse_needs_a_tran() {
    let mut s = Scratch::new();
    let out = s.path("o.csv").display().to_string();
    let op = s.path("op.csv").display().to_string();
    for (name, net) in others(&mut s) {
        let args = ["run", &net, "--reuse", "nofile.bin", "-o", &out];
        let r = cli(&[&args[..], &["--op-out", &op]].concat());
        let want =
            "lohuwika: error: --reuse needs a .tran analysis and excludes --cosim and --power\n";
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{name}: {}", r.err);
        assert_eq!(r.err, want, "{name}");
        assert!(!s.path("o.csv").exists() && !s.path("op.csv").exists());
    }
}

#[test]
fn t323_options_without_effect_are_refused() {
    let mut s = Scratch::new();
    let out = s.path("o.bin").display().to_string();
    let nets = others(&mut s);
    for (options, shown) in [
        (&["--fast"][..], "--fast"),
        (&["--max-step", "1u"], "--max-step"),
        (&["--max-steps", "5"], "--max-steps"),
    ] {
        for (name, net) in &nets {
            let r = cli(&[&["run", net.as_str()], options].concat());
            let want = format!("lohuwika: error: {shown} needs a .tran analysis\n{USAGE}");
            assert_eq!((r.code, r.out.as_str(), r.err), (2, "", want), "{name}");
        }
    }
    // The other analyses have their own text for these.
    let op = nets[0].1.as_str();
    for (options, shown) in [
        (&["--format", "bin", "-o", &out][..], "--format bin"),
        (&["--thin", "0.1"], "--thin"),
    ] {
        let r = cli(&[&["run", op], options].concat());
        let want = format!("lohuwika: error: {shown} needs a .tran analysis\n{USAGE}");
        assert_eq!((r.code, r.out.as_str(), r.err), (2, "", want));
    }
    assert!(!s.path("o.bin").exists());
}

/// Options with an effect, or that only allow something, stay; `--cache` tells that it is off.
#[test]
fn t323_other_options_stay() {
    let mut s = Scratch::new();
    for (name, net) in others(&mut s) {
        let plain = cli(&["run", &net]);
        assert_eq!(plain.code, 0, "{name}: {}", plain.err);
        for options in [
            &["--threads", "1"][..],
            &["--max-ram", "1G"],
            &["--fixed-step"],
            &["--no-cache"],
        ] {
            let r = cli(&[&["run", net.as_str()], options].concat());
            assert_eq!((r.code, &r.out, &r.err), (0, &plain.out, &plain.err));
        }
        let r = cli(&["run", &net, "--cache"]);
        assert_eq!((r.code, &r.out), (0, &plain.out), "{name}");
        assert_eq!(r.err.matches("cache: off without .tran\n").count(), 1);
    }
    // `.options fast` of the netlist is no option of the command line.
    let net = s.write("fast.cir", "t\nV1 a 0 1\nR1 a 0 1k\n.options fast=1\n.op\n");
    assert_eq!(cli(&["run", &net]).code, 0);
}

/// C3: with `.tran` all of them work as before.
#[test]
fn t323_with_tran_as_before() {
    let mut s = Scratch::new();
    let net = "t\nV1 in 0 sin(0 1 1k)\nR1 in out 1k\nC1 out 0 1u\n.tran 10u 2m\n.end\n";
    let net = s.write("n.cir", net);
    let bin = s.path("o.bin").display().to_string();
    let r = cli(&["run", &net, "--format", "bin", "-o", &bin]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let plain = cli(&["run", &net]);
    let r = cli(&["run", &net, "--reuse", &bin]);
    assert_eq!((r.code, r.out, r.err.as_str()), (0, plain.out, ""));
    for options in [&["--fast"][..], &["--max-step", "1u"], &["--thin", "0.1"]] {
        assert_eq!(cli(&[&["run", net.as_str()], options].concat()).code, 0);
    }
    let r = cli(&["run", &net, "--max-steps", "5"]);
    assert!(r.code == 1 && r.err.contains("maximum step count 5 exceeded"));
    let r = cli(&["run", &net, "--reuse", "nofile.bin"]);
    assert!(r.code == 1 && r.err.starts_with("lohuwika: error E1012: nofile.bin: "));
}
