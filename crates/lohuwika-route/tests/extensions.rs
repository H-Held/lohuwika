// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#108: differential pairs, length matching, order of the nets, fixed tracks.

mod common;

use std::path::Path;

use common::{own_drc, route, route_text, segments, Dir, PLANES};
use lohuwika_layout::sexpr;
use lohuwika_route::{Options, Report, EXIT_OK, EXIT_UNROUTED};

const BUS: &str = "[[route.match]]\nname = \"bus\"\nnets = [\"D0\", \"D1\", \"D2\", \"D3\", \"D4\", \"D5\", \"D6\", \"D7\"]\n";

/// Route `board` with a config in its folder.
fn with(d: &Dir, board: &str, config: &str) -> (Report, String) {
    let o = Options::new(d.copy(board));
    d.write("lohuwika-layout.toml", config);
    let (r, text) = route_text(&o);
    (r.expect("route"), text)
}

/// Tracks of a net: (start, end, layer).
fn tracks(board: &Path, net: &str) -> Vec<([f64; 2], [f64; 2], String)> {
    let text = std::fs::read_to_string(board).expect("board");
    let root = sexpr::parse(&text).expect("parse");
    root.children("segment")
        .filter(|s| s.child("net").and_then(|n| n.str_arg(0)) == Some(net))
        .map(|s| {
            let at = |k: &str| s.point(k).map(|p| [p.0, p.1]).expect("point");
            let layer = s.child("layer").and_then(|l| l.str_arg(0));
            (at("start"), at("end"), layer.unwrap_or("").to_owned())
        })
        .collect()
}

fn far(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (x, y) = (a[0] - b[0], a[1] - b[1]);
    (x * x + y * y).sqrt()
}

fn length(board: &Path, net: &str) -> f64 {
    tracks(board, net).iter().map(|t| far(t.0, t.1)).sum()
}

/// Length of `net` whose centre line is not `apart` mm from a track of `other`.
fn uncoupled(board: &Path, net: &str, other: &str, apart: f64) -> f64 {
    let others = tracks(board, other);
    let alone = |p: [f64; 2], layer: &str| {
        let d = others.iter().filter(|o| o.2 == layer).map(|o| {
            let (vx, vy) = (o.1[0] - o.0[0], o.1[1] - o.0[1]);
            let (wx, wy) = (p[0] - o.0[0], p[1] - o.0[1]);
            let t = ((wx * vx + wy * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
            far([wx, wy], [t * vx, t * vy])
        });
        (d.fold(f64::INFINITY, f64::min) - apart).abs() > 0.005
    };
    let step = 0.01;
    let mut sum = 0.0;
    for (a, b, layer) in tracks(board, net) {
        let l = far(a, b);
        let n = (l / step).ceil().max(1.0) as usize;
        for k in 0..n {
            let f = (k as f64 + 0.5) / n as f64;
            if alone([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], &layer) {
                sum += l / n as f64;
            }
        }
    }
    sum
}

#[test]
fn c1_usb_pair_is_coupled_with_the_gap_of_its_class() {
    let d = Dir::new("108-c1");
    let (r, text) = with(&d, "usb.kicad_pcb", "");
    assert_eq!((r.exit, &r.findings[..]), (EXIT_OK, &[][..]), "{text}");
    assert_eq!(own_drc(&r.out, None), Ok(()));
    // 0.2 mm track and 0.15 mm gap.
    for (a, b) in [("USB_P", "USB_N"), ("USB_N", "USB_P")] {
        let open = uncoupled(&r.out, a, b, 0.35);
        assert!(open <= 2.0, "{a}: {open} mm uncoupled");
        assert!(length(&r.out, a) > 30.0);
    }
    let pair = &r.json["pairs"][0];
    assert_eq!(pair["nets"], serde_json::json!(["USB_P", "USB_N"]));
    assert!(pair["coupled_mm"].as_f64() > Some(28.0), "{pair}");
    assert!(pair["uncoupled_mm"].as_f64() <= Some(2.0), "{pair}");
}

#[test]
fn pairs_by_name_can_be_switched_off() {
    let d = Dir::new("108-off");
    let (r, _) = with(&d, "usb.kicad_pcb", "[route.pairs]\nby_name = false\n");
    assert_eq!(r.exit, EXIT_OK);
    assert_eq!(r.json["pairs"], serde_json::json!([]));
    assert!(uncoupled(&r.out, "USB_P", "USB_N", 0.35) > 2.0);
}

#[test]
fn a_pair_from_the_config_is_coupled() {
    let d = Dir::new("108-config");
    let config =
        "[route.pairs]\nby_name = false\nnets = [[\"D0\", \"D1\"]]\nmax_uncoupled_mm = 5\n";
    let (r, text) = with(&d, "bus_tight.kicad_pcb", config);
    assert_eq!(r.exit, EXIT_OK, "{text}");
    assert_eq!(own_drc(&r.out, None), Ok(()));
    assert_eq!(r.json["pairs"][0]["nets"], serde_json::json!(["D0", "D1"]));
    // Defaults of KiCad: 0.2 mm track, 0.25 mm gap.
    assert!(uncoupled(&r.out, "D1", "D0", 0.45) < 5.0);
}

#[test]
fn too_much_uncoupled_length_is_a_finding() {
    // Without `[route.pairs]` it does not change the exit code.
    let d = Dir::new("108-by-name");
    let board = renamed(&d, "OUT+", "OUT-", "OUT*");
    let text = std::fs::read_to_string(&board).expect("board");
    // The end of OUT- far away from the one of OUT+.
    let text = text.replacen("(at 35 11.65)", "(at 35 16)", 1);
    std::fs::write(&board, text).expect("write");
    let r = route(&Options::new(&board)).expect("route");
    assert_eq!((r.exit, r.findings.len()), (EXIT_OK, 1));
    assert!(r.findings[0].starts_with("pair_uncoupled: OUT+, OUT-: "));
    let d = Dir::new("108-uncoupled");
    let (r, text) = with(
        &d,
        "usb.kicad_pcb",
        "[route.pairs]\nmax_uncoupled_mm = 0.1\n",
    );
    assert_eq!(r.exit, EXIT_UNROUTED);
    let found = r.findings.join("\n");
    assert!(
        found.starts_with("pair_uncoupled: USB_P, USB_N: "),
        "{found}"
    );
    assert!(text.contains(&format!("route: {found}\n")), "{text}");
}

#[test]
fn c2_a_net_without_its_partner_is_routed_alone() {
    let d = Dir::new("108-c2");
    let (r, text) = with(&d, "usb_alone.kicad_pcb", "");
    assert_eq!(r.exit, EXIT_OK);
    assert_eq!(r.findings, ["pair_incomplete: USB_P"]);
    assert!(text.contains("route: pair_incomplete: USB_P\n"), "{text}");
    assert!(!tracks(&r.out, "USB_P").is_empty());
    assert_eq!(own_drc(&r.out, None), Ok(()));
}

#[test]
fn c3_bus_lengths_are_within_the_tolerance() {
    let d = Dir::new("108-c3");
    let (r, text) = with(&d, "bus.kicad_pcb", &format!("{BUS}tolerance_mm = 0.5\n"));
    assert_eq!((r.exit, &r.findings[..]), (EXIT_OK, &[][..]), "{text}");
    assert_eq!(own_drc(&r.out, None), Ok(()));
    let long: Vec<f64> = (0..8).map(|k| length(&r.out, &format!("D{k}"))).collect();
    let most = long.iter().copied().fold(0.0, f64::max);
    assert!(long.iter().all(|l| most - l <= 0.5), "{long:?}");
    let group = &r.json["matches"][0];
    assert_eq!(group["name"], "bus");
    for (k, l) in long.iter().enumerate() {
        assert_eq!(group["nets"][k]["net"], format!("D{k}"));
        let told = group["nets"][k]["length_mm"].as_f64().expect("length");
        assert!((told - l).abs() < 0.002, "D{k}: {told} {l}");
    }
}

#[test]
fn without_a_group_the_bus_lengths_differ() {
    let d = Dir::new("108-c3-neg");
    let (r, _) = with(&d, "bus.kicad_pcb", "");
    assert!(length(&r.out, "D0") - length(&r.out, "D7") > 10.0);
}

#[test]
fn c4_a_tight_bus_cannot_be_matched() {
    let d = Dir::new("108-c4");
    let (r, text) = with(
        &d,
        "bus_tight.kicad_pcb",
        &format!("{BUS}tolerance_mm = 0.01\n"),
    );
    assert_eq!(r.exit, EXIT_UNROUTED);
    assert!(r.unrouted.is_empty());
    let nets = r.json["matches"][0]["nets"]
        .as_array()
        .expect("nets")
        .iter();
    let least = nets
        .filter_map(|n| n["length_mm"].as_f64())
        .fold(f64::INFINITY, f64::min);
    let short = r.json["matches"][0]["target_mm"].as_f64().expect("target") - least;
    let told: f64 = (r.findings[0].strip_prefix("match_failed: bus: "))
        .and_then(|t| t.strip_suffix(" mm")?.parse().ok())
        .expect("shortfall");
    assert!((told - short).abs() < 0.002, "{told} {short}");
    assert_eq!(r.findings.len(), 1);
    assert!(text.contains(&format!("route: {}\n", r.findings[0])));
    assert_eq!(own_drc(&r.out, None), Ok(()));
}

/// The project of `usb` for the nets `a` and `b` instead of USB_P and USB_N.
fn renamed(d: &Dir, a: &str, b: &str, pattern: &str) -> std::path::PathBuf {
    let board = d.copy("usb.kicad_pcb");
    let change = |file: &Path, text: &dyn Fn(String) -> String| {
        let old = std::fs::read_to_string(file).expect("read");
        std::fs::write(file, text(old)).expect("write");
    };
    change(&board, &|t| t.replace("USB_P", a).replace("USB_N", b));
    let project = board.with_extension("kicad_pro");
    change(&project, &|t| t.replace("USB_*", pattern));
    board
}

/// Widths of the tracks of `net`.
fn widths(board: &Path, net: &str) -> Vec<f64> {
    let of_net = segments(board).into_iter().filter(|s| s.2 == net);
    of_net.map(|s| s.1).collect()
}

/// `BAT+` and `BAT-` have the names of a pair, but a class with wide tracks.
#[test]
fn supply_nets_keep_the_track_width_of_their_class() {
    let d = Dir::new("108-supply");
    let board = d.copy("bus.kicad_pcb");
    let text = std::fs::read_to_string(&board).expect("board");
    let text = text
        .replace("\"D0\"", "\"BAT+\"")
        .replace("\"D1\"", "\"BAT-\"");
    d.write("bus.kicad_pcb", &text);
    let class = |width: f64| {
        format!(
            "{{\"net_settings\": {{\"classes\": [{{\"name\": \"Default\", \"track_width\": {width}, \"diff_pair_width\": 0.2}}]}}}}"
        )
    };
    d.write("bus.kicad_pro", &class(1.0));
    let (r, text) = route_text(&Options::new(&board));
    let r = r.expect("route");
    assert_eq!((r.exit, r.findings.len()), (EXIT_OK, 0), "{text}");
    assert_eq!(r.json["pairs"], serde_json::json!([]));
    for net in ["BAT+", "BAT-", "D2"] {
        let w = widths(&r.out, net);
        assert!(!w.is_empty() && w.iter().all(|w| *w == 1.0), "{net}: {w:?}");
    }
    let warning = "route: warning: 'BAT+' and 'BAT-' are not routed as a pair: the pair width of their class is less than half of its track width\n";
    assert_eq!(text.matches(warning).count(), 1, "{text}");
    // Up to twice the width they are a pair.
    d.write("bus.kicad_pro", &class(0.4));
    let r = route(&Options::new(&board)).expect("route");
    assert_eq!(
        r.json["pairs"][0]["nets"],
        serde_json::json!(["BAT+", "BAT-"])
    );
    assert!(widths(&r.out, "BAT+").iter().all(|w| *w == 0.2));
}

/// No room for a coupled section: both nets get tracks of their class.
#[test]
fn a_pair_without_room_is_routed_with_the_width_of_its_class() {
    let d = Dir::new("108-no-room");
    let board = d.copy("usb.kicad_pcb");
    let project = board.with_extension("kicad_pro");
    let text = std::fs::read_to_string(&project).expect("project");
    let text = text.replace("\"diff_pair_gap\": 0.15", "\"diff_pair_gap\": 30");
    std::fs::write(
        &project,
        text.replace("\"track_width\": 0.2", "\"track_width\": 0.25"),
    )
    .expect("write");
    let r = route(&Options::new(&board)).expect("route");
    assert_eq!(r.exit, EXIT_OK);
    assert_eq!(r.json["pairs"][0]["coupled_mm"], 0.0);
    assert!(r.findings[0].starts_with("pair_uncoupled: USB_P, USB_N: "));
    assert!(widths(&r.out, "USB_P").iter().all(|w| *w == 0.25));
}

/// Pads of the pair behind a wall on F.Cu: the section is on B.Cu, vias join it.
#[test]
fn a_pair_changes_the_layer_in_front_of_a_wall() {
    let d = Dir::new("108-wall");
    let (r, text) = with(&d, "usb_wall.kicad_pcb", "");
    assert_eq!((r.exit, r.vias >= 4), (EXIT_OK, true), "{text}");
    assert_eq!(own_drc(&r.out, None), Ok(()));
    let pair = &r.json["pairs"][0];
    assert!(pair["coupled_mm"].as_f64() > Some(20.0), "{pair}");
    let on_back = tracks(&r.out, "USB_P").iter().any(|t| t.2 == "B.Cu");
    assert!(on_back);
}

/// KiCad knows pairs only by their names, and its custom rules win over the gap of the class.
#[test]
fn the_gap_is_at_least_the_clearance_that_kicad_checks() {
    for (names, pattern, rule, apart) in [
        (["CAN_H", "CAN_L"], "CAN_*", "", 0.4),
        (
            ["USB_P", "USB_N"],
            "USB_*",
            "(version 1)\n(rule wide (constraint clearance (min 0.25mm)))\n",
            0.45,
        ),
    ] {
        let d = Dir::new("108-gap");
        let board = renamed(&d, names[0], names[1], pattern);
        if !rule.is_empty() {
            d.write("usb.kicad_dru", rule);
        }
        d.write(
            "lohuwika-layout.toml",
            &format!("[route.pairs]\nnets = [{names:?}]\nmax_uncoupled_mm = 4\n"),
        );
        let (r, text) = route_text(&Options::new(&board));
        let r = r.expect("route");
        assert_eq!(r.exit, EXIT_OK, "{text}");
        assert!(uncoupled(&r.out, names[0], names[1], apart) < 4.0);
    }
}

/// Two nets that cross on the only layer: the way around the other net is 40 mm longer, so the
/// second one goes through the first one until both are routed again.
#[test]
fn two_nets_of_the_order_solve_their_conflict() {
    let d = Dir::new("108-cross");
    let board = d.copy("bus.kicad_pcb");
    let mut text = std::fs::read_to_string(&board).expect("board");
    for (from, to) in [
        ("(at 5 5)", "(at 5 15.5)"),
        ("(at 45 5)", "(at 45 15.5)"),
        ("(at 5 8)", "(at 25 5)"),
        ("(at 43.5 8)", "(at 25 26)"),
    ] {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text = text.replace(from, to);
    }
    std::fs::write(&board, text).expect("write");
    let config = "[route]\norder = [\"D0\", \"D1\"]\n[route.layers]\n\"B.Cu\" = \"blocked\"\n";
    d.write("lohuwika-layout.toml", config);
    let mut o = Options::new(&board);
    o.nets = Some(vec!["D0".to_owned(), "D1".to_owned()]);
    let (r, text) = route_text(&o);
    let r = r.expect("route");
    assert!(text.contains("route: pass 1: 2 conflicts"), "{text}");
    assert_eq!(r.exit, EXIT_OK, "{text}");
}

/// Nets that are not in `--nets` count in their group with the length they have.
#[test]
fn a_group_counts_nets_that_are_not_routed_now() {
    let d = Dir::new("108-part");
    let mut o = Options::new(d.copy("bus.kicad_pcb"));
    o.out = Some(d.path().join("first.kicad_pcb"));
    o.nets = Some(vec!["D0".to_owned()]);
    route(&o).expect("first");
    let config = "[[route.match]]\nnets = [\"D0\", \"D4\", \"D5\"]\ntolerance_mm = 0.2\n";
    d.write("lohuwika-layout.toml", config);
    let mut next = Options::new(d.path().join("first.kicad_pcb"));
    next.nets = Some(vec!["D4".to_owned()]);
    let r = route(&next).expect("second");
    assert_eq!((r.exit, r.findings.len()), (EXIT_OK, 0));
    assert!((length(&r.out, "D0") - length(&r.out, "D4")).abs() <= 0.2);
    assert_eq!(
        r.json["matches"][0]["nets"].as_array().map(Vec::len),
        Some(2)
    );
}

/// Serpentines never go into the coupled section of a pair.
#[test]
fn matching_does_not_part_a_pair() {
    let d = Dir::new("108-both");
    let config = "[[route.match]]\nnets = [\"USB_P\", \"USB_N\"]\ntolerance_mm = 0.001\n";
    let (r, _) = with(&d, "usb.kicad_pcb", config);
    assert!(r.findings[0].starts_with("match_failed: USB_P,USB_N: "));
    assert_eq!((r.exit, r.findings.len()), (EXIT_UNROUTED, 1));
    assert!(uncoupled(&r.out, "USB_P", "USB_N", 0.35) <= 2.0);
}

/// A locked track across the board, which the nets have to go around.
const FIXED: &str = "\t(segment (start 26.5 12.5) (end 29 9.5) (width 0.3) (locked yes) (layer \"F.Cu\") (net \"OUT\") (uuid \"00000000-0000-4000-8000-000000000108\"))\n";

fn with_fixed(d: &Dir) -> std::path::PathBuf {
    let board = d.copy("small.kicad_pcb");
    let text = std::fs::read_to_string(&board).expect("board");
    let end = text.rfind(')').expect("end");
    d.write("small.kicad_pcb", &format!("{}{FIXED})\n", &text[..end]))
}

#[test]
fn c5_c9_fixed_tracks_stay_and_the_order_of_the_config_counts() {
    let mut boards = Vec::new();
    for order in ["", "[\"FB\", \"EN\"]", "[\"EN\", \"FB\", \"VCC\"]"] {
        let d = Dir::new("108-c9");
        let o = Options::new(with_fixed(&d));
        if !order.is_empty() {
            d.write(
                "lohuwika-layout.toml",
                &format!("[route]\norder = {order}\n"),
            );
        }
        let (r, text) = route_text(&o);
        let r = r.expect("route");
        assert_eq!(r.exit, EXIT_OK, "{text}");
        assert_eq!(own_drc(&r.out, None), Ok(()));
        let line = text.lines().find(|l| l.starts_with("route: order: "));
        let want = order.replace(['[', ']', '"'], "");
        assert_eq!(
            line.map(|l| &l[14..]),
            (!want.is_empty()).then_some(&want[..])
        );
        let out = std::fs::read_to_string(&r.out).expect("output");
        assert!(out.contains(FIXED), "the fixed track changed");
        boards.push(tracks(&r.out, "VCC"));
    }
    assert_ne!(boards[0], boards[2], "the order changes nothing");
}

/// The first net of the order gets the same route as alone on the board.
#[test]
fn the_first_net_of_the_order_does_not_go_around_others() {
    let d = Dir::new("108-first");
    let mut o = Options::new(d.copy("dense.kicad_pcb"));
    d.write("lohuwika-layout.toml", "[route]\norder = [\"VCC\"]\n");
    o.nets = Some(vec!["VCC".to_owned()]);
    let alone = tracks(&route(&o).expect("alone").out, "VCC");
    o.nets = None;
    let all = route(&o).expect("all");
    assert_eq!(all.exit, EXIT_OK);
    assert_eq!(tracks(&all.out, "VCC"), alone);
}

#[test]
fn bad_config_of_the_extensions_is_e1367() {
    let group = "[[route.match]]\nnets = [\"D0\", \"D1\"]\n";
    for (config, line, text) in [
        (
            "[route]\norder = \"D0\"\n",
            2,
            "route.order must be a list of different net names",
        ),
        (
            "[route]\norder = [\"D0\", \"D0\"]\n",
            2,
            "route.order must be a list of different net names",
        ),
        (
            "[route.pairs]\nby_name = 1\n",
            2,
            "route.pairs.by_name must be true or false",
        ),
        (
            "[route.pairs]\nmax_uncoupled_mm = -1\n",
            2,
            "route.pairs.max_uncoupled_mm must be a number ≥ 0 and ≤ 100 mm",
        ),
        (
            "[route.pairs]\nnets = [[\"D0\"]]\n",
            2,
            "route.pairs.nets must be a list of [\"positive\", \"negative\"]",
        ),
        (
            "[route.pairs]\nnets = [[\"D0\", \"D1\"], [\"D1\", \"D2\"]]\n",
            2,
            "route.pairs.nets: 'D1' or 'D2' is in two pairs",
        ),
        (
            "[route.pairs]\ngap = 1\n",
            2,
            "unknown key 'route.pairs.gap'",
        ),
        (
            group,
            1,
            "[[route.match]] needs nets (two or more) and tolerance_mm",
        ),
        (
            "[[route.match]]\ntolerance_mm = 0\n",
            2,
            "route.match.tolerance_mm must be a number > 0 and ≤ 100 mm",
        ),
        (
            "[[route.match]]\nlength = 0\n",
            2,
            "unknown key 'route.match.length'",
        ),
    ] {
        let d = Dir::new("108-bad");
        let o = Options::new(d.copy("bus.kicad_pcb"));
        let file = d.write("lohuwika-layout.toml", config);
        let e = route(&o).expect_err(config).to_string();
        assert_eq!(
            e,
            format!(
                "error E1367: invalid config {}:{line}: {text}",
                file.display()
            )
        );
        assert!(!o.out_path().exists());
    }
    let d = Dir::new("108-net");
    let o = Options::new(d.copy("bus.kicad_pcb"));
    let file = d.write("lohuwika-layout.toml", "[route]\norder = [\"D9\"]\n");
    let e = route(&o).expect_err("net").to_string();
    assert_eq!(
        e,
        format!(
            "error E1367: invalid config {}: unknown net 'D9'",
            file.display()
        )
    );
}

/// Boards without pairs, groups and order get the same tracks as before LoHuWiKa#108.
#[test]
fn a_config_without_the_new_parts_changes_nothing() {
    let d = Dir::new("108-same");
    let (a, _) = with(&d, "four.kicad_pcb", PLANES);
    let before = segments(&a.out);
    let more = format!("{PLANES}[route.pairs]\nmax_uncoupled_mm = 1\n");
    let (b, _) = with(&d, "four.kicad_pcb", &more);
    assert_eq!(segments(&b.out), before);
}
