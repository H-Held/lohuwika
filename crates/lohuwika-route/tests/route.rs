// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#107 eval checks without KiCad. The DRC here is the router's own geometric check
//! (`check::check_board`); `kicad_drc.rs` runs `kicad-cli` on the same boards.

mod common;

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use common::{fixture, own_drc, route, route_text, segments, Dir, PLANES};
use lohuwika_layout::sha256;
use lohuwika_route::{run_with, Options, EXIT_INTERRUPTED, EXIT_OK, EXIT_UNROUTED};

#[test]
fn c1_c6_small_board_routes_completely_and_input_stays() {
    let d = Dir::new("c1");
    let board = d.copy("small.kicad_pcb");
    let before = sha256::hex(&fs::read(&board).expect("read"));
    let (r, text) = route_text(&Options::new(&board));
    let r = r.expect("route");
    assert_eq!(r.exit, EXIT_OK, "{text}");
    assert!(r.unrouted.is_empty());
    let out = d.path().join("small-routed.kicad_pcb");
    assert_eq!(r.out, out);
    assert!(out.is_file());
    assert_eq!(sha256::hex(&fs::read(&board).expect("read")), before);
    assert!(text.contains("route: pass 1: "), "{text}");
    assert_eq!(own_drc(&out, None), Ok(()));
    // The project file goes along, so KiCad checks the result with the same classes.
    assert!(d.path().join("small-routed.kicad_pro").is_file());
}

/// LoHuWiKa#125: 0.15 mm track at grid 0.1 mm past a keepout corner 0.074 mm from the straight
/// line. The old margin let a diagonal step pass the corner 1 um too close; the safety check
/// then dropped X (`clearance check failed`).
#[test]
fn keepout_corner_next_to_a_thin_track_routes_without_violation() {
    let d = Dir::new("125-corner");
    let board = d.copy("corner.kicad_pcb");
    let (r, text) = route_text(&Options::new(&board));
    let r = r.expect("route");
    assert_eq!((r.exit, r.unrouted.len()), (EXIT_OK, 0), "{text}");
    let out = d.path().join("corner-routed.kicad_pcb");
    assert_eq!(own_drc(&out, None), Ok(()));
    assert!(segments(&out).iter().all(|s| (s.1 - 0.15).abs() < 1e-9));
}

#[test]
fn c1_negative_own_drc_finds_an_unrouted_board() {
    // The unrouted fixture has open nets: the check must not pass it.
    let e = own_drc(&fixture("small.kicad_pcb"), None).expect_err("open nets");
    assert!(e.contains("unconnected: [\""), "{e}");
}

#[test]
fn c15_impossible_clearance_rule_fails_the_own_drc() {
    let d = Dir::new("c15");
    let board = d.copy("small.kicad_pcb");
    let r = route(&Options::new(&board)).expect("route");
    assert_eq!(own_drc(&r.out, None), Ok(()));
    fs::write(
        r.out.with_extension("kicad_dru"),
        "(version 1)\n(rule \"far\" (constraint clearance (min 2mm)))\n",
    )
    .expect("rules");
    let e = own_drc(&r.out, None).expect_err("2 mm clearance cannot hold");
    assert!(e.contains("mm to copper of another net (need 2)"), "{e}");
}

#[test]
fn c3_power_class_tracks_are_half_a_millimetre() {
    let d = Dir::new("c3");
    let board = d.copy("small.kicad_pcb");
    let r = route(&Options::new(&board)).expect("route");
    assert_eq!(r.exit, EXIT_OK);
    let segs = segments(&r.out);
    let power: Vec<_> = segs
        .iter()
        .filter(|s| s.2 == "VCC" || s.2 == "GND")
        .collect();
    assert!(!power.is_empty());
    assert!(power.iter().all(|s| s.1 == 0.5), "{power:?}");
    assert!(segs
        .iter()
        .filter(|s| s.2 != "VCC" && s.2 != "GND")
        .all(|s| s.1 == 0.2));
}

#[test]
fn c3_negative_without_project_file_all_tracks_use_the_default() {
    let d = Dir::new("c3n");
    let board = d.path().join("small.kicad_pcb");
    fs::copy(fixture("small.kicad_pcb"), &board).expect("copy");
    let r = route(&Options::new(&board)).expect("route");
    let segs = segments(&r.out);
    assert!(segs.iter().all(|s| s.1 == 0.2), "{segs:?}");
}

#[test]
fn c4_keepout_around_a_pad_leaves_one_net_unrouted() {
    let d = Dir::new("c4");
    let board = d.copy("small_keepout.kicad_pcb");
    let (r, text) = route_text(&Options::new(&board));
    let r = r.expect("route");
    assert_eq!(r.exit, EXIT_UNROUTED);
    assert!(text.ends_with("route: 1 nets unrouted: OUT\n"), "{text}");
    assert_eq!(r.unrouted.len(), 1);
    assert_eq!(r.unrouted[0].reason, "no path to R3.1");
    // The other nets are routed and clean.
    let nets: std::collections::BTreeSet<String> =
        segments(&r.out).into_iter().map(|s| s.2).collect();
    for n in ["VCC", "GND", "IN", "N1", "OUT2", "EN", "FB"] {
        assert!(nets.contains(n), "{n} missing");
    }
    assert!(!nets.contains("OUT"));
    let (v, u) = lohuwika_route::check::check_board(&r.out, None).expect("check");
    assert_eq!(v, vec![]);
    assert_eq!(u, vec!["OUT".to_owned()]);
}

#[test]
fn c13_blocked_inner_layer_leaves_the_wall_net_unrouted() {
    let d = Dir::new("c13");
    let board = d.copy("wall.kicad_pcb");
    // Positive control: with In1.Cu and In2.Cu free, X goes under the wall.
    let r = route(&Options::new(&board)).expect("route");
    assert_eq!(r.exit, EXIT_OK);
    assert!(segments(&r.out).iter().any(|s| s.0.starts_with("In")));
    assert_eq!(own_drc(&r.out, None), Ok(()));
    d.write("lohuwika-layout.toml", PLANES);
    let (r, text) = route_text(&Options::new(&board));
    let r = r.expect("route");
    assert_eq!(r.exit, EXIT_UNROUTED);
    assert!(text.ends_with("route: 1 nets unrouted: X\n"), "{text}");
    assert!(segments(&r.out).iter().all(|s| !s.0.starts_with("In")));
}

#[test]
fn c11_grid_limits() {
    let d = Dir::new("c11");
    let board = d.copy("small.kicad_pcb");
    for g in [0.0, -0.1, 1.0001, f64::NAN] {
        let mut o = Options::new(&board);
        o.grid = g;
        let e = route(&o).expect_err("bad grid");
        assert_eq!(e.exit, 2);
        assert_eq!(e.to_string(), "error E1361: --grid must be > 0 and ≤ 1 mm");
    }
    assert!(!d.path().join("small-routed.kicad_pcb").exists());
}

/// LoHuWiKa#126: a very fine grid is E1369 at once (`1e-300` overflowed the cell count and hung).
#[test]
fn extreme_grid_is_too_many_cells_at_once() {
    let d = Dir::new("126-grid");
    let board = d.copy("small.kicad_pcb");
    let start = std::time::Instant::now();
    let mut o = Options::new(&board);
    o.grid = 1e-300;
    let e = route(&o).expect_err("1e-300");
    assert_eq!(e.exit, 1);
    assert_eq!(
        e.to_string(),
        "error E1369: grid has more than 340282366920938463463374607431768211455 cells; raise --grid"
    );
    o.grid = 1e-12;
    let e = route(&o).expect_err("1e-12");
    assert_eq!(e.exit, 1);
    let text = e.to_string();
    assert!(
        text.starts_with("error E1369: grid has ") && text.ends_with(" cells; raise --grid"),
        "{text}"
    );
    let n: u128 = text["error E1369: grid has ".len()..text.len() - " cells; raise --grid".len()]
        .parse()
        .expect("exact cell count");
    // 40 x 30 mm board at 1e-12 mm, 2 routing layers: about 2.4e27 cells.
    assert!(
        n > 2_000_000_000_000_000_000_000_000_000 && n < 3_000_000_000_000_000_000_000_000_000,
        "{n}"
    );
    assert!(
        start.elapsed() < std::time::Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
    assert!(!d.path().join("small-routed.kicad_pcb").exists());
}

/// LoHuWiKa#126: a blind via on layers that are no copper layers is E1360 (was a panic).
#[test]
fn via_without_copper_layers_is_a_board_error() {
    let d = Dir::new("126-via");
    let text = std::fs::read_to_string(common::fixture("small.kicad_pcb")).expect("fixture");
    let end = text.rfind(')').expect("closing bracket");
    let bad = format!(
        "{}\t(via blind (at 1 1) (size 0.6) (drill 0.3) (layers \"X.Cu\" \"Y.Cu\") (net \"\"))\n)\n",
        &text[..end]
    );
    let board = d.write("bad.kicad_pcb", &bad);
    let want = format!(
        "error E1360: cannot read board '{}': via at (1, 1): layers 'X.Cu', 'Y.Cu' are not copper layers",
        board.display()
    );
    let e = route(&Options::new(&board)).expect_err("bad via");
    assert_eq!((e.exit, e.to_string()), (1, want.clone()));
    let e = lohuwika_route::check::check_board(&board, None).expect_err("bad via");
    assert_eq!(e.to_string(), want);
    // Positive: the same via on copper layers is read.
    let good = d.write(
        "good.kicad_pcb",
        &bad.replace("\"X.Cu\" \"Y.Cu\"", "\"F.Cu\" \"B.Cu\""),
    );
    lohuwika_route::check::check_board(&good, None).expect("good via");
}

/// `small.kicad_pcb` with `In1.Cu` to `In<n-2>.Cu` added: `n` copper layers. `via`: one
/// through via (no net) at (1, 1).
fn with_copper(n: usize, via: bool) -> String {
    let text = fs::read_to_string(fixture("small.kicad_pcb")).expect("fixture");
    let rows: String = (1..n - 1)
        .map(|k| format!("\t\t({} \"In{k}.Cu\" signal)\n", 100 + k))
        .collect();
    let front = "\t\t(0 \"F.Cu\" signal)\n";
    assert!(text.contains(front));
    let text = text.replacen(front, &format!("{front}{rows}"), 1);
    if !via {
        return text;
    }
    let end = text.rfind(')').expect("closing bracket");
    format!(
        "{}\t(via (at 1 1) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net \"\"))\n)\n",
        &text[..end]
    )
}

/// LoHuWiKa#139: more than 63 copper layers is E1360 (65 routed wrong: layer 64 wrapped onto
/// layer 0, exit 3 with unrouted nets; debug build: shift overflow panic). 64 too: a through
/// via needed the mask `1 << 64`. No output, no state.
#[test]
fn more_than_63_copper_layers_is_a_board_error() {
    for (n, via) in [(65, false), (64, true), (64, false)] {
        let d = Dir::new(&format!("139-l{n}-{via}"));
        let board = d.write(&format!("l{n}.kicad_pcb"), &with_copper(n, via));
        let want = format!(
            "error E1360: cannot read board '{}': {n} copper layers; at most 63 are supported",
            board.display()
        );
        let mut o = Options::new(&board);
        o.threads = 1;
        let e = route(&o).expect_err("too many layers");
        assert_eq!((e.exit, e.to_string()), (1, want.clone()), "{n} {via}");
        let e = lohuwika_route::check::check_board(&board, None).expect_err("too many layers");
        assert_eq!(e.to_string(), want, "{n} {via}");
        let mut files: Vec<_> = fs::read_dir(d.path())
            .expect("dir")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(
            files,
            vec![format!("l{n}.kicad_pcb")],
            "only the input board"
        );
    }
}

/// LoHuWiKa#139: up to 63 copper layers (32 = KiCad maximum) read and route. One net only:
/// all nets take 27 s (32 layers) and 63 s (63 layers), release.
#[test]
fn up_to_63_copper_layers_read_and_route() {
    let d = Dir::new("139-ok");
    for n in [32, 63] {
        let board = d.write(&format!("l{n}.kicad_pcb"), &with_copper(n, true));
        let (v, _) = lohuwika_route::check::check_board(&board, None).expect("read");
        assert_eq!(v, vec![], "{n}");
        let mut o = Options::new(&board);
        o.threads = 1;
        o.nets = Some(vec!["EN".to_owned()]);
        let (r, text) = route_text(&o);
        let r = r.expect("route");
        assert_eq!((r.exit, r.unrouted.len()), (EXIT_OK, 0), "{n}: {text}");
        assert!(segments(&r.out).iter().any(|s| s.2 == "EN"), "{n}");
        let (v, u) = lohuwika_route::check::check_board(&r.out, None).expect("check");
        assert_eq!(v, vec![], "{n}");
        assert!(!u.contains(&"EN".to_owned()), "{n}: {u:?}");
    }
}

#[test]
fn c12_missing_and_broken_boards() {
    let d = Dir::new("c12");
    let missing = d.path().join("missing.kicad_pcb");
    let e = route(&Options::new(&missing)).expect_err("missing");
    assert_eq!(e.exit, 1);
    let prefix = format!("error E1360: cannot read board '{}': ", missing.display());
    assert!(e.to_string().starts_with(&prefix), "{e}");
    let old = d.write("old.kicad_pcb", "(kicad_pcb (version 20211014))");
    assert_eq!(
        route(&Options::new(&old)).expect_err("old").to_string(),
        format!(
            "error E1360: cannot read board '{}': not a KiCad 10 board (version 20211014)",
            old.display()
        )
    );
    let broken = d.write(
        "broken.kicad_pcb",
        "(kicad_pcb (version 20260206)\n(segment",
    );
    assert_eq!(
        route(&Options::new(&broken))
            .expect_err("broken")
            .to_string(),
        format!(
            "error E1360: cannot read board '{}': line 2: 2 list(s) not closed",
            broken.display()
        )
    );
}

#[test]
fn c14_out_equal_to_input_is_refused() {
    let d = Dir::new("c14");
    let board = d.copy("small.kicad_pcb");
    let before = fs::read(&board).expect("read");
    let mut o = Options::new(&board);
    o.out = Some(d.path().join(".").join("small.kicad_pcb"));
    let e = route(&o).expect_err("same file");
    assert_eq!(e.exit, 2);
    assert_eq!(
        e.to_string(),
        "error E1363: --out must differ from the input board"
    );
    assert_eq!(fs::read(&board).expect("read"), before);
}

/// LoHuWiKa#003: E1366 for the board, the JSON result and the state file.
#[test]
fn files_that_cannot_be_written_are_e1366() {
    let d = Dir::new("e1366");
    let board = d.copy("small.kicad_pcb");
    let before = fs::read(&board).expect("read");
    let want = |p: &Path| {
        let reason = fs::write(p, "").expect_err("cannot be written");
        format!("error E1366: cannot write '{}': {reason}", p.display())
    };
    let mut o = Options::new(&board);

    // The board: a folder has its name.
    let folder = d.path().join("r.kicad_pcb");
    fs::create_dir(&folder).expect("folder");
    o.out = Some(folder.clone());
    let e = route(&o).expect_err("board");
    assert_eq!((e.exit, e.to_string()), (1, want(&folder)));

    o.out = None;
    let json = d.path().join("none").join("r.json");
    o.json = Some(json.clone());
    let e = route(&o).expect_err("json");
    assert_eq!((e.exit, e.to_string()), (1, want(&json)));

    let state = d.path().join("none").join("s.route-state");
    let e = lohuwika_route::state::save(&state, b"x").expect_err("state");
    assert_eq!((e.exit, e.to_string()), (1, want(&state)));
    assert_eq!(fs::read(&board).expect("read"), before, "input unchanged");
}

#[test]
fn unknown_net_and_bad_config() {
    let d = Dir::new("cfg");
    let board = d.copy("small.kicad_pcb");
    let mut o = Options::new(&board);
    o.nets = Some(vec!["VCC".into(), "NOPE".into()]);
    let e = route(&o).expect_err("net");
    assert_eq!(
        (e.exit, e.to_string()),
        (2, "error E1364: unknown net 'NOPE'".to_owned())
    );
    let cfg = d.write(
        "lohuwika-layout.toml",
        "[route.layers]\n\"In7.Cu\" = \"blocked\"\n",
    );
    let e = route(&Options::new(&board)).expect_err("layer");
    assert_eq!(
        e.to_string(),
        format!(
            "error E1367: invalid config {}: unknown copper layer 'In7.Cu'",
            cfg.display()
        )
    );
    let cfg = d.write(
        "lohuwika-layout.toml",
        "[route.layers]\n\"B.Cu\" = \"off\"\n",
    );
    assert_eq!(
        route(&Options::new(&board)).expect_err("mode").to_string(),
        format!(
            "error E1367: invalid config {}:2: layer 'B.Cu' must be \"route\" or \"blocked\"",
            cfg.display()
        )
    );
    let cfg = d.write("lohuwika-layout.toml", "[route]\npasses = 3\n");
    assert_eq!(
        route(&Options::new(&board)).expect_err("key").to_string(),
        format!(
            "error E1367: invalid config {}:2: unknown key 'route.passes'",
            cfg.display()
        )
    );
    fs::remove_file(&cfg).expect("rm");
    d.write(
        "small.kicad_dru",
        "(version 1)\n(rule \"x\" (constraint clearance (min 3furlong)))\n",
    );
    assert_eq!(
        route(&Options::new(&board)).expect_err("dru").to_string(),
        format!(
            "error E1367: invalid rules {}: rule 'x': bad length '3furlong'",
            d.path().join("small.kicad_dru").display()
        )
    );
}

#[test]
fn nets_option_routes_only_the_listed_nets() {
    let d = Dir::new("nets");
    let board = d.copy("small.kicad_pcb");
    let mut o = Options::new(&board);
    o.nets = Some(vec!["EN".into(), "FB".into()]);
    let r = route(&o).expect("route");
    assert_eq!(r.exit, EXIT_OK);
    let nets: std::collections::BTreeSet<String> =
        segments(&r.out).into_iter().map(|s| s.2).collect();
    assert_eq!(nets.into_iter().collect::<Vec<_>>(), vec!["EN", "FB"]);
}

/// LoHuWiKa#382: holes of the board, with the smallest distance of two holes of new vias.
fn ground_with_hole_distance(tag: &str, mm: f64) -> (i32, serde_json::Value, f64) {
    let d = Dir::new(tag);
    let board = d.copy("four.kicad_pcb");
    d.write("lohuwika-layout.toml", PLANES);
    let rules = format!(
        "{{\"board\": {{\"design_settings\": {{\"rules\": {{\"min_hole_to_hole\": {mm}}}}}}}}}"
    );
    d.write("four.kicad_pro", &rules);
    let mut o = Options::new(&board);
    o.nets = Some(vec!["GND".into()]);
    let r = route(&o).expect("route");
    let text = fs::read_to_string(&r.out).expect("output");
    let root = lohuwika_layout::sexpr::parse(&text).expect("parse");
    let vias: Vec<_> = root.children("via").filter_map(|v| v.point("at")).collect();
    let mut least = f64::INFINITY;
    for (k, a) in vias.iter().enumerate() {
        for b in &vias[k + 1..] {
            least = least.min(lohuwika_layout::geom::dist(*a, *b) - 0.3);
        }
    }
    (r.exit, r.json["nets_unrouted"].clone(), least)
}

/// The pads of GND at the lower edge are 6 mm apart.
#[test]
fn vias_of_one_net_keep_the_hole_distance() {
    let (exit, unrouted, least) = ground_with_hole_distance("382-c1", 6.1);
    assert_eq!((exit, unrouted), (EXIT_OK, serde_json::json!([])));
    assert!((6.1..10.0).contains(&least), "{least}");
}

/// More than the size of the board: one via, and tracks from there to the other pads.
#[test]
fn a_hole_distance_larger_than_the_board_leaves_one_via() {
    let (exit, unrouted, least) = ground_with_hole_distance("382-c3", 60.0);
    assert_eq!((exit, unrouted), (EXIT_OK, serde_json::json!([])));
    assert_eq!(least, f64::INFINITY);
}

#[test]
fn c8_resume_with_the_state_of_another_board() {
    let d = Dir::new("c8");
    let small = d.copy("small.kicad_pcb");
    let wall = d.copy("wall.kicad_pcb");
    let mut o = Options::new(&small);
    o.max_passes = 1;
    route(&o).expect("one pass");
    let state = d.path().join("small-routed.kicad_pcb.route-state");
    assert!(state.is_file());
    // Wall's state file name, small's content.
    fs::copy(&state, d.path().join("wall-routed.kicad_pcb.route-state")).expect("copy");
    let mut o = Options::new(&wall);
    o.resume = true;
    let e = route(&o).expect_err("other board");
    assert_eq!(e.exit, 1);
    assert_eq!(
        e.to_string(),
        "error E1362: route state belongs to another board (hash mismatch)"
    );
    assert!(!d.path().join("wall-routed.kicad_pcb").exists());
    // Same board, other grid: E1368.
    let mut o = Options::new(&small);
    o.resume = true;
    o.grid = 0.125;
    assert_eq!(
        route(&o).expect_err("grid").to_string(),
        format!(
            "error E1368: cannot use route state '{}': made with other options (grid, nets, layers or rules differ)",
            state.display()
        )
    );
    // Another order of the nets (LoHuWiKa#108).
    let config = d.write("lohuwika-layout.toml", "[route]\norder = [\"EN\"]\n");
    o.grid = Options::new(&small).grid;
    let e = route(&o).expect_err("order").to_string();
    assert!(e.contains("made with other options"), "{e}");
    fs::remove_file(&config).expect("rm");
    // Other pairs, also when neither gets a coupled section.
    let bus = d.copy("bus.kicad_pcb");
    let pair = |nets: &str| {
        let text = format!("[route.pairs]\nnets = [{nets}]\n");
        d.write("lohuwika-layout.toml", &text);
    };
    let project =
        "{\"net_settings\": {\"classes\": [{\"name\": \"Default\", \"diff_pair_gap\": 60}]}}";
    d.write("bus.kicad_pro", project);
    pair("[\"D0\", \"D1\"]");
    let mut o = Options::new(&bus);
    route(&o).expect("first pair");
    o.resume = true;
    route(&o).expect("same pair");
    pair("[\"D2\", \"D3\"]");
    let e = route(&o).expect_err("other pair").to_string();
    assert!(e.contains("made with other options"), "{e}");
    fs::remove_file(&config).expect("rm");
    // Missing state.
    fs::remove_file(&state).expect("rm");
    let mut o = Options::new(&small);
    o.resume = true;
    let e = route(&o).expect_err("missing");
    assert!(e.to_string().starts_with(&format!(
        "error E1368: cannot use route state '{}': ",
        state.display()
    )));
}

#[test]
fn interrupt_saves_the_state_and_writes_no_board() {
    let d = Dir::new("stop");
    let board = d.copy("small.kicad_pcb");
    let stop = AtomicBool::new(false);
    let mut err = Vec::new();
    let r = run_with(&Options::new(&board), &mut err, &stop, &mut |st| {
        if st.pass == 1 {
            stop.store(true, Ordering::SeqCst);
        }
    })
    .expect("run");
    let text = String::from_utf8_lossy(&err);
    assert_eq!(r.exit, EXIT_INTERRUPTED);
    assert!(
        text.contains("route: interrupted after pass 1; state saved to '"),
        "{text}"
    );
    assert!(d
        .path()
        .join("small-routed.kicad_pcb.route-state")
        .is_file());
    assert!(!d.path().join("small-routed.kicad_pcb").exists());
}

#[test]
fn json_result_and_progress_lines() {
    let d = Dir::new("json");
    let board = d.copy("small.kicad_pcb");
    let mut o = Options::new(&board);
    o.json = Some(d.path().join("r.json"));
    o.progress_json = true;
    let (r, text) = route_text(&o);
    assert_eq!(r.expect("route").exit, 0);
    let first = text.lines().next().expect("line");
    let v: serde_json::Value = serde_json::from_str(first).expect("json line");
    assert_eq!(v["pass"], 1);
    assert!(v["conflicts"].is_u64() && v["open"].is_u64());
    let j: serde_json::Value =
        serde_json::from_slice(&fs::read(d.path().join("r.json")).expect("json")).expect("parse");
    assert_eq!(j["nets_unrouted"], serde_json::json!([]));
    assert_eq!(j["nets_routed"], 8);
    assert!(j["tracks"].as_u64().unwrap_or(0) > 0);
}

/// Fast class: under 2 s each (release, median of 3, LoHuWiKa#107 SUMMARY.md).
mod larger_boards {
    use super::*;

    #[test]
    fn c2_dense_two_layer_board_routes_completely() {
        let d = Dir::new("c2-dense");
        let board = d.copy("dense.kicad_pcb");
        let r = route(&Options::new(&board)).expect("route");
        assert_eq!(r.exit, EXIT_OK, "{:?}", r.unrouted);
        assert_eq!(own_drc(&r.out, None), Ok(()));
    }

    #[test]
    fn c2_c5_four_layer_board_with_planes() {
        let d = Dir::new("c2-four");
        let board = d.copy("four.kicad_pcb");
        d.write("lohuwika-layout.toml", PLANES);
        let r = route(&Options::new(&board)).expect("route");
        assert_eq!(r.exit, EXIT_OK, "{:?}", r.unrouted);
        let segs = segments(&r.out);
        assert!(!segs.is_empty());
        assert!(segs.iter().all(|s| s.0 == "F.Cu" || s.0 == "B.Cu"), "C5");
        // GND and VCC reach their planes through vias.
        assert!(r.vias > 0);
        assert_eq!(own_drc(&r.out, None), Ok(()));
    }

    #[test]
    fn c9_result_does_not_depend_on_threads() {
        let d = Dir::new("c9");
        let board = d.copy("dense.kicad_pcb");
        let mut outs = Vec::new();
        for t in [1, 8] {
            let mut o = Options::new(&board);
            o.threads = t;
            o.out = Some(d.path().join(format!("t{t}.kicad_pcb")));
            route(&o).expect("route");
            outs.push(fs::read(d.path().join(format!("t{t}.kicad_pcb"))).expect("read"));
        }
        assert!(outs[0] == outs[1], "outputs differ between 1 and 8 threads");
    }

    #[test]
    fn c7_resume_after_pass_2_equals_an_uninterrupted_run() {
        let d = Dir::new("c7");
        let board = d.copy("dense.kicad_pcb");
        let mut full = Options::new(&board);
        full.out = Some(d.path().join("full.kicad_pcb"));
        let r = route(&full).expect("route");
        assert!(r.passes > 2, "needs more than 2 passes, got {}", r.passes);
        let mut part = Options::new(&board);
        part.out = Some(d.path().join("part.kicad_pcb"));
        let stop = AtomicBool::new(false);
        let mut err = Vec::new();
        let r = run_with(&part, &mut err, &stop, &mut |st| {
            if st.pass == 2 {
                stop.store(true, Ordering::SeqCst);
            }
        })
        .expect("run");
        assert_eq!(r.exit, EXIT_INTERRUPTED);
        part.resume = true;
        let (r, text) = route_text(&part);
        assert_eq!(r.expect("resume").exit, EXIT_OK);
        assert!(text.starts_with("route: pass 3: "), "{text}");
        assert!(
            fs::read(d.path().join("full.kicad_pcb")).expect("full")
                == fs::read(d.path().join("part.kicad_pcb")).expect("part"),
            "resumed result differs"
        );
    }
}
