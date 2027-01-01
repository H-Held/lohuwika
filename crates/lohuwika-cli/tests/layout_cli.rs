// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika layout` on the command line (LoHuWiKa#032): options, exit codes (R7), trace (R8).

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lohuwika-layout/tests/fixtures"
);

fn fixture(name: &str) -> String {
    Path::new(FIXTURES)
        .join(name)
        .to_string_lossy()
        .into_owned()
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let p =
            std::env::temp_dir().join(format!("lohuwika-cli-layout-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("scratch directory");
        Self(p)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cli(args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lohuwika_cli::run_with_trace_env(&args, None, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).expect("UTF-8"),
        String::from_utf8(err).expect("UTF-8"),
    )
}

#[test]
fn c1_info_json_through_the_binary() {
    let out = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .args([
            "layout",
            "info",
            &fixture("two_layer_small.kicad_pcb"),
            "--json",
        ])
        .output()
        .expect("run lohuwika");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let golden = fs::read_to_string(fixture("two_layer_small.info.json")).expect("golden");
    assert_eq!(String::from_utf8_lossy(&out.stdout), golden);
}

#[test]
fn options_reach_the_tool() {
    let (code, out, err) = cli(&[
        "layout",
        "info",
        &fixture("thirty_findings.kicad_pcb"),
        "--detail",
        "summary",
        "--json",
    ]);
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(
        (&v["truncated"], &v["detail"]),
        (&Value::Bool(true), &Value::from("summary"))
    );
    let (code, out, _) = cli(&["layout", "info", &fixture("two_layer_small.kicad_pcb")]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("layout info: two_layer_small.kicad_pcb (detail full)\n"),
        "{out}"
    );
}

#[test]
fn exit_codes_and_error_lines() {
    let d = Dir::new("exit");
    let missing = d.0.join("missing.kicad_pcb");
    let (code, out, err) = cli(&["layout", "info", &missing.to_string_lossy()]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.starts_with(&format!(
            "error E0700: cannot read board '{}': ",
            missing.display()
        )),
        "{err}"
    );
    let (code, _, err) = cli(&["layout", "info", &fixture("kicad6_board.kicad_pcb")]);
    assert_eq!(code, 1);
    assert!(
        err.ends_with("is not a KiCad 10 board (version 20211014)\n"),
        "{err}"
    );

    let board = d.0.join("b.kicad_pcb");
    fs::copy(fixture("two_layer_small.kicad_pcb"), &board).expect("copy");
    let b = board.to_string_lossy();
    let (code, _, err) = cli(&["layout", "info", &b, "--compare"]);
    assert_eq!(code, 2);
    assert!(
        err.starts_with("error E0704: no baseline at '")
            && err.ends_with("'; run with --save-baseline first\n"),
        "{err}"
    );
    let (code, _, err) = cli(&["layout", "info", &b, "--save-baseline"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let (code, _, err) = cli(&["layout", "info", &b, "--compare", "--json"]);
    assert_eq!((code, err.as_str()), (0, ""));
}

#[test]
fn layout_usage_errors() {
    let b = fixture("two_layer_small.kicad_pcb");
    let hint = "Run 'lohuwika --help' for usage.\n";
    for (args, msg) in [
        (
            vec!["layout"],
            "layout needs a tool and a board file: lohuwika layout <tool> <board.kicad_pcb>",
        ),
        (
            vec!["layout", "info"],
            "layout needs a tool and a board file: lohuwika layout <tool> <board.kicad_pcb>",
        ),
        (
            vec!["layout", "info", b.as_str(), "extra"],
            "layout needs a tool and a board file: lohuwika layout <tool> <board.kicad_pcb>",
        ),
        (
            vec!["layout", "info", b.as_str(), "--detail", "all"],
            "--detail must be 'full' or 'summary', got 'all'",
        ),
        (
            vec!["layout", "info", b.as_str(), "--detail"],
            "option --detail needs a value",
        ),
        (
            vec!["layout", "info", b.as_str(), "--config"],
            "option --config needs a value",
        ),
        (
            vec!["layout", "info", b.as_str(), "--group"],
            "option --group needs a value",
        ),
        (
            vec!["layout", "info", b.as_str(), "--fast"],
            "unknown option '--fast'",
        ),
    ] {
        let (code, out, err) = cli(&args);
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
        assert_eq!(err, format!("lohuwika: error: {msg}\n{hint}"), "{args:?}");
    }
}

#[test]
fn help_lists_layout() {
    let (code, out, _) = cli(&["--help"]);
    assert_eq!(code, 0);
    for s in [
        "lohuwika layout <tool> <board.kicad_pcb>",
        "--save-baseline",
        "--compare",
        "--detail full|summary",
        "--group <name>",
    ] {
        assert!(out.contains(s), "help misses {s}");
    }
}

#[test]
fn trace_records_layout_tool_and_detail() {
    let d = Dir::new("trace");
    let t = d.0.to_string_lossy().into_owned();
    let b = fixture("two_layer_small.kicad_pcb");
    let (code, _, _) = cli(&["--trace", &t, "layout", "info", &b, "--detail", "summary"]);
    assert_eq!(code, 0);
    let (code, _, _) = cli(&["--trace", &t, "layout", "info", &b]);
    assert_eq!(code, 0);
    let mut recs: Vec<Value> = Vec::new();
    for e in fs::read_dir(&d.0).expect("dir").filter_map(Result::ok) {
        for l in fs::read_to_string(e.path()).expect("read").lines() {
            recs.push(serde_json::from_str(l).expect("JSON line"));
        }
    }
    recs.sort_by_key(|r| r["t_start"].as_str().unwrap_or("").to_owned());
    assert_eq!(recs.len(), 2);
    assert_eq!(
        (&recs[0]["tool"], &recs[0]["detail"]),
        (&Value::from("layout info"), &Value::from("summary"))
    );
    assert_eq!(recs[1]["detail"], "full");
    assert!(recs[1]["result_bytes"].as_u64().is_some_and(|n| n > 100));
}

#[test]
fn dc_through_the_cli_writes_json_png_and_loss() {
    // LoHuWiKa#036 R3.
    let dir = Dir::new("dc");
    let cfg = dir.0.join("dc.toml");
    fs::write(
        &cfg,
        "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
         [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n",
    )
    .expect("config");
    let png = dir.0.join("d.png");
    let loss = dir.0.join("d.loss");
    let board = fixture("strip.kicad_pcb");
    let (code, out, err) = cli(&[
        "layout",
        "dc",
        &board,
        "--config",
        &cfg.to_string_lossy(),
        "--json",
        "--png",
        &png.to_string_lossy(),
        "--loss-out",
        &loss.to_string_lossy(),
    ]);
    assert_eq!(code, 0, "{err}");
    let v: Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(
        v["results"]["sources"][0]["voltage_mv"].as_f64(),
        Some(4.7939)
    );
    assert!(png.is_file() && loss.is_file());
    // Without --json: text report.
    let (code, out, _) = cli(&["layout", "dc", &board, "--config", &cfg.to_string_lossy()]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("layout dc: strip.kicad_pcb (detail full)\n"),
        "{out}"
    );
    assert!(out.contains("copper_loss_mw: 4.7939\n"), "{out}");
}

#[test]
fn dc_only_options_and_missing_values() {
    let (code, out, err) = cli(&[
        "layout",
        "info",
        &fixture("strip.kicad_pcb"),
        "--png",
        "x.png",
    ]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert_eq!(
        err,
        "error E0706: --loss-out and --png are options of the tool dc, not 'info'\n"
    );
    let (code, _, err) = cli(&["layout", "dc", &fixture("strip.kicad_pcb"), "--loss-out"]);
    assert_eq!(code, 2);
    assert!(err.contains("option --loss-out needs a value"), "{err}");
}

#[test]
fn field_through_the_cli_writes_view_png_and_json() {
    // LoHuWiKa#046 R1, R6.
    let dir = Dir::new("field");
    let cfg = dir.0.join("f.toml");
    fs::write(
        &cfg,
        "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
         [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n",
    )
    .expect("config");
    let html = dir.0.join("v.html");
    let png = dir.0.join("png");
    let board = fixture("strip.kicad_pcb");
    let cfg_s = cfg.to_string_lossy().into_owned();
    let (code, out, err) = cli(&[
        "layout",
        "field",
        &board,
        "--config",
        &cfg_s,
        "--json",
        "--view",
        &html.to_string_lossy(),
        // TC-046-2: `--png-dir` instead of `--png` (Henry, 2026-12-09).
        "--png-dir",
        &png.to_string_lossy(),
        "--ref-net",
        "S",
    ]);
    assert_eq!(code, 0, "{err}");
    let v: Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(v["tool"], "field");
    assert_eq!(v["results"]["reference"]["from"], "net S");
    assert!(html.is_file() && png.join("F.Cu.png").is_file() && png.join("B.Cu.png").is_file());
    let (code, _, err) = cli(&[
        "layout",
        "field",
        &board,
        "--config",
        &cfg_s,
        "--ref-net",
        "NOPE",
    ]);
    assert_eq!(code, 1);
    assert_eq!(err, "error E0940: reference net 'NOPE' not found\n");
    let (code, _, err) = cli(&["layout", "field", &board, "--view"]);
    assert_eq!(code, 2);
    assert!(err.contains("option --view needs a value"), "{err}");
}

/// LoHuWiKa#068 C4, C5, C7, C9: options and exit codes of `--ipc-check`.
#[test]
fn ipc_check_options_and_exit_codes() {
    let dir = Dir::new("ipc");
    let board = dir.0.join("strip.kicad_pcb");
    fs::copy(fixture("strip.kicad_pcb"), &board).expect("copy");
    // 5 mm strip: 7.7 A at 10 K. 1 A is fine, 20 A is not.
    let config = |amps: f64| {
        let text = format!(
            "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = {amps:.1}\n\n\
             [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n"
        );
        fs::write(dir.0.join("lohuwika-layout.toml"), text).expect("config");
    };
    let board = board.to_string_lossy().into_owned();
    let dc = |more: &[&str]| cli(&[&["layout", "dc", board.as_str()], more].concat());
    config(1.0);
    let (code, out, err) = dc(&["--ipc-check", "--strict"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("findings: none"), "{out}");
    config(20.0);
    let (code, out, _) = dc(&["--ipc-check"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("A needs ") && out.contains("(IPC-2221, ΔT 10 K), has 5.0000 mm"),
        "{out}"
    );
    let (code, strict, _) = dc(&["--ipc-check", "--strict"]);
    assert_eq!((code, strict), (3, out));
    let (code, out, _) = dc(&["--ipc-check", "--strict", "--delta-t", "100"]);
    assert_eq!(code, 0, "{out}");
    let hint = "Run 'lohuwika --help' for usage.\n";
    for (args, want) in [
        (
            &["--strict"][..],
            format!("lohuwika: error: --strict needs --ipc-check\n{hint}"),
        ),
        (
            &["--delta-t", "10"][..],
            format!("lohuwika: error: --delta-t needs --ipc-check\n{hint}"),
        ),
        (
            &["--ipc-check", "--delta-t", "x"][..],
            format!("lohuwika: error: --delta-t: cannot read value 'x'\n{hint}"),
        ),
        (
            &["--ipc-check", "--delta-t", "0"][..],
            "error E0960: --delta-t must be in (0, 100] K\n".to_owned(),
        ),
    ] {
        assert_eq!(dc(args), (2, String::new(), want));
    }
}

/// LoHuWiKa#085 C20, C24: the tool and `--suggest` on the command line.
#[test]
fn kelvin_through_the_cli() {
    let dir = Dir::new("kelvin");
    let board = dir.0.join("b.kicad_pcb");
    fs::copy(fixture("kelvin_good.kicad_pcb"), &board).expect("copy");
    let board = board.to_string_lossy();
    let (code, out, err) = cli(&["layout", "kelvin", &board, "--suggest"]);
    assert_eq!((code, err.as_str()), (0, ""));
    fs::write(dir.0.join("lohuwika-layout.toml"), out).expect("config");
    let (code, out, err) = cli(&["layout", "kelvin", &board, "--json"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(
        (&v["tool"], &v["results"][0]["shunt"]),
        (&"kelvin".into(), &"R1".into())
    );
    // TC-033-3: the list names `loops` (LoHuWiKa#033).
    // TC-034-2: and `decoupling` (LoHuWiKa#034).
    // TC-110-2: the list of tools gets `stray` (LoHuWiKa#110).
    // TC-049-2: the list of tools gets `hf` (LoHuWiKa#049).
    // TC-037-2: and `thermal` (LoHuWiKa#037).
    // TC-178-2: the list of tools gets `coil` (LoHuWiKa#178).
    // TC-080-2: the list of tools gets `peec` (LoHuWiKa#080).
    let (code, _, err) = cli(&["layout", "nosuch", &board]);
    let text =
        "error E0706: unknown layout tool 'nosuch' (tools: info, dc, field, crossings, kelvin, loops, decoupling, stray, hf, thermal, coil, peec)\n";
    assert_eq!((code, err.as_str()), (1, text));
}

/// LoHuWiKa#049: `hf` with `--freq`.
#[test]
fn hf_through_the_cli() {
    let dir = Dir::new("hf");
    let config = dir.0.join("c.toml");
    fs::write(
        &config,
        "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
         [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n",
    )
    .expect("config");
    let config = config.to_string_lossy();
    let board = fixture("return_paths.kicad_pcb");
    let args = [
        "layout", "hf", &board, "--config", &config, "--json", "--freq", "0,1e5",
    ];
    let (code, out, err) = cli(&args);
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&out).expect("JSON");
    let f = v["results"]["frequencies"].as_array().expect("frequencies");
    assert_eq!((f.len(), &f[1]["freq_hz"]), (2, &Value::from(100000.0)));
    // Errors: a negative frequency, --freq missing or with another tool.
    let (code, out, err) = cli(&["layout", "hf", &board, "--config", &config, "--freq", "-5"]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert_eq!(err, "error E0951: frequency must be >= 0 Hz\n");
    let (code, _, err) = cli(&["layout", "hf", &board, "--config", &config]);
    assert_eq!(
        (code, err.as_str()),
        (2, "error E0706: hf needs --freq <list>\n")
    );
    let (code, _, err) = cli(&["layout", "dc", &board, "--config", &config, "--freq", "1"]);
    // TC-047-2: `field` takes `--freq` too (LoHuWiKa#047 R1); the message names both tools.
    let text = "error E0706: --freq is an option of the tools hf and field, not 'dc'\n";
    assert_eq!((code, err.as_str()), (2, text));
    let (code, _, err) = cli(&["layout", "hf", &board, "--freq"]);
    assert_eq!(code, 2);
    assert!(err.contains("option --freq needs a value"), "{err}");
}

/// LoHuWiKa#080: `peec` with `--reduce`, `--ports`, `--fmax`, `-o`.
#[test]
fn peec_through_the_cli() {
    let dir = Dir::new("peec");
    let config = dir.0.join("c.toml");
    fs::write(&config, "[hf]\npeec_grid_mm = 1.0\n").expect("config");
    let config = config.to_string_lossy();
    let model = dir.0.join("m.cir");
    let model = model.to_string_lossy();
    let board = fixture("prima_two_port.kicad_pcb");
    let ports = "J1.1:J2.1,J3.1:J2.1";
    let args = [
        "layout", "peec", &board, "--config", &config, "--json", "--reduce", "8", "--ports", ports,
        "--fmax", "1e8", "-o", &model,
    ];
    let (code, out, err) = cli(&args);
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(v["results"]["reduced"]["order"], 8);
    assert_eq!(v["results"]["fmax_hz"], 1e8);
    let text = fs::read_to_string(dir.0.join("m.cir")).expect("model");
    assert!(
        text.contains(".subckt peec_m p_J1_1 p_J2_1 p_J3_1\n"),
        "{text}"
    );
    // Errors: order of the network size (exit 2), unknown port (exit 1), missing values and
    // options, an option of peec with another tool.
    let base = ["layout", "peec", &board, "--config", &config, "-o", &model];
    let with = |more: &[&str]| cli(&[&base[..], more].concat());
    let (code, out, err) = with(&["--reduce", "126", "--ports", ports]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert_eq!(
        err,
        "error E1140: --reduce 126 not below network size 126\n"
    );
    let (code, _, err) = with(&["--reduce", "8", "--ports", "XYZ"]);
    assert_eq!(
        (code, err.as_str()),
        (1, "error E1141: port 'XYZ' not found on board\n")
    );
    let (code, _, err) = with(&["--reduce", "8"]);
    let text =
        "error E0706: peec needs --reduce <order>, --ports <plus>:<minus>,... and -o <model.cir>\n";
    assert_eq!((code, err.as_str()), (2, text));
    let (code, _, err) = cli(&["layout", "peec", &board, "--reduce", "8", "-o"]);
    assert_eq!(code, 2);
    assert!(err.contains("option -o needs a value"), "{err}");
    let (code, _, err) = cli(&["layout", "dc", &board, "--ports", ports]);
    let text =
        "error E0706: --reduce, --ports, --fmax and -o are options of the tool peec, not 'dc'\n";
    assert_eq!((code, err.as_str()), (2, text));
}

/// LoHuWiKa#086: `kelvin --dc`.
#[test]
fn kelvin_dc_through_the_cli() {
    let dir = Dir::new("kelvin-dc");
    let config = dir.0.join("c.toml");
    let text = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 10\n\
                [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n\
                [[sense]]\nname = \"fb\"\ntap = \"R71.2\"\nref = \"C3.1\"\n";
    fs::write(&config, text).expect("config");
    let (board, config) = (fixture("divider.kicad_pcb"), config.to_string_lossy());
    let (code, out, err) = cli(&["layout", "kelvin", &board, "--config", &config, "--dc"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("\n  sense 'fb': 2"), "{out}");
    fs::write(&*config, "").expect("config");
    let (code, out, err) = cli(&["layout", "kelvin", &board, "--config", &config, "--dc"]);
    let want = "error E0742: kelvin --dc needs [[dc_source]] and [[dc_sink]] items in the config\n";
    assert_eq!((code, out.as_str(), err.as_str()), (1, "", want));
}

/// LoHuWiKa#033: `loops` with its own options.
#[test]
fn loops_through_the_cli() {
    let board = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../lohuwika-layout/tests/fixtures/buck_good.kicad_pcb"
    );
    let (code, out, err) = cli(&["layout", "loops", board, "--suggest", "--nets", " VIN, GND"]);
    let want = "C1 (10u): C1.1 VIN C1.2 GND\nQ1 (FET): Q1.D VIN\nQ2 (FET): Q2.S GND\n";
    assert_eq!((code, out.as_str()), (0, want), "{err}");
    let (code, out, err) = cli(&["layout", "loops", board, "--sim"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.contains("option --sim needs a value"), "{err}");
    let (code, _, err) = cli(&["layout", "loops", board, "--sim", "missing.csv"]);
    let start = "error E0712: cannot read simulation result 'missing.csv': ";
    assert!(code == 1 && err.starts_with(start), "{err}");
}

/// LoHuWiKa#101: `--reference` reaches the tool.
#[test]
fn reference_through_the_cli() {
    let dir = Dir::new("reference");
    let board = dir.0.join("b.kicad_pcb");
    fs::copy(fixture("converter.kicad_pcb"), &board).expect("copy");
    let board = board.to_string_lossy();
    let (code, out, err) = cli(&["layout", "decoupling", &board, "--reference"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let want = "warning: --reference needs [[ic]] entries with ref and part in the config\n";
    assert!(out.contains(want), "{out}");
    let (code, _, err) = cli(&["layout", "info", &board, "--reference"]);
    let want = "error E0706: --reference is an option of the tool decoupling, not 'info'\n";
    assert_eq!((code, err.as_str()), (2, want));
}

/// LoHuWiKa#034: `decoupling` with its own options.
#[test]
fn decoupling_through_the_cli() {
    let dir = Dir::new("decap");
    let board = dir.0.join("b.kicad_pcb");
    fs::copy(fixture("decap.kicad_pcb"), &board).expect("copy");
    let board = board.to_string_lossy();
    let tool = ["layout", "decoupling", &board, "--json"];
    let with = |more: &[&str]| cli(&[&tool[..], more].concat());
    let (code, first, err) = with(&["--assign", "C1:U1,C2:U1", "--save-config"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&first).expect("JSON");
    assert_eq!(v["results"]["caps"][1]["rating"], "good");
    assert_eq!(with(&[]), (0, first, String::new()));
    let want = "error E0721: bad --assign value 'C1-U1'; use CAP:IC\n";
    let bad = with(&["--assign", "C1-U1"]);
    assert_eq!(bad, (1, String::new(), want.to_owned()));
    let (code, _, err) = with(&["--assign"]);
    assert!(
        code == 2 && err.contains("option --assign needs a value"),
        "{err}"
    );
}

/// LoHuWiKa#110: `stray` with its option.
#[test]
fn stray_through_the_cli() {
    let dir = Dir::new("stray");
    let board = dir.0.join("b.kicad_pcb");
    fs::copy(fixture("buck_good.kicad_pcb"), &board).expect("copy");
    let board = board.to_string_lossy();
    let (code, out, err) = cli(&["layout", "stray", &board]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("\n  no_construction_data: L1\n"), "{out}");
    assert!(
        out.ends_with("\nstray: no victim nets configured\n"),
        "{out}"
    );
    let (code, out, err) = cli(&["layout", "stray", &board, "--victims", "VIN,NOPE"]);
    let want = "error E1380: net 'NOPE' not on the board\n";
    assert_eq!((code, out.as_str(), err.as_str()), (1, "", want));
    for list in [&["--victims"][..], &["--victims", ","]] {
        let (code, _, err) = cli(&[&["layout", "stray", &board], list].concat());
        let want = "option --victims needs a value";
        assert!(code == 2 && err.contains(want), "{err}");
    }
}

#[test]
fn field_freq_through_the_cli() {
    // LoHuWiKa#047 R1, R3: HF part of `field`; E0944 and E0943 with exit 1 and no view.
    let dir = Dir::new("field-freq");
    let config = dir.0.join("c.toml");
    let ports = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
                 [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";
    fs::write(&config, ports).expect("config");
    let config = config.to_string_lossy().into_owned();
    let board = fixture("layer_change.kicad_pcb");
    let html = dir.0.join("v.html");
    let html_s = html.to_string_lossy().into_owned();
    let args = [
        "layout", "field", &board, "--config", &config, "--json", "--freq", "1e7", "--view",
        &html_s,
    ];
    let (code, out, err) = cli(&args);
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&out).expect("JSON");
    let f = &v["results"]["hf"]["frequencies"][0];
    assert_eq!(f["freq_hz"], Value::from(1e7));
    assert_eq!(f["hotspots"][0]["kind"], "layer change");
    assert!(html.is_file());
    fs::remove_file(&html).expect("remove view");
    let mut empty = args;
    empty[7] = "";
    let (code, out, err) = cli(&empty);
    assert_eq!((code, out.as_str()), (1, ""));
    assert_eq!(err, "error E0944: no frequency given\n");
    assert!(!html.exists());
    let low = dir.0.join("low.toml");
    fs::write(&low, format!("[field]\nnearfield_mm = 0\n\n{ports}")).expect("config");
    let low = low.to_string_lossy().into_owned();
    let mut args = args;
    args[4] = &low;
    let (code, out, err) = cli(&args);
    assert_eq!((code, out.as_str()), (1, ""));
    assert_eq!(
        err,
        "error E0943: near-field height must be > 0 mm above the copper\n"
    );
    assert!(!html.exists());
}

/// LoHuWiKa#037: `thermal` with its options, and the CSV that stays when the board gets too hot.
#[test]
fn thermal_through_the_cli() {
    let dir = Dir::new("thermal");
    let board = dir.0.join("b.kicad_pcb");
    fs::copy(fixture("fin.kicad_pcb"), &board).expect("copy");
    let config = |power: f64| {
        let text =
            format!("[dc]\ngrid_mm = 1.0\n\n[[heat_source]]\nref = \"R1\"\npower_w = {power:?}\n");
        fs::write(dir.0.join("lohuwika-layout.toml"), text).expect("config");
    };
    config(1.0);
    let board = board.to_string_lossy();
    let path = |name: &str| dir.0.join(name).to_string_lossy().into_owned();
    let (csv, images, view) = (path("t.csv"), path("img"), path("v.html"));
    let run = ["layout", "thermal", &board, "--t-end", "2"];
    let more = ["--steady", "--json", "--csv", &csv, "--png-every", "1"];
    let more = [&run[..], &more, &["--png-dir", &images, "--view", &view]].concat();
    let (code, out, err) = cli(&more);
    assert_eq!((code, err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(v["results"]["steps"], 20);
    assert_eq!(v["results"]["images"][2]["name"], "thermal_0002.png");
    assert!(dir.0.join("img/thermal_0002.png").exists());
    assert!(fs::read_to_string(&view)
        .expect("view")
        .contains("id=\"time\""));
    let text = fs::read_to_string(&csv).expect("csv");
    // Header, t = 0, 20 steps, steady state.
    assert_eq!(text.lines().count(), 23);
    assert!(text.lines().last().is_some_and(|l| l.starts_with("inf,")));

    config(1000.0);
    let (code, out, err) = cli(&[&run[..], &["--csv", &csv]].concat());
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.starts_with("error E0911: temperature ") && err.ends_with(" mm; model not valid\n")
    );
    let text = fs::read_to_string(&csv).expect("csv");
    let lengths: Vec<usize> = text.lines().map(|l| l.split(',').count()).collect();
    assert!(text.ends_with('\n') && lengths.len() > 1);
    assert!(lengths.iter().all(|n| *n == lengths[0]));

    let (code, _, err) = cli(&["layout", "thermal", &board]);
    let want = "error E0706: thermal needs --t-end <s> or --steady\n";
    assert_eq!((code, err.as_str()), (2, want));
    let (code, _, err) = cli(&["layout", "thermal", &board, "--t-end", "soon"]);
    assert!(
        code == 2 && err.contains("--t-end: cannot read value 'soon'"),
        "{err}"
    );
    let (code, _, err) = cli(&["layout", "dc", &board, "--steady"]);
    let want = "error E0706: --t-end, --steady, --csv and --png-every are options of the tool thermal, not 'dc'\n";
    assert_eq!((code, err.as_str()), (2, want));
}

/// `sym.toml` of `examples/fuse-cascade` for 10 ms, in `dir`.
fn short_scenario(dir: &Dir) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let from = root.join("examples/fuse-cascade");
    for name in ["sym.kicad_pcb", "lohuwika-layout.toml"] {
        fs::copy(from.join(name), dir.0.join(name)).expect(name);
    }
    let library = root.join("library").to_string_lossy().replace('\\', "/");
    let text = fs::read_to_string(from.join("sym.toml")).expect("sym.toml");
    let text = text.replace("t_end = 600.0", "t_end = 0.01");
    let text = text.replace("../../library", &library);
    let path = dir.0.join("sym.toml");
    fs::write(&path, text).expect("scenario");
    path.to_string_lossy().into_owned()
}

#[test]
fn scenario_writes_its_report() {
    let dir = Dir::new("scenario");
    let file = short_scenario(&dir);
    let (code, out, err) = cli(&["layout", "scenario", &file]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.starts_with("scenario sym: passed\n"), "{out}");
    assert!(out.contains("5 assumed (r_cold, r_th, c_th, t_melt, tempco)"));
    assert!(dir.0.join("sym-report/report.md").is_file());
    let other = dir.0.join("other");
    let to = other.to_string_lossy();
    let (code, _, _) = cli(&["layout", "scenario", "--out", &to, &file]);
    assert_eq!(code, 0);
    let read = |folder: &Path| fs::read(folder.join("log.csv")).expect("log.csv");
    assert_eq!(read(&other), read(&dir.0.join("sym-report")));
}

#[test]
fn scenario_errors() {
    let hint = "Run 'lohuwika --help' for usage.\n";
    for (args, msg) in [
        (
            vec!["layout", "scenario"],
            "layout scenario needs a scenario file: lohuwika layout scenario <file.toml>",
        ),
        (
            vec!["layout", "scenario", "a.toml", "--out"],
            "option --out needs a value",
        ),
        (
            vec!["layout", "scenario", "a.toml", "--steady"],
            "unknown option '--steady'",
        ),
        (
            vec!["layout", "scenario", "a.toml", "b.toml"],
            "unexpected argument 'b.toml'",
        ),
    ] {
        let (code, out, err) = cli(&args);
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
        assert_eq!(err, format!("lohuwika: error: {msg}\n{hint}"), "{args:?}");
    }
    let dir = Dir::new("scenario-missing");
    let file = dir.0.join("missing.toml").to_string_lossy().into_owned();
    let (code, out, err) = cli(&["layout", "scenario", &file]);
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    assert!(
        err.contains("E0705") && err.contains("missing.toml"),
        "{err}"
    );
    assert!(!dir.0.join("missing-report").exists());
}
