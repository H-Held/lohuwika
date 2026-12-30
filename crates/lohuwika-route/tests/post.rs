// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#240: post steps `--stitch`, `--zone-vias`, `--shield`, `--via-pullback` on existing
//! boards (checks C6 to C14 of `eval.md`; the KiCad DRC part is in `kicad_drc.rs`).

mod common;

use std::path::Path;

use common::{own_clearance, own_drc, route_text, segments, Dir};
use lohuwika_route::model::{self, Kind, Problem};
use lohuwika_route::post::PostSteps;
use lohuwika_route::shape::Shape;
use lohuwika_route::Options;

/// Vias of a board file: (x, y, size, net).
fn vias(board: &Path) -> Vec<(f64, f64, f64, String)> {
    let text = std::fs::read_to_string(board).expect("read board");
    let root = lohuwika_layout::sexpr::parse(&text).expect("parse board");
    root.children("via")
        .map(|v| {
            let at = v.point("at").expect("via at");
            (
                at.0,
                at.1,
                v.child("size").and_then(|s| s.num(0)).unwrap_or(0.0),
                v.child("net")
                    .and_then(|n| n.str_arg(0))
                    .unwrap_or("")
                    .to_owned(),
            )
        })
        .collect()
}

fn problem(board: &Path) -> Problem {
    let file = model::read_board(board).expect("board");
    let rules = lohuwika_route::rules::Rules::load(board).expect("rules");
    model::build(&file.root, rules, &[]).expect("problem")
}

/// Pads: (label, net, shape, SMD).
fn pads(p: &Problem) -> Vec<(String, String, Shape, bool)> {
    p.items
        .iter()
        .filter(|it| it.kind == Kind::Pad)
        .map(|it| {
            (
                it.label.clone(),
                it.net.map_or(String::new(), |n| p.nets[n].name.clone()),
                it.shape.clone(),
                it.layers.count_ones() == 1,
            )
        })
        .collect()
}

fn circle(x: f64, y: f64, size: f64) -> Shape {
    Shape::Capsule {
        a: (x, y),
        b: (x, y),
        r: size / 2.0,
    }
}

fn opts(board: &Path, post: PostSteps) -> Options {
    let mut o = Options::new(board);
    o.post = post;
    o
}

fn stitch(net: &str) -> PostSteps {
    PostSteps {
        stitch: Some(net.to_owned()),
        ..PostSteps::default()
    }
}

#[test]
fn c6_stitch_gnd_on_the_pitch_inside_the_zone() {
    let d = Dir::new("post-c6");
    let board = d.copy("post.kicad_pcb");
    let before = std::fs::read(&board).expect("read");
    let (r, text) = route_text(&opts(&board, stitch("GND")));
    let r = r.expect("stitch");
    assert_eq!(r.exit, 0, "{text}");
    assert_eq!(
        std::fs::read(&board).expect("read"),
        before,
        "input changed"
    );
    let v = vias(&r.out);
    assert!(v.len() > 100, "only {} vias", v.len());
    assert_eq!(text, format!("route: stitch GND: {} vias added\n", v.len()));
    let pitch = 2.5;
    for (x, y, size, net) in &v {
        assert_eq!(net, "GND");
        for c in [x, y] {
            let off = (c / pitch - (c / pitch).round()).abs() * pitch;
            assert!(off <= 0.1, "via ({x}, {y}) off the {pitch} mm pitch");
        }
        // Zone outline 0.5 to 39.5 x 0.5 to 29.5 mm.
        let r = size / 2.0;
        assert!(*x - r >= 0.5 && *x + r <= 39.5 && *y - r >= 0.5 && *y + r <= 29.5);
        let nearest = v
            .iter()
            .filter(|o| (o.0, o.1) != (*x, *y))
            .map(|o| lohuwika_layout::geom::dist((o.0, o.1), (*x, *y)))
            .fold(f64::INFINITY, f64::min);
        assert!(nearest >= pitch - 0.1, "({x}, {y}): neighbour {nearest} mm");
    }
    assert_eq!(own_clearance(&r.out), Ok(()));
}

#[test]
fn c6_stitch_pitch_from_config() {
    let d = Dir::new("post-c6-config");
    let board = d.copy("post.kicad_pcb");
    d.write(
        "lohuwika-layout.toml",
        "[route.post]\nstitch_pitch_mm = 4\n",
    );
    let (r, text) = route_text(&opts(&board, stitch("GND")));
    let r = r.expect("stitch");
    assert_eq!(r.exit, 0, "{text}");
    let v = vias(&r.out);
    assert!(!v.is_empty());
    for (x, y, ..) in &v {
        assert!((x / 4.0 - (x / 4.0).round()).abs() * 4.0 <= 0.1, "{x}");
        assert!((y / 4.0 - (y / 4.0).round()).abs() * 4.0 <= 0.1, "{y}");
    }
}

#[test]
fn c7_stitch_on_a_net_without_zone_is_e1365() {
    let d = Dir::new("post-c7");
    let board = d.copy("post.kicad_pcb");
    let o = opts(&board, stitch("SIG1"));
    let e = route_text(&o).0.expect_err("no zone");
    assert_eq!(e.to_string(), "error E1365: net 'SIG1' has no zone");
    assert_eq!(e.exit, 2);
    assert!(!o.out_path().exists(), "no output on error");
    let e = route_text(&opts(&board, stitch("NOPE")))
        .0
        .expect_err("unknown");
    assert_eq!(e.to_string(), "error E1364: unknown net 'NOPE'");
    assert_eq!(e.exit, 2);
}

#[test]
fn c8_via_pullback_moves_vias_off_pads() {
    let d = Dir::new("post-c8");
    let board = d.copy("pullback.kicad_pcb");
    // The fixture really has vias in pads.
    let p0 = problem(&board);
    let in_pad = |p: &Problem, x: f64, y: f64, s: f64| {
        pads(p)
            .iter()
            .any(|(_, _, sh, _)| sh.dist_to(&circle(x, y, s)) <= 1e-6)
    };
    let before = vias(&board);
    assert_eq!(
        before.iter().filter(|v| in_pad(&p0, v.0, v.1, v.2)).count(),
        2
    );
    let post = PostSteps {
        via_pullback: true,
        ..PostSteps::default()
    };
    let (r, text) = route_text(&opts(&board, post));
    let r = r.expect("pullback");
    assert_eq!(r.exit, 0, "{text}");
    assert_eq!(text, "route: via-pullback: 2 vias moved\n");
    let after = vias(&r.out);
    assert_eq!(after.len(), before.len(), "no via added or lost");
    let p1 = problem(&r.out);
    for v in &after {
        assert!(
            !in_pad(&p1, v.0, v.1, v.2),
            "via ({}, {}) in a pad",
            v.0,
            v.1
        );
    }
    // Vias outside pads stay where they are.
    assert!(after.iter().any(|v| (v.0, v.1) == (25.0, 10.0)));
    assert!(after.iter().any(|v| (v.0, v.1) == (25.0, 20.0)));
    // Own DRC: clearances and every net in one piece (the stubs join the old centre).
    assert_eq!(own_drc(&r.out, None), Ok(()));
}

#[test]
fn c10_via_pullback_on_a_board_without_vias_has_nothing_to_do() {
    let d = Dir::new("post-c10");
    let board = d.copy("small.kicad_pcb");
    let post = PostSteps {
        via_pullback: true,
        ..PostSteps::default()
    };
    let (r, text) = route_text(&opts(&board, post));
    let r = r.expect("pullback");
    assert_eq!(r.exit, 0);
    assert_eq!(text, "route: nothing to do\n");
    assert_eq!(
        std::fs::read(&r.out).expect("out"),
        std::fs::read(&board).expect("in"),
        "output equals the input"
    );
}

fn zone_vias_run(tag: &str) -> (Dir, std::path::PathBuf, String) {
    let d = Dir::new(tag);
    let board = d.copy("post.kicad_pcb");
    let post = PostSteps {
        zone_vias: true,
        ..PostSteps::default()
    };
    let (r, text) = route_text(&opts(&board, post));
    let r = r.expect("zone vias");
    assert_eq!(r.exit, 0, "{text}");
    (d, r.out, text)
}

#[test]
fn c11_zone_vias_one_per_smd_pad_of_gnd() {
    let (d, out, text) = zone_vias_run("post-c11");
    let p = problem(&out);
    let v = vias(&out);
    let gnd_smd: Vec<_> = pads(&p)
        .into_iter()
        .filter(|(_, net, _, smd)| net == "GND" && *smd)
        .collect();
    assert_eq!(gnd_smd.len(), 5);
    assert_eq!(text, "route: zone-vias: 5 vias added\n");
    for (label, _, sh, _) in &gnd_smd {
        // Exactly one via belongs to the pad: its nearest pad.
        let mine: Vec<_> = v
            .iter()
            .filter(|x| {
                let c = circle(x.0, x.1, x.2);
                let d = sh.dist_to(&c);
                pads(&p).iter().all(|o| o.2.dist_to(&c) >= d)
            })
            .collect();
        assert_eq!(mine.len(), 1, "{label}: {mine:?}");
        let gap = sh.dist_to(&circle(mine[0].0, mine[0].1, mine[0].2));
        assert!(gap >= 0.6, "{label}: pad edge to via edge {gap} mm");
    }
    for x in &v {
        assert_eq!(x.3, "GND");
        for (label, _, sh, _) in pads(&p) {
            let gap = sh.dist_to(&circle(x.0, x.1, x.2));
            assert!(gap >= 0.6, "via ({}, {}) {gap} mm from {label}", x.0, x.1);
        }
    }
    assert_eq!(own_clearance(&out), Ok(()));
    drop(d);
}

#[test]
fn c12_zone_vias_skip_tht_pads_and_nets_without_zone() {
    let (d, out, _) = zone_vias_run("post-c12");
    let p = problem(&out);
    let v = vias(&out);
    assert_eq!(v.len(), 5);
    let all = pads(&p);
    for x in &v {
        let c = circle(x.0, x.1, x.2);
        let nearest = all
            .iter()
            .min_by(|a, b| a.2.dist_to(&c).total_cmp(&b.2.dist_to(&c)))
            .expect("pads");
        assert_eq!(
            nearest.1, "GND",
            "via ({}, {}) next to {}",
            x.0, x.1, nearest.0
        );
        assert!(
            nearest.3,
            "via ({}, {}) next to THT pad {}",
            x.0, x.1, nearest.0
        );
    }
    // A second run finds the vias and adds none.
    let again = PostSteps {
        zone_vias: true,
        ..PostSteps::default()
    };
    let mut o = opts(&out, again);
    o.out = Some(d.path().join("again.kicad_pcb"));
    let (r, text) = route_text(&o);
    assert_eq!(r.expect("again").exit, 0);
    assert_eq!(text, "route: nothing to do\n");
}

fn shield_run(tag: &str) -> (Dir, std::path::PathBuf, std::path::PathBuf, String) {
    let d = Dir::new(tag);
    let board = d.copy("post.kicad_pcb");
    let post = PostSteps {
        shield: Some(("SIG1".to_owned(), "SIG2".to_owned())),
        ..PostSteps::default()
    };
    let (r, text) = route_text(&opts(&board, post));
    let r = r.expect("shield");
    assert_eq!(r.exit, 0, "{text}");
    (d, board, r.out, text)
}

#[test]
fn c13_shield_puts_gnd_vias_between_the_tracks() {
    let (d, _, out, text) = shield_run("post-c13");
    let v = vias(&out);
    // Stretch 16.5 to 23.5 mm at 1.5 mm pitch: 5 vias on the middle line y = 15.75.
    assert_eq!(v.len(), 5, "{v:?}");
    assert_eq!(text, "route: shield SIG1,SIG2: 5 vias added\n");
    for x in &v {
        assert_eq!(x.3, "GND");
        assert!((x.1 - 15.75).abs() < 1e-6, "{x:?}");
    }
    assert_eq!(own_clearance(&out), Ok(()));
    drop(d);
}

#[test]
fn c14_shield_stays_on_the_stretch_and_keeps_the_tracks() {
    let (d, board, out, _) = shield_run("post-c14");
    for x in vias(&out) {
        assert!(
            (16.5..=23.5).contains(&x.0) && x.1 > 14.0 && x.1 < 17.5,
            "via ({}, {}) outside the stretch",
            x.0,
            x.1
        );
    }
    assert_eq!(segments(&out), segments(&board), "tracks changed");
    drop(d);
}

#[test]
fn shield_needs_known_nets_and_a_zone_of_the_shield_net() {
    let d = Dir::new("post-shield-neg");
    let board = d.copy("post.kicad_pcb");
    let post = |v: &str, a: &str| PostSteps {
        shield: Some((v.to_owned(), a.to_owned())),
        ..PostSteps::default()
    };
    let e = route_text(&opts(&board, post("SIG1", "X9")))
        .0
        .expect_err("unknown");
    assert_eq!(e.to_string(), "error E1364: unknown net 'X9'");
    d.write(
        "lohuwika-layout.toml",
        "[route.post]\nshield_net = \"VCC\"\n",
    );
    let e = route_text(&opts(&board, post("SIG1", "SIG2")))
        .0
        .expect_err("no zone");
    assert_eq!(e.to_string(), "error E1365: net 'VCC' has no zone");
    assert_eq!(e.exit, 2);
}

#[test]
fn post_config_errors_name_file_and_line() {
    let d = Dir::new("post-config");
    let board = d.copy("post.kicad_pcb");
    let cfg = d.write(
        "lohuwika-layout.toml",
        "[route.post]\nstitch_pitch_mm = 0\n",
    );
    let e = route_text(&opts(&board, stitch("GND")))
        .0
        .expect_err("bad pitch");
    assert_eq!(
        e.to_string(),
        format!(
            "error E1367: invalid config {}:2: route.post.stitch_pitch_mm must be a number > 0 and ≤ 100 mm",
            cfg.display()
        )
    );
    d.write("lohuwika-layout.toml", "[route.post]\npitch = 2\n");
    let e = route_text(&opts(&board, stitch("GND")))
        .0
        .expect_err("bad key");
    assert_eq!(
        e.to_string(),
        format!(
            "error E1367: invalid config {}:2: unknown key 'route.post.pitch'",
            cfg.display()
        )
    );
}

#[test]
fn post_json_lists_every_step() {
    let d = Dir::new("post-json");
    let board = d.copy("post.kicad_pcb");
    let mut o = opts(
        &board,
        PostSteps {
            zone_vias: true,
            stitch: Some("GND".to_owned()),
            ..PostSteps::default()
        },
    );
    o.json = Some(d.path().join("r.json"));
    let r = route_text(&o).0.expect("run");
    assert_eq!(r.exit, 0);
    let j: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(d.path().join("r.json")).expect("json"))
            .expect("parse");
    assert_eq!(j["post"]["zone_vias"]["vias"], 5);
    assert!(j["post"]["stitch"]["vias"].as_u64().unwrap_or(0) > 100);
    assert_eq!(j["vias"], r.vias);
    assert_eq!(own_clearance(&r.out), Ok(()));
}

#[test]
fn zone_vias_without_room_exit_3_and_name_the_pads() {
    let d = Dir::new("post-noroom");
    let board = d.copy("post.kicad_pcb");
    d.write(
        "lohuwika-layout.toml",
        "[route.post]\nzone_via_clearance_mm = 50\n",
    );
    let post = PostSteps {
        zone_vias: true,
        ..PostSteps::default()
    };
    let (r, text) = route_text(&opts(&board, post));
    let r = r.expect("run");
    assert_eq!(r.exit, 3);
    assert_eq!(
        text,
        "route: zone-vias: no room at 5 pads: C3.2, C1.2, C4.1, C4.2, C2.2\n"
    );
    assert!(vias(&r.out).is_empty());
}

/// Number of vias that `--zone-vias` adds to `board`, and the board after it.
fn zone_vias_added(board: &Path) -> (usize, std::path::PathBuf) {
    let post = PostSteps {
        zone_vias: true,
        ..PostSteps::default()
    };
    let before = vias(board).len();
    let (r, text) = route_text(&opts(board, post));
    let r = r.expect("zone vias");
    assert_eq!(r.exit, 0, "{text}");
    (vias(&r.out).len() - before, r.out)
}

/// LoHuWiKa#349: a frame of another net on the back pushes the via of C3.2 to the outer places.
/// The second run on the output knows it.
#[test]
fn zone_vias_second_run_adds_nothing() {
    let d = Dir::new("post-349");
    let plain = std::fs::read_to_string(d.copy("post.kicad_pcb")).expect("board");
    let end = plain.rfind(')').expect("end");
    let with = |more: &str| {
        let file = d.write("frame.kicad_pcb", &format!("{}{more})\n", &plain[..end]));
        assert!(own_clearance(&file).is_ok());
        file
    };
    // Pad C3.2: centre (33.95, 6), 1 mm x 1.2 mm.
    let (x, y) = ([32.55, 35.35], [4.5, 7.5]);
    let corners = [(x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1])];
    let frame: String = (0..4)
        .map(|k| {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            format!(
                "(segment (start {} {}) (end {} {}) (width 0.3) (layer \"B.Cu\") (net \"SIG1\") \
                 (uuid \"00000000-0000-4000-8000-00000000000{k}\"))\n",
                a.0, a.1, b.0, b.1
            )
        })
        .collect();
    let (added, once) = zone_vias_added(&with(&frame));
    assert_eq!(added, 5);
    let p = problem(&once);
    let pad = pads(&p).into_iter().find(|p| p.0 == "C3.2").expect("pad");
    let gaps = vias(&once)
        .into_iter()
        .map(|v| pad.2.dist_to(&circle(v.0, v.1, v.2)));
    let gap = gaps.fold(f64::INFINITY, f64::min);
    assert!((1.2..=1.6 + 1e-3).contains(&gap), "outer place: {gap} mm");
    let again = d.path().join("again.kicad_pcb");
    std::fs::copy(&once, &again).expect("copy");
    assert_eq!(zone_vias_added(&again).0, 0);

    // A via of the net at the same distance that no track joins to the pad is not its via.
    let near = "(via (at 36.15 6) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net \"GND\") \
                (uuid \"00000000-0000-4000-8000-000000000009\"))\n";
    assert_eq!(zone_vias_added(&with(near)).0, 5);
}
