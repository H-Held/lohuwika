// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika route` on the command line (LoHuWiKa#107): options, exit codes, error texts.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lohuwika-route/tests/fixtures"
);

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let p =
            std::env::temp_dir().join(format!("lohuwika-cli-route-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("scratch directory");
        Self(p)
    }

    fn copy(&self, name: &str) -> String {
        let to = self.0.join(name);
        fs::copy(Path::new(FIXTURES).join(name), &to).expect("copy");
        to.to_string_lossy().into_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Run `lohuwika` (the binary) and return exit code and standard error.
fn lohuwika(args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .args(args)
        .output()
        .expect("run lohuwika");
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn route_writes_the_routed_board_and_exits_0() {
    let d = Dir::new("ok");
    let board = d.copy("wall.kicad_pcb");
    let (code, err) = lohuwika(&["route", &board, "--threads", "2", "--max-passes", "5"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        err.starts_with("route: pass 1: 0 conflicts, 0 nets open\n"),
        "{err}"
    );
    assert!(d.0.join("wall-routed.kicad_pcb").is_file());
}

#[test]
fn post_steps_run_without_routing() {
    let d = Dir::new("post");
    let board = d.copy("post.kicad_pcb");
    let (code, err) = lohuwika(&[
        "route",
        &board,
        "--zone-vias",
        "--shield",
        "SIG1,SIG2",
        "--stitch",
        "GND",
    ]);
    assert_eq!(code, 0, "{err}");
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 3, "{err}");
    assert_eq!(lines[0], "route: zone-vias: 5 vias added");
    assert_eq!(lines[1], "route: shield SIG1,SIG2: 5 vias added");
    assert!(lines[2].starts_with("route: stitch GND: "), "{err}");
    assert!(!err.contains("route: pass"), "no routing: {err}");
    assert!(d.0.join("post-routed.kicad_pcb").is_file());
    let board = d.copy("pullback.kicad_pcb");
    let (code, err) = lohuwika(&["route", &board, "--via-pullback"]);
    assert_eq!(
        (code, err.as_str()),
        (0, "route: via-pullback: 2 vias moved\n")
    );
}

#[test]
fn stitch_on_a_net_without_zone_exits_2() {
    let d = Dir::new("post-e1365");
    let board = d.copy("post.kicad_pcb");
    let (code, err) = lohuwika(&["route", &board, "--stitch", "SIG1"]);
    assert_eq!(code, 2);
    assert_eq!(err, "error E1365: net 'SIG1' has no zone\n");
    assert!(!d.0.join("post-routed.kicad_pcb").exists());
}

#[test]
fn unrouted_net_exits_3() {
    let d = Dir::new("unrouted");
    let board = d.copy("wall.kicad_pcb");
    fs::write(
        d.0.join("cfg.toml"),
        "[route.layers]\n\"In1.Cu\" = \"blocked\"\n\"In2.Cu\" = \"blocked\"\n",
    )
    .expect("cfg");
    let cfg = d.0.join("cfg.toml").to_string_lossy().into_owned();
    let (code, err) = lohuwika(&["route", &board, "--config", &cfg]);
    assert_eq!(code, 3);
    assert!(err.ends_with("route: 1 nets unrouted: X\n"), "{err}");
}

#[test]
fn grid_errors() {
    let d = Dir::new("grid");
    let board = d.copy("wall.kicad_pcb");
    for g in ["0", "1.5", "abc", "-1"] {
        let (code, err) = lohuwika(&["route", &board, "--grid", g]);
        assert_eq!(code, 2, "{g}");
        assert_eq!(err, "error E1361: --grid must be > 0 and ≤ 1 mm\n", "{g}");
    }
}

#[test]
fn missing_board_and_same_out() {
    let d = Dir::new("errors");
    let missing = d.0.join("none.kicad_pcb").to_string_lossy().into_owned();
    let (code, err) = lohuwika(&["route", &missing]);
    assert_eq!(code, 1);
    assert!(
        err.starts_with(&format!("error E1360: cannot read board '{missing}': ")),
        "{err}"
    );
    let board = d.copy("wall.kicad_pcb");
    let before = fs::read(&board).expect("read");
    let (code, err) = lohuwika(&["route", &board, "--out", &board]);
    assert_eq!(code, 2);
    assert_eq!(err, "error E1363: --out must differ from the input board\n");
    assert_eq!(fs::read(&board).expect("read"), before);
}

/// LoHuWiKa#139: 65 copper layers is E1360, exit 1, nothing written (was exit 3, unrouted nets).
#[test]
fn too_many_copper_layers_is_e1360() {
    let d = Dir::new("139");
    let text = fs::read_to_string(Path::new(FIXTURES).join("small.kicad_pcb")).expect("fixture");
    let front = "\t\t(0 \"F.Cu\" signal)\n";
    let rows: String = (1..64)
        .map(|k| format!("\t\t({} \"In{k}.Cu\" signal)\n", 100 + k))
        .collect();
    let board = d.0.join("l65.kicad_pcb");
    fs::write(&board, text.replacen(front, &format!("{front}{rows}"), 1)).expect("write");
    let board = board.to_string_lossy().into_owned();
    let (code, err) = lohuwika(&["route", &board, "--threads", "1"]);
    assert_eq!(code, 1);
    assert_eq!(
        err,
        format!("error E1360: cannot read board '{board}': 65 copper layers; at most 63 are supported\n")
    );
    assert_eq!(
        fs::read_dir(&d.0).expect("dir").count(),
        1,
        "only the input"
    );
}

#[test]
fn usage_errors() {
    for (args, msg) in [
        (
            vec!["route"],
            "route needs a board file: lohuwika route <board.kicad_pcb>",
        ),
        (
            vec!["route", "a.kicad_pcb", "--threads", "0"],
            "--threads must be a whole number > 0, got '0'",
        ),
        (
            vec!["route", "a.kicad_pcb", "--max-passes"],
            "option --max-passes needs a value",
        ),
        (
            vec!["route", "a.kicad_pcb", "--progress=xml"],
            "--progress must be 'text' or 'json', got 'xml'",
        ),
        (
            vec!["route", "a.kicad_pcb", "--resume=yes"],
            "option --resume takes no value",
        ),
        (
            vec!["route", "a.kicad_pcb", "--fast"],
            "unknown option '--fast'",
        ),
        (
            vec!["route", "a.kicad_pcb", "--shield", "SIG1"],
            "--shield needs two different nets <victim>,<aggressor>, got 'SIG1'",
        ),
        (
            vec!["route", "a.kicad_pcb", "--shield", "SIG1,SIG1"],
            "--shield needs two different nets <victim>,<aggressor>, got 'SIG1,SIG1'",
        ),
        (
            vec!["route", "a.kicad_pcb", "--stitch"],
            "option --stitch needs a value",
        ),
        (
            vec!["route", "a.kicad_pcb", "--zone-vias=1"],
            "option --zone-vias takes no value",
        ),
        (
            vec!["route", "a.kicad_pcb", "--via-pullback=yes"],
            "option --via-pullback takes no value",
        ),
        (
            vec!["route", "a.kicad_pcb", "b.kicad_pcb"],
            "unexpected argument 'b.kicad_pcb'",
        ),
    ] {
        let (code, err) = lohuwika(&args);
        assert_eq!(code, 2, "{args:?}");
        assert_eq!(
            err,
            format!("lohuwika: error: {msg}\nRun 'lohuwika --help' for usage.\n"),
            "{args:?}"
        );
    }
}

#[test]
fn help_lists_route() {
    let o = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .arg("--help")
        .output()
        .expect("run");
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(text.contains("lohuwika route <board.kicad_pcb> [options]"));
    assert!(text.contains("--resume"));
}

/// Fast class: under 2 s each (release, median of 3, LoHuWiKa#107 SUMMARY.md).
#[cfg(unix)]
mod signals {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    #[test]
    fn ctrl_c_saves_the_state_and_resume_finishes() {
        let d = Dir::new("ctrlc");
        let board = d.copy("dense.kicad_pcb");
        let mut child = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
            .args(["route", &board, "--threads", "1"])
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn");
        let stderr = child.stderr.take().expect("stderr");
        let mut lines = BufReader::new(stderr).lines();
        let first = lines.next().expect("a line").expect("text");
        assert!(first.starts_with("route: pass 1: "), "{first}");
        let st = Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .expect("kill");
        assert!(st.success());
        let rest: Vec<String> = lines.map_while(Result::ok).collect();
        let code = child.wait().expect("wait").code();
        assert_eq!(code, Some(130), "{rest:?}");
        let last = rest.last().cloned().unwrap_or_default();
        assert!(
            last.starts_with("route: interrupted after pass ")
                && last.ends_with("continue with --resume"),
            "{last}"
        );
        assert!(d.0.join("dense-routed.kicad_pcb.route-state").is_file());
        assert!(!d.0.join("dense-routed.kicad_pcb").exists());
        let (code, err) = lohuwika(&["route", &board, "--resume"]);
        assert_eq!(code, 0, "{err}");
        assert!(d.0.join("dense-routed.kicad_pcb").is_file());
    }
}

/// LoHuWiKa#355: a via in the middle of a pad of 12 mm finds no place within 3 mm. It stays as it
/// was, the other one moves, and the exit code tells it.
#[test]
fn a_via_without_a_free_place_stays() {
    let d = Dir::new("pullback-stays");
    let board = d.copy("pullback.kicad_pcb");
    let text = fs::read_to_string(&board).expect("board");
    let pad = "(size 1.5 1.5)";
    assert_eq!(text.matches(pad).count(), 1);
    fs::write(&board, text.replace(pad, "(size 12 12)")).expect("write");
    let (code, err) = lohuwika(&["route", &board, "--via-pullback"]);
    let want = "route: via-pullback: 1 vias moved\n\
                route: via-pullback: no free place for 1 vias: (10, 10)\n";
    assert_eq!((code, err.as_str()), (3, want));
    let vias = |file: &str| {
        let text = fs::read_to_string(d.0.join(file)).expect("board");
        let words: Vec<&str> = text.split_whitespace().collect();
        let all = words.join(" ");
        let at = "(via (at 10 10) (size 0.6) (drill 0.3)";
        (all.matches("(via (at").count(), all.contains(at))
    };
    assert_eq!(vias("pullback.kicad_pcb"), (4, true));
    assert_eq!(vias("pullback-routed.kicad_pcb"), (4, true));
}
