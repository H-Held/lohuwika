// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika mech modal` on the command line (LoHuWiKa#103): JSON against the schema and one
//! image per mode (C9), `--modes` (C10), errors E1330, E1332, E1333 (C6, C11, C14), notices
//! (C8, C12). The numerics are tested in `crates/lohuwika-layout/tests/mech.rs`.

mod support;

use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use support::cli;

const SCHEMA: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/api/mech.schema.json"
);

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let p =
            std::env::temp_dir().join(format!("lohuwika-cli-mech-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("scratch directory");
        Self(p)
    }

    fn file(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    fn write(&self, name: &str, text: &str) -> String {
        fs::write(self.0.join(name), text).expect("write");
        self.file(name)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 100 x 80 mm board; `open` leaves out the left edge; `extra` items are added.
fn board(open: bool, extra: &str) -> String {
    let left = if open {
        ""
    } else {
        "\t(gr_line (start 0 80) (end 0 0) (layer \"Edge.Cuts\"))\n"
    };
    format!(
        "(kicad_pcb\n\t(version 20260206)\n\t(generator \"pcbnew\")\n\t(general (thickness 1.6))\n\
         \t(layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user) (31 \"F.CrtYd\" user))\n\
         \t(gr_line (start 0 0) (end 100 0) (layer \"Edge.Cuts\"))\n\
         \t(gr_line (start 100 0) (end 100 80) (layer \"Edge.Cuts\"))\n\
         \t(gr_line (start 100 80) (end 0 80) (layer \"Edge.Cuts\"))\n{left}{extra})\n"
    )
}

fn hole(r: &str, x: f64, y: f64) -> String {
    format!(
        "\t(footprint \"MountingHole:MountingHole_3.2mm_M3\" (layer \"F.Cu\") (at {x} {y})\n\
         \t\t(property \"Reference\" \"{r}\" (at 0 0 0) (layer \"F.SilkS\"))\n\
         \t\t(pad \"\" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers \"*.Cu\" \"*.Mask\")))\n"
    )
}

fn part(r: &str, x: f64, y: f64) -> String {
    format!(
        "\t(footprint \"Package_SO:SOIC-8\" (layer \"F.Cu\") (at {x} {y})\n\
         \t\t(property \"Reference\" \"{r}\" (at 0 0 0) (layer \"F.SilkS\"))\n\
         \t\t(fp_rect (start -3 -3) (end 3 3) (layer \"F.CrtYd\"))\n\
         \t\t(pad \"1\" smd rect (at -2 0) (size 1 1) (layers \"F.Cu\")))\n"
    )
}

fn four_holes() -> String {
    [
        hole("H1", 5.0, 5.0),
        hole("H2", 95.0, 5.0),
        hole("H3", 95.0, 75.0),
        hole("H4", 5.0, 75.0),
    ]
    .concat()
}

/// Errors of `v` against `mech.schema.json` (subset checker in `support`, LoHuWiKa#133).
fn validate(v: &Value) -> Vec<String> {
    let schema: Value =
        serde_json::from_str(&fs::read_to_string(SCHEMA).expect("schema")).expect("schema JSON");
    support::validate_schema(&schema, v)
}

#[test]
fn c9_json_matches_the_schema_and_one_png_per_mode() {
    let d = Dir::new("c9");
    let b = d.write("b.kicad_pcb", &board(false, &four_holes()));
    let (json, png) = (d.file("m.json"), d.file("p"));
    let r = cli(&[
        "mech",
        "modal",
        &b,
        "--modes",
        "4",
        "--json",
        &json,
        "--png-dir",
        &png,
    ]);
    assert_eq!(r.code, 0, "{}", r.err);
    let v: Value = serde_json::from_str(&fs::read_to_string(&json).expect("json")).expect("JSON");
    assert_eq!(validate(&v), Vec::<String>::new());
    let modes = v["modes"].as_array().expect("modes");
    assert_eq!(modes.len(), 4);
    for (k, m) in modes.iter().enumerate() {
        let name = format!("mode_{:02}.png", k + 1);
        assert_eq!(m["png"], Value::String(name.clone()));
        let bytes = fs::read(PathBuf::from(&png).join(&name)).expect("png");
        assert_eq!(&bytes[1..4], b"PNG");
    }
    let n = fs::read_dir(&png).expect("dir").count();
    assert_eq!(n, 4, "exactly one image per mode");
    assert!(r.out.starts_with("mech modal: b.kicad_pcb\n"), "{}", r.out);
    assert_eq!(v["supports"].as_array().map(Vec::len), Some(4));
}

#[test]
fn c9_schema_check_finds_a_broken_document() {
    let d = Dir::new("c9n");
    let b = d.write("b.kicad_pcb", &board(false, &four_holes()));
    let json = d.file("m.json");
    assert_eq!(
        cli(&["mech", "modal", &b, "--modes", "1", "--json", &json]).code,
        0
    );
    let mut v: Value =
        serde_json::from_str(&fs::read_to_string(&json).expect("json")).expect("JSON");
    v["modes"][0]["kind"] = Value::String("sideways".to_owned());
    v.as_object_mut().expect("object").remove("total_mass_g");
    let errs = validate(&v);
    assert!(
        errs.iter()
            .any(|e| e.contains("required 'total_mass_g' missing")),
        "{errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.starts_with("$.modes[0].kind: ")),
        "{errs:?}"
    );
}

#[test]
fn c10_modes_zero_is_e1331_exit_2() {
    let d = Dir::new("c10");
    let b = d.write("b.kicad_pcb", &board(false, ""));
    for bad in ["0", "101", "-3", "six"] {
        let r = cli(&["mech", "modal", &b, "--modes", bad]);
        assert_eq!(r.code, 2, "{bad}");
        assert_eq!(r.err, "error E1331: --modes must be 1..100\n", "{bad}");
        assert_eq!(r.out, "");
    }
}

#[test]
fn c11_open_outline_is_e1330_exit_1() {
    let d = Dir::new("c11");
    let b = d.write("b.kicad_pcb", &board(true, ""));
    let r = cli(&["mech", "modal", &b]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "error E1330: board outline is not closed at (0.0000, 0.0000) mm\n"
    );
}

#[test]
fn c6_hole_named_in_config_but_not_on_board_is_e1332() {
    let d = Dir::new("c6");
    let b = d.write("b.kicad_pcb", &board(false, &four_holes()));
    let c = d.write("c.toml", "[[hole]]\nref = \"H9\"\nsupport = \"fixed\"\n");
    let r = cli(&["mech", "modal", &b, "--config", &c]);
    assert_eq!(r.code, 1);
    assert_eq!(r.err, "error E1332: mounting hole 'H9' not found\n");
}

#[test]
fn c8_c12_notices_on_standard_error() {
    let d = Dir::new("c8");
    let b = d.write("b.kicad_pcb", &board(false, &part("U3", 50.0, 40.0)));
    let r = cli(&["mech", "modal", &b, "--modes", "7"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.lines().any(|l| l == "no mass for: U3"), "{}", r.err);
    assert!(
        r.err
            .lines()
            .any(|l| l == "notice: no supports; free-free modes (first 6 are rigid body)"),
        "{}",
        r.err
    );
}

#[test]
fn c14_image_that_cannot_be_written_is_e1333_and_no_json() {
    let d = Dir::new("c14");
    let b = d.write("b.kicad_pcb", &board(false, &four_holes()));
    let (json, png) = (d.file("m.json"), d.file("p"));
    // A directory where the first image should go: the write fails on every system and
    // also for root, unlike a read-only folder.
    fs::create_dir_all(PathBuf::from(&png).join("mode_01.png")).expect("blocker");
    let r = cli(&["mech", "modal", &b, "--json", &json, "--png-dir", &png]);
    assert_eq!(r.code, 1);
    let want = format!(
        "error E1333: cannot write '{}': ",
        PathBuf::from(&png).join("mode_01.png").display()
    );
    assert!(r.err.starts_with(&want), "{}", r.err);
    assert_eq!(r.err.lines().count(), 1, "{}", r.err);
    assert!(
        !PathBuf::from(&json).exists(),
        "no JSON after a failed image"
    );
}

#[cfg(unix)]
#[test]
fn c14_read_only_folder_is_e1333() {
    use std::os::unix::fs::PermissionsExt;
    let d = Dir::new("c14ro");
    let b = d.write("b.kicad_pcb", &board(false, &four_holes()));
    let (json, png) = (d.file("m.json"), d.file("ro"));
    fs::create_dir_all(&png).expect("dir");
    fs::set_permissions(&png, fs::Permissions::from_mode(0o555)).expect("read-only");
    // Needs a user without root rights (root may write into read-only folders); the test
    // above checks E1333 on every system. LoHuWiKa#121 (TC-121-1): probe first and skip
    // when the folder stays writable, e.g. `cargo test` as root in Docker.
    let probe = PathBuf::from(&png).join("probe");
    if fs::write(&probe, "x").is_ok() {
        let _ = fs::remove_file(&probe);
        fs::set_permissions(&png, fs::Permissions::from_mode(0o755)).expect("writable again");
        println!("skipped: folder writable (root?)");
        return;
    }
    let r = cli(&["mech", "modal", &b, "--json", &json, "--png-dir", &png]);
    fs::set_permissions(&png, fs::Permissions::from_mode(0o755)).expect("writable again");
    assert_eq!(r.code, 1);
    assert!(
        r.err.starts_with("error E1333: cannot write '"),
        "{}",
        r.err
    );
    assert!(!PathBuf::from(&json).exists());
}

#[test]
fn unknown_mech_tool_and_option_are_usage_errors() {
    let r = cli(&["mech", "bend", "b.kicad_pcb"]);
    assert_eq!(r.code, 2);
    assert!(r
        .err
        .starts_with("lohuwika: error: unknown mech tool 'bend' (tools: modal)\n"));
    let r = cli(&["mech", "modal", "b.kicad_pcb", "--fast"]);
    assert_eq!(r.code, 2);
    assert!(r
        .err
        .starts_with("lohuwika: error: unknown option '--fast'\n"));
}

#[test]
fn help_names_mech() {
    let r = cli(&["--help"]);
    assert!(r
        .out
        .contains("lohuwika mech modal <board.kicad_pcb> [options]"));
    assert!(r
        .out
        .contains("--modes <n>           number of modes, 1..100 (default 6)"));
}

/// Folder with a board, a config and an empty folder `q`.
fn with_config(name: &str) -> (Dir, String) {
    let d = Dir::new(name);
    let b = d.write("b.kicad_pcb", &board(false, &four_holes()));
    fs::create_dir_all(d.0.join("q")).expect("folder");
    (d, b)
}

const CONFIG: &str = "[mech]\nelement_mm = 10.0\n";

/// `mech modal <args>` is refused with exactly `text`; `<dir>` stands for the folder.
fn refused(d: &Dir, args: &[&str], text: &str) {
    let mut call = vec!["mech", "modal"];
    call.extend(args);
    let r = cli(&call);
    let dir = d.0.to_string_lossy().replace('\\', "/");
    let err = r.err.replace('\\', "/").replace(&dir, "<dir>");
    let want = format!("lohuwika: error: {text}\nRun 'lohuwika --help' for usage.\n");
    assert_eq!((r.code, r.out.as_str(), err), (2, "", want), "{args:?}");
}

/// LoHuWiKa#320 C1: no image replaces an input, with every spelling of its path.
#[test]
fn an_image_never_replaces_the_config_or_the_board() {
    let (d, b) = with_config("320-config");
    let config = d.write("q/mode_01.png", CONFIG);
    let q = d.file("q");
    let run = |dir: &str, shown: &str| {
        let args = [&b, "--modes", "1", "--config", &config, "--png-dir", dir];
        let text = format!("--png-dir: '<dir>/{shown}/mode_01.png' is the config file");
        refused(&d, &args, &text);
        assert_eq!(fs::read_to_string(&config).expect("config"), CONFIG);
        assert_eq!(fs::read_dir(&q).expect("folder").count(), 1);
    };
    run(&q, "q");
    run(&d.file("q/../q"), "q/../q");
    // `new` would be made first.
    run(&d.file("new/../q"), "new/../q");
    assert!(!d.0.join("new").exists());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("q", d.0.join("link")).expect("link");
        run(&d.file("link"), "link");
    }
    // Not the first image, and the board.
    let two = d.write("q/mode_02.png", &board(false, &four_holes()));
    let args = [&two, "--modes", "2", "--png-dir", &q];
    let text = "--png-dir: '<dir>/q/mode_02.png' is the board";
    refused(&d, &args, text);
    assert_eq!(fs::read_to_string(&config).expect("config"), CONFIG);
    // One mode makes no second image.
    fs::remove_file(&config).expect("remove");
    let r = cli(&["mech", "modal", &two, "--modes", "1", "--png-dir", &q]);
    assert_eq!(r.code, 0, "{}", r.err);
    let kept = fs::read_to_string(&two).expect("board");
    assert_eq!(kept, board(false, &four_holes()));
}

/// LoHuWiKa#320 C1: also when the folder of both is not there yet.
#[test]
fn an_image_and_the_json_are_two_files() {
    let (d, b) = with_config("320-json");
    for (dir, there) in [("q", true), ("p", false), ("p/deep", false)] {
        let (json, png) = (d.file(&format!("{dir}/mode_01.png")), d.file(dir));
        let args = [&b, "--modes", "1", "--json", &json, "--png-dir", &png];
        let text = format!("--json and --png-dir write the same file '<dir>/{dir}/mode_01.png'");
        refused(&d, &args, &text);
        assert_eq!(d.0.join(dir).exists(), there, "{dir}");
        assert!(!d.0.join(dir).join("mode_01.png").exists(), "{dir}");
    }
    // C2: another name in the same new folder, twice.
    let (json, png) = (d.file("p/m.json"), d.file("p"));
    for _ in 0..2 {
        let args = ["--modes", "1", "--json", &json, "--png-dir", &png];
        let mut call = vec!["mech", "modal", &b];
        call.extend(args);
        let r = cli(&call);
        assert_eq!(r.code, 0, "{}", r.err);
        let v: Value =
            serde_json::from_str(&fs::read_to_string(&json).expect("json")).expect("JSON");
        assert_eq!(v["modes"][0]["png"], "mode_01.png");
        let image = fs::read(d.0.join("p/mode_01.png")).expect("png");
        assert!(image.starts_with(b"\x89PNG"));
    }
}
