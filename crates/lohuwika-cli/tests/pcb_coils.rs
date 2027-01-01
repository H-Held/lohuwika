// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Coils of a board in netlists (LoHuWiKa#178): `.board` and `coil=` in every command that reads
//! a netlist. The values themselves: `lohuwika-layout`, `tests/coil.rs`.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lohuwika-layout/tests/fixtures"
);
const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
const BOARD: &str = ".board \"bar.kicad_pcb\" config=\"bar.toml\"\n";

/// Folder of one test with the straight track of 100 mm as `bar.kicad_pcb`, coil `bar`.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("lohuwika-coils-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("scratch directory");
        let dir = Self(p);
        dir.write("bar.kicad_pcb", &fixture("coil_straight_track.kicad_pcb"));
        // A coarser grid: the tests compare, they do not measure.
        let config = fixture("coil_straight_track.toml").replace("= 0.1", "= 0.25");
        dir.write("bar.toml", &config);
        dir
    }

    fn write(&self, name: &str, text: &str) -> String {
        let p = self.0.join(name);
        fs::write(&p, text).expect("write file");
        p.to_string_lossy().into_owned()
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    /// Inductance in H and resistance in ohm as `layout coil` says them.
    fn values(&self) -> (f64, f64) {
        let (code, out, err) = cli(&[
            "layout",
            "coil",
            &self.path("bar.kicad_pcb"),
            "--config",
            &self.path("bar.toml"),
            "--json",
        ]);
        assert_eq!(code, 0, "{err}");
        let v: Value = serde_json::from_str(&out).expect("JSON");
        let of = |key: &str| {
            let v = v["results"]["coils"][0][key].as_f64();
            v.expect("number")
        };
        (of("inductance_nh") * 1e-9, of("resistance_mohm") * 1e-3)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(name: &str) -> String {
    fs::read_to_string(Path::new(FIXTURES).join(name)).expect("fixture")
}

fn cli(args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lohuwika_cli::run_with_trace_env(&args, None, &mut out, &mut err);
    let text = |b: Vec<u8>| String::from_utf8(b).expect("UTF-8").replace('\\', "/");
    (code, text(out), text(err))
}

/// The rows of a CSV: names and values; words that are no numbers are NaN.
fn table(csv: &str) -> (Vec<String>, Vec<Vec<f64>>) {
    let mut lines = csv.lines().filter(|l| !l.starts_with('#'));
    let head = lines.next().expect("header");
    let head = head.split(',').map(str::to_owned).collect();
    let row = |l: &str| {
        l.split(',')
            .map(|w| w.parse().unwrap_or(f64::NAN))
            .collect()
    };
    (
        head,
        lines.take_while(|l| l.contains(',')).map(row).collect(),
    )
}

fn column(csv: &str, name: &str) -> Vec<f64> {
    let (head, rows) = table(csv);
    let k = head.iter().position(|h| h == name);
    let k = k.unwrap_or_else(|| panic!("no {name} in {head:?}"));
    rows.iter().map(|r| r[k]).collect()
}

#[track_caller]
fn close(got: f64, want: f64, part: f64) {
    let near = (got - want).abs() <= part * want.abs().max(1e-15);
    assert!(near, "{got} instead of {want}");
}

const STEP: &str = "V1 in 0 PULSE(0 1 0 1p 1p 1 2)\nR1 in a 10\n";

/// C7, C12: final current and time constant; a run without a typed value has no notice.
#[test]
fn c7_c12_step_into_the_coil() {
    let dir = Dir::new("c7");
    let (l, r) = dir.values();
    let text = format!("t\n{STEP}L1 a 0 coil=bar\n{BOARD}.tran 0.05n 200n\n.end\n");
    let (code, out, err) = cli(&["run", &dir.write("c.cir", &text)]);
    assert_eq!((code, err.as_str()), (0, ""));
    let (time, amps) = (column(&out, "time"), column(&out, "i(l1)"));
    let last = 1.0 / (10.0 + r);
    close(*amps.last().expect("rows"), last, 1e-4);
    let level = last * (1.0 - lohuwika_math::exp(-1.0));
    let k = amps.iter().position(|i| *i >= level).expect("level");
    let part = (level - amps[k - 1]) / (amps[k] - amps[k - 1]);
    let tau = time[k - 1] + part * (time[k] - time[k - 1]);
    close(tau, l / (10.0 + r), 0.02);
    // The node between resistance and inductance has a column, as `rs` of a diode.
    assert_eq!(
        table(&out).0,
        ["time", "v(in)", "v(a)", "v(l1#coil)", "i(v1)", "i(l1)"]
    );
}

/// C8, C9 and the other errors in the netlist, with their lines.
#[test]
fn c8_c9_errors_in_the_netlist() {
    let dir = Dir::new("c8");
    let config = dir.path("bar.toml").replace('\\', "/");
    for (coil, board, line, want) in [
        (
            "coil=x",
            "",
            4,
            "error E1482: L1: coil=x needs a .board line".to_owned(),
        ),
        (
            "coil=nope",
            BOARD,
            4,
            format!("error E1483: L1: no coil 'nope' in {config}"),
        ),
        (
            "coil=",
            BOARD,
            4,
            "error E1489: L1: coil= needs the name of a coil".to_owned(),
        ),
        (
            "coil=bar",
            ".board\n",
            5,
            "error E1489: .board: expected \"<file.kicad_pcb>\" [config=\"<file>\"] [parasitics=off|selected|full] [coupling=off|on]".to_owned(),
        ),
        (
            "coil=bar",
            ".board \"bar.kicad_pcb\" conf=\"bar.toml\"\n",
            5,
            "error E1489: .board: expected \"<file.kicad_pcb>\" [config=\"<file>\"] [parasitics=off|selected|full] [coupling=off|on]".to_owned(),
        ),
        (
            "coil=bar",
            ".board \"bar.kicad_pcb\" config=\"bar.toml\"\n.board \"bar.kicad_pcb\"\n",
            6,
            "error E1489: .board: only one .board line is supported".to_owned(),
        ),
    ] {
        let text = format!("t\n{STEP}L1 a 0 {coil}\n{board}.tran 1n 20n\n.end\n");
        let file = dir.write("c.cir", &text);
        let (code, out, err) = cli(&["run", &file]);
        assert_eq!((code, out.as_str()), (1, ""), "{coil}: {err}");
        let file = file.replace('\\', "/");
        let first = err.lines().next().unwrap_or_default();
        assert_eq!(first, format!("{file}:{line}: {want}"));
    }
    let inside = format!(
        "t\n{STEP}X1 a 0 s\n.subckt s p n\nL1 p n coil=bar\n{BOARD}.ends\n.tran 1n 20n\n.end\n"
    );
    let (code, _, err) = cli(&["run", &dir.write("c.cir", &inside)]);
    assert_eq!(code, 1);
    assert!(err.contains("E1489: .board: not inside a .subckt"), "{err}");
}

/// C10: a missing board stops the run and writes nothing, also when no coil is in use.
#[test]
fn c10_missing_board() {
    let dir = Dir::new("c10");
    let output = dir.path("out.csv");
    for l in ["L1 a 0 coil=bar", "L1 a 0 1u"] {
        let text = format!("t\n{STEP}{l}\n.board \"none.kicad_pcb\"\n.tran 1n 20n\n.end\n");
        let (code, _, err) = cli(&["run", &dir.write("c.cir", &text), "-o", &output]);
        assert_eq!(code, 1);
        assert!(
            err.contains(":5: error E0700: cannot read board '"),
            "{err}"
        );
        assert!(!Path::new(&output).exists());
    }
    let text =
        format!("t\n{STEP}L1 a 0 coil=bar\n.board bar.kicad_pcb config=no.toml\n.tran 1n 20n\n");
    let (code, _, err) = cli(&["run", &dir.write("c.cir", &text)]);
    assert_eq!(code, 1);
    assert!(
        err.contains(":5: error E0705: cannot read config '"),
        "{err}"
    );
}

/// C11: the typed value wins, the resistance stays, one notice.
#[test]
fn c11_typed_inductance() {
    let dir = Dir::new("c11");
    let (l, r) = dir.values();
    let run = |coil: &str| {
        let text = format!(
            "t\n{STEP}{coil}\n.tran 10n 4u\n.meas tran i find i(L1) at=0.3u\n\
             .meas tran e find i(L1) at=4u\n.end\n"
        );
        let (code, out, err) = cli(&["run", &dir.write("c.cir", &text)]);
        assert_eq!(code, 0, "{err}");
        (out, err)
    };
    let (out, err) = run(&format!("L1 a 0 4.7u coil=bar\n{BOARD}"));
    let notices: Vec<&str> = err.lines().filter(|l| l.contains("notice: ")).collect();
    assert_eq!(notices.len(), 1, "{err}");
    let text = "notice: L1: typed inductance used instead of coil 'bar' (";
    let at = notices[0].find(text).unwrap_or_else(|| panic!("{err}"));
    let nano = notices[0][at + text.len()..]
        .strip_suffix(" nH)")
        .expect("unit");
    close(nano.parse().expect("number"), l * 1e9, 1e-5);
    let (other, _) = run(&format!("L1 b 0 4.7u\nR9 a b {r:e}\n"));
    let (a, b) = (column(&out, "i(l1)"), column(&other, "i(l1)"));
    close(*a.last().expect("rows"), *b.last().expect("rows"), 1e-6);
}

/// C13: the file of `layout coil --netlist` has the same waveform.
#[test]
fn c13_exported_subcircuit() {
    let dir = Dir::new("c13");
    let lib = dir.path("coil.lib");
    let (code, _, err) = cli(&[
        "layout",
        "coil",
        &dir.path("bar.kicad_pcb"),
        "--config",
        &dir.path("bar.toml"),
        "--netlist",
        &lib,
    ]);
    assert_eq!(code, 0, "{err}");
    let run = |coil: &str| {
        let text = format!("t\n{STEP}{coil}\n.tran 0.1n 100n\n.end\n");
        let (code, out, err) = cli(&["run", &dir.write("c.cir", &text)]);
        assert_eq!(code, 0, "{err}");
        (column(&out, "time"), column(&out, "i(v1)"))
    };
    let direct = run(&format!("L1 a 0 coil=bar\n{BOARD}"));
    let exported = run("X1 a 0 bar\n.include \"coil.lib\"");
    assert_eq!(direct.0.len(), exported.0.len());
    for (a, b) in direct.1.iter().zip(&exported.1) {
        assert!((a - b).abs() <= 1e-6 * 0.1, "{a} {b}");
    }
}

/// An output never replaces the board or its config.
#[test]
fn board_and_config_are_inputs() {
    let dir = Dir::new("inputs");
    let text = format!("t\n{STEP}L1 a 0 coil=bar\n{BOARD}.tran 1n 20n\n.end\n");
    let netlist = dir.write("c.cir", &text);
    let (board, config) = (dir.path("bar.kicad_pcb"), dir.path("bar.toml"));
    for (file, what) in [
        (&board, "the board of the netlist"),
        (&config, "the config file"),
    ] {
        let before = fs::read(file).expect("input");
        let (code, _, err) = cli(&["run", &netlist, "-o", file]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains(&format!("is {what}")), "{err}");
        assert_eq!(before, fs::read(file).expect("input"));
    }
    for (file, what) in [(&board, "the board"), (&config, "the config file")] {
        let (code, _, err) = cli(&[
            "layout",
            "coil",
            &board,
            "--config",
            &config,
            "--netlist",
            file,
        ]);
        assert_eq!(code, 2, "{err}");
        assert!(
            err.contains(&format!(
                "--netlist: '{}' is {what}",
                file.replace('\\', "/")
            )),
            "{err}"
        );
    }
    let (code, _, err) = cli(&["layout", "info", &board, "--netlist", &dir.path("x.lib")]);
    assert_eq!(code, 2);
    assert!(
        err.contains("E0706: --netlist is an option of the tool coil, not 'info'"),
        "{err}"
    );
}

/// `.board` in an included file: its path counts from the folder of that file.
#[test]
fn path_counts_from_the_file_with_the_line() {
    let dir = Dir::new("include");
    fs::create_dir_all(dir.0.join("pcb")).expect("folder");
    for f in ["bar.kicad_pcb", "bar.toml"] {
        fs::rename(dir.0.join(f), dir.0.join("pcb").join(f)).expect("move");
    }
    dir.write("pcb/coils.inc", BOARD);
    let run = |line: &str| {
        let text = format!("t\n{STEP}L1 a 0 coil=BAR\n{line}\n.tran 1n 20n\n.end\n");
        cli(&["run", &dir.write("c.cir", &text)])
    };
    let (code, _, err) = run(".include \"pcb/coils.inc\"");
    assert_eq!((code, err.as_str()), (0, ""));
    let (code, _, err) = run(BOARD.trim_end());
    assert_eq!(code, 1);
    assert!(err.contains("E0700"), "{err}");
}

/// Every analysis of `run` gives the result of a circuit with the two values typed in.
#[test]
fn every_analysis_takes_the_coil() {
    let dir = Dir::new("analyses");
    let (l, r) = dir.values();
    let coil = format!("L1 a 0 coil=bar\n{BOARD}");
    let typed = format!("L1 b 0 {l:e}\nR9 a b {r:e}\n");
    let compare = |name: &str, body: &str, options: &[&str], columns: &[&str]| {
        let run = |part: &str| {
            let text = format!("t\n{}\n.end\n", body.replace("COIL", part));
            let file = dir.write("c.cir", &text);
            let mut args = vec!["run", file.as_str()];
            args.extend(options);
            let (code, out, err) = cli(&args);
            assert_eq!(code, 0, "{name}: {err}");
            out
        };
        let (a, b) = (run(&coil), run(&typed));
        for c in columns {
            let (x, y) = (column(&a, c), column(&b, c));
            assert!(
                !x.is_empty() && x.len() == y.len(),
                "{name}: {} {}",
                x.len(),
                y.len()
            );
            let most = y.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
            for (p, q) in x.iter().zip(&y) {
                assert!((p - q).abs() <= 1e-5 * most, "{name} {c}: {p} {q}");
            }
        }
    };
    let ac = "V1 in 0 0 ac 1\nR1 in a 10\nCOIL.ac dec 5 1k 1g";
    compare("ac", ac, &[], &["freq_hz", "mag_db(a)"]);
    let dc = "V1 in 0 0\nR1 in a 10\nCOIL.dc V1 0 1 0.25";
    compare("dc", dc, &[], &["v1", "v(a)", "i(l1)"]);
    let dc = ".param x=1\nV1 in 0 1\nR1 in a {x}\nCOIL.dc param x 1 3 1";
    compare("dc param", dc, &[], &["v(a)", "i(l1)"]);
    let text = format!("t\nV1 in 0 1\nR1 in a 10\n{coil}.op\n.end\n");
    let (code, out, err) = cli(&["run", &dir.write("c.cir", &text)]);
    assert_eq!(code, 0, "op: {err}");
    let amps = out.lines().find_map(|l| l.strip_prefix("i(v1),"));
    let amps = amps.and_then(|v: &str| v.split(',').next()?.parse().ok());
    close(amps.expect("current"), -1.0 / (10.0 + r), 1e-6);
    let noise = "V1 in 0 0\nR1 in a 10\nCOIL.noise v(a) V1 dec 3 1k 1g";
    compare("noise", noise, &[], &["onoise_v_per_rthz"]);
    let pz = "I1 0 a 0\nR1 a 0 10\nC1 a 0 1n\nCOIL.pz a 0 a 0 cur pz";
    compare("pz", pz, &[], &["real_hz", "imag_hz"]);
    let gain = "G1 y 0 x 0 1\nR1 y a 10\nCOILC1 a 0 1n\nVp a x 0\n.loop Vp\n.ac dec 5 1k 1g";
    compare("loop", gain, &[], &["mag_db(loop)"]);
    let step = ".param x=1\nV1 in 0 PULSE(0 1 0 1n 1n 1 2)\nR1 in a {x}\nCOIL\
                .step param x 5 10 5\n.tran 1n 50n";
    compare("step", step, &[], &["step", "i(l1)"]);
    let shoot = "V1 in 0 SIN(0 1 10meg)\nR1 in a 10\nCOIL.tran 1n 200n";
    compare("shoot", shoot, &["--shoot", "100n"], &["i(l1)"]);
    // Without tolerances: `--mc` draws for the coil too, but not for its resistance.
    let mc = "V1 in 0 PULSE(0 1 0 1n 1n 1 2)\nR1 in a 10\nCOIL.tol r 0\n.tol l 20\n.tran 1n 50n";
    compare("mc", mc, &["--mc", "3", "--seed", "1"], &["i(l1)"]);
    compare("wc", mc, &["--wc"], &["i(l1)"]);
}

/// Commands besides `run`, each with a good board and with a missing one.
#[test]
fn other_commands_take_or_refuse_the_board() {
    let dir = Dir::new("commands");
    let netlist = |board: &str, typed: &str| {
        let text = format!(
            "t\n{STEP}L1 a 0 {typed} coil=bar\n.board \"{board}\" config=\"bar.toml\"\n\
             .tran 1n 100n\n.meas tran i find i(L1) at=100n\n.check i min=0.09 max=0.11\n.end\n"
        );
        dir.write("c.cir", &text)
    };
    dir.write(
        "c.lohuwika.toml",
        "netlist = \"c.cir\"\n[[tests]]\nname = \"current\"\n\
         run = { analysis = \"tran\", stop = \"100 ns\" }\n\
         expect = [{ probe = \"i(l1)\", at = \"100 ns\", min = \"90 mA\", max = \"110 mA\" }]\n",
    );
    dir.write(
        "m.csv",
        "time[s],i[A]\n0,0\n50e-9,0.09\n70e-9,0.098\n100e-9,0.0995\n",
    );
    let project = dir.path("c.lohuwika.toml");
    for board in ["bar.kicad_pcb", "none.kicad_pcb"] {
        let good = board == "bar.kicad_pcb";
        let file = netlist(board, "1n");
        let notice = "notice: L1: typed inductance used instead of coil 'bar' (";

        let (code, out, err) = cli(&[
            "robust",
            &file,
            "--parts",
            "L1",
            "--faults",
            "open,short,drift",
        ]);
        assert_eq!(err.contains("E0700"), !good, "robust: {err}");
        assert_eq!(
            err.matches(notice).count(),
            usize::from(good),
            "robust: {err}"
        );
        assert_eq!(
            out.contains("L1   | open"),
            good,
            "robust {code}: {out}{err}"
        );

        let (code, out, err) = cli(&["test", &project]);
        assert_eq!(err.contains("E0700"), !good, "test: {err}");
        assert_eq!(
            err.matches(notice).count(),
            usize::from(good),
            "test: {err}"
        );
        assert_eq!(code == 0, good, "test: {out}{err}");

        let report = dir.path("r.pdf");
        let (code, _, err) = cli(&["report", &file, "--pdf", &report]);
        assert_eq!(err.contains("E0700"), !good, "report {code}: {err}");

        let (code, _, err) = cli(&["run", &file, "--library", LIBRARY, "-o", &dir.path("l.csv")]);
        assert_eq!(code == 0, good, "run --library: {err}");

        let text = format!(
            "t\nV1 in 0 1\nX1 in a generic_resistor r=10\nL1 a 0 coil=bar\n\
             .board \"{board}\" config=\"bar.toml\"\n.tran 1n 100n\n.end\n"
        );
        let (code, _, err) = cli(&[
            "fit",
            &dir.write("fit.cir", &text),
            "--library",
            LIBRARY,
            "--measurement",
            &dir.path("m.csv"),
            "--param",
            "X1.r=5..20",
            "--target",
            "i(l1)=i",
        ]);
        assert_eq!(err.contains("E0700"), !good, "fit: {err}");
        assert_eq!(code == 0, good, "fit: {err}");
    }
}

/// `import asc` keeps the line and says when the board is missing.
#[test]
fn schematic_with_a_board() {
    let dir = Dir::new("asc");
    let sheet = |board: &str| {
        format!(
            "Version 4\nSHEET 1 880 680\nWIRE 96 96 0 96\nFLAG 0 176 0\nFLAG 96 176 0\n\
             SYMBOL voltage 0 80 R0\nSYMATTR InstName V1\nSYMATTR Value 1\n\
             SYMBOL ind 80 80 R0\nSYMATTR InstName L1\nSYMATTR Value coil=bar\n\
             TEXT 0 300 Left 2 !.board \"{board}\" config=\"bar.toml\"\nTEXT 0 330 Left 2 !.op\n"
        )
    };
    let out = dir.path("s.cir");
    let (code, _, err) = cli(&[
        "import",
        "asc",
        &dir.write("s.asc", &sheet("bar.kicad_pcb")),
        "-o",
        &out,
    ]);
    assert_eq!((code, err.as_str()), (0, ""));
    let (code, _, err) = cli(&["run", &out]);
    assert_eq!(code, 0, "{err}");
    let (code, _, err) = cli(&[
        "import",
        "asc",
        &dir.write("s.asc", &sheet("none.kicad_pcb")),
        "-o",
        &out,
    ]);
    assert_eq!(code, 0);
    assert!(
        err.contains("does not take the netlist yet: ") && err.contains("E0700"),
        "{err}"
    );
    let (code, _, err) = cli(&[
        "import",
        "asc",
        &dir.path("s.asc"),
        "-o",
        &dir.path("bar.toml"),
    ]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("bar.toml' is the config file"), "{err}");
}

/// A changed board or config is a miss, the same ones are a hit.
#[test]
fn stored_results_know_the_board() {
    let dir = Dir::new("cache");
    let text = format!("t\n{STEP}L1 a 0 coil=bar\n{BOARD}.tran 1n 20n\n.end\n");
    let file = dir.write("c.cir", &text);
    dir.write(
        "c.lohuwika.toml",
        "[simulation]\ncache_min_seconds = 0\ncache_dir = \"stored\"\n",
    );
    let run = || {
        let (code, out, err) = cli(&["run", "--cache", &file]);
        assert_eq!(code, 0, "{err}");
        (out, err)
    };
    let (first, err) = run();
    assert!(err.contains("cache: stored"), "{err}");
    let (again, err) = run();
    assert!(err.contains("cache: hit"), "{err}");
    assert_eq!(first, again);
    let board = fs::read_to_string(dir.path("bar.kicad_pcb")).expect("board");
    dir.write("bar.kicad_pcb", &board.replace("(width 1)", "(width 2)"));
    let (wide, err) = run();
    assert!(err.contains("cache: miss, changed: board "), "{err}");
    assert_ne!(first, wide);
    let config = fs::read_to_string(dir.path("bar.toml")).expect("config");
    dir.write("bar.toml", &config.replace("= 0.25", "= 0.2"));
    let (_, err) = run();
    assert!(err.contains("cache: miss, changed: board "), "{err}");
}

/// C21: the commands of the section `coil` and the netlist of the first example run as printed.
#[test]
fn c21_documented_commands_run() {
    let doc = |name: &str| {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/api");
        let text = fs::read_to_string(p.join(name)).expect("document");
        text.replace("\r\n", "\n")
    };
    let block = |text: &str, start: &str| {
        let after = text.split(start).nth(1).expect("block");
        after.split("```").next().expect("end").trim().to_owned()
    };
    let dir = Dir::new("docs");
    let config = fixture("coil_straight_track.toml").replace("\"bar\"", "\"ant\"");
    dir.write("board.kicad_pcb", &fixture("coil_straight_track.kicad_pcb"));
    dir.write(
        "antenna.kicad_pcb",
        &fixture("coil_straight_track.kicad_pcb"),
    );
    dir.write("lohuwika-layout.toml", &config);
    dir.write("coils.toml", &config);

    let text = doc("layout.md");
    let section = text.split("\n## Tool `coil`").nth(1).expect("section");
    assert!(section.contains("**Limits:**") && section.contains("No skin effect"));
    for code in ["E1480", "E1481", "E1484", "E1485", "E1486", "E1487"] {
        assert!(text.contains(&format!("| {code} |")), "{code}");
    }
    let commands = block(section, "```sh");
    assert_eq!(commands.lines().count(), 3);
    for c in commands.lines() {
        let words: Vec<String> = c
            .split(' ')
            .skip(1)
            .map(|w| {
                if w.contains('.') {
                    dir.path(w)
                } else {
                    w.to_owned()
                }
            })
            .collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let (code, out, err) = cli(&words);
        assert_eq!((code, err.as_str()), (0, ""), "{c}");
        assert!(out.contains("inductance_nh"), "{c}: {out}");
    }
    assert!(Path::new(&dir.path("coils.lib")).is_file());

    let netlist = block(&doc("pcb-coils.md"), "```spice");
    let (code, _, err) = cli(&["run", &dir.write("d.cir", &netlist)]);
    assert_eq!((code, err.as_str()), (0, ""));
    for code in ["E1482", "E1483", "E1488", "E1489"] {
        assert!(
            doc("pcb-coils.md").contains(&format!("| {code} |")),
            "{code}"
        );
    }
}

/// Project files (LoHuWiKa#335) and `import kicad` (LoHuWiKa#242) read the netlist on their own ways.
#[test]
fn project_files_and_kicad_projects() {
    let dir = Dir::new("projects");
    let (_, r) = dir.values();
    let project = dir.write(
        "p.lohuwika.toml",
        "format_version = \"1.0\"\nnetlist = \"p.cir\"\n\n\
         [[sweep]]\nparam = \"rs\"\nvalues = [10, 20]\n",
    );
    let netlist = |board: &str, coil: &str| {
        let text = format!(
            "t\n.param rs=10\nV1 in 0 1\nR1 in a {{rs}}\nL1 a 0 coil={coil}\n\
             .board \"{board}\" config=\"bar.toml\"\n.tran 1n 1u\n.meas tran i find i(V1) at=1u\n.end\n"
        );
        dir.write("p.cir", &text)
    };
    netlist("bar.kicad_pcb", "bar");
    let (code, out, err) = cli(&["check-project", &project]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = cli(&["run", &project]);
    assert_eq!(code, 0, "{err}");
    for rs in [10.0, 20.0] {
        let want = -1.0 / (rs + r);
        let mut numbers = out
            .split(|c: char| c == ',' || c == '=' || c.is_whitespace())
            .filter_map(|w| w.parse::<f64>().ok());
        assert!(
            numbers.any(|v| (v / want - 1.0).abs() < 1e-4),
            "{want}: {out}"
        );
    }
    netlist("none.kicad_pcb", "bar");
    for command in ["check-project", "run"] {
        let (code, out, err) = cli(&[command, &project]);
        assert_eq!(code, 1, "{command}: {out}{err}");
        assert!((out + &err).contains("E0700"), "{command}: {err}");
    }
    netlist("bar.kicad_pcb", "nosuch");
    let (code, out, err) = cli(&["check-project", &project]);
    assert_eq!(code, 1, "{out}{err}");
    assert!((out + &err).contains("E1483"), "{err}");

    // A `.board` line as a text item of a schematic.
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/kicad-rc");
    for file in ["rc.kicad_pro", "rc.kicad_sch"] {
        let text = fs::read_to_string(example.join(file)).expect("example");
        for (folder, board) in [("good", "bar"), ("bad", "none")] {
            let line = format!(".board \\\"../{board}.kicad_pcb\\\" config=\\\"../bar.toml\\\"\\n");
            fs::create_dir_all(dir.path(folder)).expect("folder");
            let text = text.replacen(".tran ", &format!("{line}.tran "), 1);
            dir.write(&format!("{folder}/{file}"), &text);
        }
    }
    let import = |folder: &str, to: &str| {
        let from = dir.path(&format!("{folder}/rc.kicad_pro"));
        cli(&["import", "kicad", &from, "-o", &dir.path(to)])
    };
    let (code, _, err) = import("good", "good/n.cir");
    assert_eq!((code, err.as_str()), (0, ""));
    let written = fs::read_to_string(dir.path("good/n.cir")).expect("netlist");
    assert!(written.contains(".board \"../bar.kicad_pcb\""), "{written}");
    let (code, _, err) = import("bad", "bad/n.cir");
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("E0700"), "{err}");
    // The board of the line is an input: no output replaces it.
    let (code, _, err) = import("good", "bar.kicad_pcb");
    assert_eq!(code, 2, "{err}");
    let board = fs::read_to_string(dir.path("bar.kicad_pcb")).expect("board");
    assert_eq!(board, fixture("coil_straight_track.kicad_pcb"));
}
