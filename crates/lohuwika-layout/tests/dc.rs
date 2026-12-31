// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#036: DC current distribution in the copper (eval C1 to C9 and edge cases).

mod common;

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{error, fixture, json, Dir};
use lohuwika_layout::board::{self, Board, Footprint, Layer, Pad, Side, Track, Via};
use lohuwika_layout::config::{self, DcConfig};
use lohuwika_layout::dc::{self, Solution};
use lohuwika_layout::geom::BBox;
use lohuwika_layout::Options;

/// ρ at 20 °C as in eval C1 (1 / 5.96e7 S/m).
const RHO: f64 = 1.678e-8;

const STRIP: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
                     [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";

const FAN: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 10.0\n\n\
    [[dc_sink]]\nname = \"out1\"\npad = \"J2.1\"\n\n\
    [[dc_sink]]\nname = \"out2\"\npad = \"J3.1\"\n\n\
    [[dc_sink]]\nname = \"out3\"\npad = \"J4.1\"\n\n\
    [[dc_sink]]\nname = \"out4\"\npad = \"J5.1\"\n";

/// Config text as `DcConfig` (through the real config reader).
fn cfg(dir: &Dir, board: &Path, text: &str) -> DcConfig {
    let p = dir.write("lohuwika-layout.toml", text);
    config::load(Some(&p), board).expect("config").dc
}

/// Number of the scratch directory of each `solve` call: tests run in parallel.
static RUNS: AtomicUsize = AtomicUsize::new(0);

fn solve(board_name: &str, text: &str) -> Solution {
    let dir = Dir::new(&format!(
        "dc-solve-{}",
        RUNS.fetch_add(1, Ordering::Relaxed)
    ));
    let path = fixture(board_name);
    let (b, _) = board::read(&path).expect("board");
    dc::solve(&b, &cfg(&dir, &path, text), None).expect("dc solve")
}

fn port(s: &Solution, name: &str) -> (f64, f64) {
    let p = s.ports.iter().find(|p| p.name == name).expect("port");
    (p.current_a, p.voltage_v)
}

/// Strip resistance from a run with 1 A.
fn strip_r(s: &Solution) -> f64 {
    let (i, v_in) = port(s, "in");
    let (_, v_out) = port(s, "out");
    (v_in - v_out) / i
}

/// `ρ·L/(W·t)` within 1 % (R5).
fn within_1_percent(r: f64, l_mm: f64, w_mm: f64, t_mm: f64) -> bool {
    let expected = RHO * l_mm * 1e-3 / (w_mm * 1e-3 * t_mm * 1e-3);
    ((r - expected) / expected).abs() < 0.01
}

#[test]
fn c1_strip_resistance_equals_rho_l_over_wt() {
    let s = solve("strip.kicad_pcb", STRIP);
    let r = strip_r(&s);
    assert!(within_1_percent(r, 50.0, 5.0, 0.035), "R = {r}");
    assert!((r - 4.794e-3).abs() < 4.794e-5, "R = {r}");
    // Also at grid_mm = W / 10.
    let coarse = solve(
        "strip.kicad_pcb",
        &format!("[dc]\ngrid_mm = 0.5\n\n{STRIP}"),
    );
    assert!(within_1_percent(strip_r(&coarse), 50.0, 5.0, 0.035));
}

#[test]
fn c2_copper_thickness_is_used() {
    // Same strip with 70 um copper: the 35 um expectation must fail, the 70 um one pass.
    let dir = Dir::new("dc-c2");
    let path = fixture("strip.kicad_pcb");
    let (mut b, _) = board::read(&path).expect("board");
    for l in b.layers.iter_mut().filter(|l| l.is_copper()) {
        l.thickness_mm = Some(0.070);
    }
    let s = dc::solve(&b, &cfg(&dir, &path, STRIP), None).expect("solve");
    let r = strip_r(&s);
    assert!(!within_1_percent(r, 50.0, 5.0, 0.035), "R = {r}");
    assert!(within_1_percent(r, 50.0, 5.0, 0.070), "R = {r}");
}

#[test]
fn c3_current_is_conserved() {
    for (b, text) in [
        ("strip.kicad_pcb", STRIP),
        ("fan_sym.kicad_pcb", FAN),
        ("fan_asym.kicad_pcb", FAN),
    ] {
        let s = solve(b, text);
        assert!(s.conservation_error < 1e-9, "{b}: {}", s.conservation_error);
        let sum: f64 = s
            .ports
            .iter()
            .filter(|p| !p.source)
            .map(|p| p.current_a)
            .sum();
        let into: f64 = s
            .ports
            .iter()
            .filter(|p| p.source)
            .map(|p| p.current_a)
            .sum();
        assert!((sum - into).abs() < 1e-9 * into, "{b}: {sum} vs {into}");
    }
}

#[test]
fn c4_symmetric_fan_splits_evenly() {
    let s = solve("fan_sym.kicad_pcb", FAN);
    for k in 1..=4 {
        let (i, _) = port(&s, &format!("out{k}"));
        assert!((i - 2.5).abs() < 2.5e-3, "out{k}: {i}");
    }
}

#[test]
fn c5_input_near_branch_1_feeds_branch_1_most() {
    let s = solve("fan_asym.kicad_pcb", FAN);
    let i: Vec<f64> = (1..=4).map(|k| port(&s, &format!("out{k}")).0).collect();
    assert!(i[0] > 2.5, "{i:?}");
    assert!(i[1..].iter().all(|x| *x < i[0]), "{i:?}");
    assert!((i.iter().sum::<f64>() - 10.0).abs() < 1e-8, "{i:?}");
    // Branches 2 and 4 are mirror images.
    assert!((i[1] - i[3]).abs() < 1e-3 * i[1], "{i:?}");
}

#[test]
fn c6_uniform_120_c_raises_r_by_1_393() {
    let cold = strip_r(&solve("strip.kicad_pcb", STRIP));
    let hot_cfg = format!("[dc]\ntemperature_c = 120\n\n{STRIP}");
    let hot = strip_r(&solve("strip.kicad_pcb", &hot_cfg));
    assert!((hot / cold - 1.393).abs() < 1.393e-3, "{}", hot / cold);
}

#[test]
fn r4_temperature_field_through_the_api() {
    let dir = Dir::new("dc-r4");
    let path = fixture("strip.kicad_pcb");
    let (b, _) = board::read(&path).expect("board");
    let c = cfg(&dir, &path, STRIP);
    let grid = dc::grid(&b, &c).expect("grid");
    let uniform = vec![120.0; grid.cells()];
    let a = dc::solve(&b, &c, Some(&uniform)).expect("solve");
    let mut c120 = c.clone();
    c120.temperature_c = 120.0;
    let bb = dc::solve(&b, &c120, None).expect("solve");
    assert_eq!(strip_r(&a), strip_r(&bb));
    // Left half hot: R between cold and hot.
    let half: Vec<f64> = (0..grid.cells())
        .map(|k| {
            if grid.split(k).1 < grid.nx / 2 {
                120.0
            } else {
                20.0
            }
        })
        .collect();
    let h = strip_r(&dc::solve(&b, &c, Some(&half)).expect("solve"));
    let cold = strip_r(&dc::solve(&b, &c, None).expect("solve"));
    assert!(cold < h && h < strip_r(&a), "{cold} {h}");
    // Wrong size of the field.
    let e = dc::solve(&b, &c, Some(&[20.0])).expect_err("size");
    assert_eq!(e.code, "E0903");
}

fn dc_opts(dir: &Dir, board: &str, text: &str) -> Options {
    let b = dir.copy(board);
    dir.write("lohuwika-layout.toml", text);
    let mut o = Options::new("dc", b);
    o.json = true;
    o
}

#[test]
fn c7_same_input_gives_identical_json() {
    let dir = Dir::new("dc-c7");
    let o = dc_opts(&dir, "fan_sym.kicad_pcb", FAN);
    let a = lohuwika_layout::run(&o).expect("run").stdout;
    let b = lohuwika_layout::run(&o).expect("run").stdout;
    assert_eq!(a, b);
    let v: serde_json::Value = serde_json::from_str(&a).expect("json");
    assert_eq!(v["tool"], "dc");
    assert_eq!(v["results"]["sinks"].as_array().map(Vec::len), Some(4));
}

#[test]
fn c8_source_without_sink_is_e0900() {
    // two_layer_small: VCC and GND are separate nets.
    let dir = Dir::new("dc-c8");
    let text = "[[dc_source]]\nname = \"in\"\npad = \"U1.8\"\ncurrent = 1.0\n\n\
                [[dc_sink]]\nname = \"gnd\"\npad = \"R2.2\"\n";
    let e = error(&dc_opts(&dir, "two_layer_small.kicad_pcb", text));
    assert_eq!(
        e.to_string(),
        "error E0900: no path from source 'in' to any sink"
    );
    assert_eq!(e.exit, 1);
}

#[test]
fn c9_too_fine_grid_is_e0901() {
    let dir = Dir::new("dc-c9");
    let e = error(&dc_opts(
        &dir,
        "strip.kicad_pcb",
        &format!("[dc]\ngrid_mm = 0.0001\n\n{STRIP}"),
    ));
    assert_eq!(
        e.to_string(),
        "error E0901: grid has 120000000000 cells; raise grid_mm"
    );
}

#[test]
fn e0902_solver_limit() {
    let dir = Dir::new("dc-e0902");
    let o = dc_opts(
        &dir,
        "fan_sym.kicad_pcb",
        &format!("[dc]\nmax_iterations = 2\n\n{FAN}"),
    );
    let png = dir.path().join("out.png");
    let mut o = o;
    o.png = Some(png.clone());
    let e = error(&o);
    assert_eq!(e.code, "E0902");
    assert!(
        e.message.starts_with("solver did not converge (residual "),
        "{e}"
    );
    assert!(!png.exists(), "no output file after E0902");
}

#[test]
fn e0903_setup_errors() {
    let dir = Dir::new("dc-e0903");
    let only_source = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n";
    let only_sink = "[[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";
    assert_eq!(
        error(&dc_opts(&dir, "strip.kicad_pcb", only_sink)).to_string(),
        "error E0903: dc needs at least one [[dc_source]] in the config"
    );
    // Eval C8 literally: the sink removed.
    let e = error(&dc_opts(&dir, "strip.kicad_pcb", only_source));
    assert_eq!(
        e.to_string(),
        "error E0900: no path from source 'in' to any sink"
    );
    assert_eq!(e.exit, 1);
    let same = format!("{STRIP}\n[[dc_sink]]\nname = \"again\"\npad = \"J2.1\"\n");
    assert_eq!(
        error(&dc_opts(&dir, "strip.kicad_pcb", &same)).to_string(),
        "error E0903: 'out' and 'again' use the same copper"
    );
    let empty_area = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
        [[dc_sink]]\nname = \"out\"\nlayer = \"B.Cu\"\nfrom = [50, 0]\nto = [60, 10]\n";
    assert_eq!(
        error(&dc_opts(&dir, "strip.kicad_pcb", empty_area)).to_string(),
        "error E0903: 'out' touches no copper (area on B.Cu)"
    );
}

#[test]
fn config_errors_name_file_and_line() {
    let dir = Dir::new("dc-cfg");
    let e = error(&dc_opts(&dir, "strip.kicad_pcb", "[dc]\ncolour = 1\n"));
    assert_eq!(e.code, "E0702");
    assert!(e.message.ends_with("lohuwika-layout.toml:2"), "{e}");
    let both = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\nvoltage = 5.0\n";
    let e = error(&dc_opts(&dir, "strip.kicad_pcb", both));
    assert_eq!(e.code, "E0705");
    assert!(
        e.message
            .ends_with(":1: dc_source 'in' needs either 'current' or 'voltage'"),
        "{e}"
    );
    let bad_pad = STRIP.replace("J2.1", "J9.1");
    assert_eq!(
        error(&dc_opts(&dir, "strip.kicad_pcb", &bad_pad)).to_string(),
        "error E0703: unknown pad 'J9.1'"
    );
    let bad_layer = "[[dc_source]]\nname = \"in\"\nlayer = \"In7.Cu\"\nfrom = [0, 0]\nto = [1, 1]\ncurrent = 1.0\n\n\
        [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";
    assert_eq!(
        error(&dc_opts(&dir, "strip.kicad_pcb", bad_layer)).to_string(),
        "error E0703: unknown layer 'In7.Cu'"
    );
    let grid = format!("[dc]\ngrid_mm = 0\n\n{STRIP}");
    assert_eq!(
        error(&dc_opts(&dir, "strip.kicad_pcb", &grid)).code,
        "E0705"
    );
}

#[test]
fn area_source_resistive_sink_and_element() {
    // Area source over the left pad end of the strip: same as the pad (pad cells are not
    // taken; the area holds the strip cells left of x = 6).
    let area = "[[dc_source]]\nname = \"in\"\nlayer = \"F.Cu\"\nfrom = [5, 0]\nto = [6, 10]\ncurrent = 1.0\n\n\
        [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";
    let r = strip_r(&solve("strip.kicad_pcb", area));
    assert!(within_1_percent(r, 49.0, 5.0, 0.035), "R = {r}");
    // Sink through 1 ohm to 0 V: J2 sits at 1 V.
    let tied = STRIP.replace("pad = \"J2.1\"\n", "pad = \"J2.1\"\nresistance = 1.0\n");
    let s = solve("strip.kicad_pcb", &tied);
    let (i, v) = port(&s, "out");
    assert!((i - 1.0).abs() < 1e-9 && (v - 1.0).abs() < 1e-9, "{i} {v}");
    // A 1 mOhm part parallel to the 4.794 mOhm strip takes 4.794 / 5.794 of the current.
    let part = format!(
        "{STRIP}\n[[dc_element]]\nname = \"R1\"\npads = [\"J1.1\", \"J2.1\"]\nresistance = 0.001\n"
    );
    let s = solve("strip.kicad_pcb", &part);
    let e = &s.elements[0];
    let r_strip = 4.7939e-3;
    let want = r_strip / (r_strip + 1e-3);
    assert!((e.current_a - want).abs() < 1e-3, "{}", e.current_a);
    assert!((e.loss_w - e.current_a * e.current_a * 1e-3).abs() < 1e-12);
}

/// Two-layer board: strip on F.Cu from J1 to a via, strip on B.Cu from the via to J2.
fn via_board(with_via: bool) -> Board {
    let layer = |n: &str| Layer {
        name: n.into(),
        kind: "signal".into(),
        thickness_mm: None,
    };
    let pad = |r: &str, x: f64, l: &str| Footprint {
        reference: r.into(),
        value: String::new(),
        lib_id: String::new(),
        net_ties: Vec::new(),
        pos: (x, 5.0),
        rotation: 0.0,
        side: Side::Front,
        pads: vec![Pad {
            number: "1".into(),
            net: Some("S".into()),
            kind: "smd".into(),
            shape: "rect".into(),
            size: (5.0, 5.0),
            pos: (x, 5.0),
            rotation: 0.0,
            layers: vec![l.into()],
            drill: None,
        }],
    };
    let track = |a: f64, b: f64, l: &str| Track {
        start: (a, 5.0),
        end: (b, 5.0),
        mid: None,
        width: 5.0,
        layer: l.into(),
        net: Some("S".into()),
    };
    let mut outline = BBox::of((0.0, 0.0));
    outline.add((30.0, 10.0));
    Board {
        stackup: Vec::new(),
        version: 20_260_206,
        layers: vec![layer("F.Cu"), layer("B.Cu")],
        thickness_mm: Some(1.6),
        footprints: vec![pad("J1", 2.5, "F.Cu"), pad("J2", 27.5, "B.Cu")],
        tracks: vec![track(2.5, 15.0, "F.Cu"), track(15.0, 27.5, "B.Cu")],
        vias: if with_via {
            vec![Via {
                pos: (15.0, 5.0),
                size: 0.6,
                drill: 0.3,
                layers: vec!["F.Cu".into(), "B.Cu".into()],
                net: Some("S".into()),
            }]
        } else {
            Vec::new()
        },
        zones: Vec::new(),
        outline: Some(outline),
    }
}

/// 1 A from pad J1 to pad J2 at 0 V.
fn one_amp() -> DcConfig {
    DcConfig {
        sources: vec![config::DcPort {
            name: "in".into(),
            place: config::DcPlace::Pad("J1.1".into()),
            current: Some(1.0),
            voltage: None,
            resistance: None,
            line: 1,
        }],
        sinks: vec![config::DcPort {
            name: "out".into(),
            place: config::DcPlace::Pad("J2.1".into()),
            current: None,
            voltage: Some(0.0),
            resistance: None,
            line: 5,
        }],
        ..DcConfig::default()
    }
}

#[test]
fn via_joins_layers_with_its_barrel_resistance() {
    // R = rho h / (pi (ro^2 - ri^2)), ro = 0.15 mm, ri = 0.125 mm, h = 1.6 mm.
    let r = dc::via_resistance(0.3, 25.0, 1.6, 20.0);
    assert!((r - 1.24295e-3).abs() < 1e-8, "{r}");
    let hot = dc::via_resistance(0.3, 25.0, 1.6, 120.0);
    assert!((hot / r - 1.393).abs() < 1e-12);
    let solid = dc::via_resistance(0.04, 25.0, 1.6, 20.0);
    let area = std::f64::consts::PI * 0.02e-3 * 0.02e-3;
    assert!((solid - 1.6e-3 / (dc::SIGMA_20 * area)).abs() < 1e-12);

    let c = one_amp();
    let s = dc::solve(&via_board(true), &c, None).expect("solve");
    let (_, v) = port(&s, "in");
    // Two 10 mm strips (0.959 mOhm each) plus the barrel, plus spreading at the via.
    assert!(v > 2.0 * 0.9588e-3 + r, "{v}");
    assert!(v < 2.0 * 0.9588e-3 + r + 5e-3, "{v}");
    assert!(s.conservation_error < 1e-9);
    let e = dc::solve(&via_board(false), &c, None).expect_err("no via");
    assert_eq!(
        e.to_string(),
        "error E0900: no path from source 'in' to any sink"
    );
}

/// Strip 200 mm x 5 mm on B.Cu to J2, J1 on F.Cu above its start, vias at `x` for each `y`,
/// F.Cu track from J1 to the vias.
fn pad_via_strip(x: f64, ys: &[f64]) -> Board {
    let mut b = via_board(false);
    let mut outline = BBox::of((0.0, 0.0));
    outline.add((200.0, 10.0));
    b.outline = Some(outline);
    b.footprints[1].pos.0 = 197.5;
    b.footprints[1].pads[0].pos.0 = 197.5;
    b.tracks[0].end.0 = x;
    b.tracks[1].start.0 = 2.5;
    b.tracks[1].end.0 = 197.5;
    b.vias = ys
        .iter()
        .map(|y| Via {
            pos: (x, *y),
            size: 0.6,
            drill: 0.3,
            layers: vec!["F.Cu".into(), "B.Cu".into()],
            net: Some("S".into()),
        })
        .collect();
    b
}

/// Four vias across the 5 mm width.
const ACROSS: [f64; 4] = [3.125, 4.375, 5.625, 6.875];

// LoHuWiKa#090 C1, C2, C3.
#[test]
fn vias_inside_a_pad_join_the_layers() {
    let one = dc::solve(&pad_via_strip(2.5, &[5.0]), &one_amp(), None).expect("solve");
    assert!(
        (one.via_current[0] - 1.0).abs() < 1e-9,
        "{:?}",
        one.via_current
    );
    assert!((port(&one, "out").0 - 1.0).abs() < 1e-9);
    assert!(one.conservation_error < 1e-9 && one.warnings.is_empty());

    let four = dc::solve(&pad_via_strip(4.5, &ACROSS), &one_amp(), None).expect("solve");
    assert_eq!(four.via_current.len(), 4);
    assert!(
        four.via_current.iter().all(|i| *i > 0.1),
        "{:?}",
        four.via_current
    );
    assert!((four.via_current.iter().sum::<f64>() - 1.0).abs() < 1e-9);

    let e = dc::solve(&pad_via_strip(2.5, &[]), &one_amp(), None).expect_err("no via");
    assert_eq!(
        e.to_string(),
        "error E0900: no path from source 'in' to any sink"
    );
}

// LoHuWiKa#090 C3, C7: `hotspots.vias` of the tool `field`.
#[test]
fn field_lists_the_vias_inside_a_pad() {
    let listed = |b: &Board| -> Vec<f64> {
        let s = dc::solve(b, &one_amp(), None).expect("solve");
        let limit = config::FieldConfig {
            via_limit_a: 1e-6,
            ..config::FieldConfig::default()
        };
        let f = lohuwika_layout::field::analyse(b, &s, &limit).expect("field");
        f.vias.iter().map(|v| v.current_a).collect()
    };
    let i = listed(&pad_via_strip(4.5, &ACROSS));
    assert_eq!(i.len(), 4);
    assert!((i.iter().sum::<f64>() - 1.0).abs() < 1e-9, "{i:?}");

    let mut flat = pad_via_strip(2.5, &[]);
    flat.tracks[1].layer = "F.Cu".into();
    flat.footprints[1].pads[0].layers = vec!["F.Cu".into()];
    assert!(listed(&flat).is_empty());
}

// LoHuWiKa#090 C6: vias at the edge of J1 (right edge x = 5 mm), inside and just outside.
#[test]
fn via_in_pad_equals_a_via_just_outside() {
    let drop = |x: f64| {
        let s = dc::solve(&pad_via_strip(x, &ACROSS), &one_amp(), None).expect("solve");
        port(&s, "in").1
    };
    let (inside, outside) = (drop(4.6), drop(5.4));
    // 190 mm of strip, 18.2 mOhm, is the larger part of both.
    assert!(inside > 18e-3, "{inside}");
    assert!((inside / outside - 1.0).abs() < 0.01, "{inside} {outside}");
}

// LoHuWiKa#090 edge cases: a pad of another net does not take the via, a pad on both layers
// joins them itself.
#[test]
fn via_in_a_pad_of_another_net_or_on_both_layers() {
    let mut b = pad_via_strip(2.5, &[5.0]);
    b.vias[0].net = Some("T".into());
    let e = dc::solve(&b, &one_amp(), None).expect_err("other net");
    assert_eq!(e.code, "E0900");

    let mut b = pad_via_strip(2.5, &[5.0]);
    b.footprints[0].pads[0].layers = vec!["*.Cu".into()];
    let s = dc::solve(&b, &one_amp(), None).expect("solve");
    assert_eq!(s.via_current, [0.0]);
    assert!((port(&s, "out").0 - 1.0).abs() < 1e-9);
}

// LoHuWiKa#090 C4, C5.
#[test]
fn a_cell_of_three_nets_counts_once() {
    let warnings = |nets: &[&str]| {
        let mut b = via_board(true);
        // Tracks of one cell on the same place, away from the others.
        for n in nets {
            b.tracks.push(Track {
                start: (25.0, 1.0),
                end: (25.0, 1.0),
                mid: None,
                width: 0.01,
                layer: "F.Cu".into(),
                net: Some((*n).into()),
            });
        }
        dc::solve(&b, &one_amp(), None).expect("solve").warnings
    };
    let two_nets = |w: &[String]| {
        w.iter()
            .filter(|w| w.contains("two nets"))
            .cloned()
            .collect::<Vec<_>>()
    };
    let text = "1 cells have copper of two nets; lower grid_mm";
    assert_eq!(two_nets(&warnings(&["A", "B", "C"])), [text]);
    assert_eq!(two_nets(&warnings(&["A", "B", "A"])), [text]);
    assert_eq!(two_nets(&warnings(&["A", "A"])), Vec::<String>::new());
}

#[test]
fn loss_file_and_png() {
    let dir = Dir::new("dc-files");
    let mut o = dc_opts(&dir, "strip.kicad_pcb", STRIP);
    let loss = dir.path().join("strip.loss");
    let png = dir.path().join("strip.png");
    o.loss_out = Some(loss.clone());
    o.png = Some(png.clone());
    let v = json(&o);
    let bytes = std::fs::read(&loss).expect("loss file");
    let nl = bytes.iter().position(|b| *b == b'\n').expect("header line");
    let header: serde_json::Value = serde_json::from_slice(&bytes[..nl]).expect("header");
    assert_eq!(header["format"], "lohuwika-dc-loss");
    assert_eq!(header["order"], "layer,y,x");
    let cells = header["cells"].as_u64().expect("cells") as usize;
    assert_eq!(cells, 240 * 40 * 2);
    assert_eq!(bytes.len() - nl - 1, cells * 8);
    let total: f64 = bytes[nl + 1..]
        .chunks(8)
        .map(|c| f64::from_le_bytes(c.try_into().expect("8 bytes")))
        .sum();
    let reported = v["results"]["copper_loss_mw"].as_f64().expect("loss") / 1e3;
    assert!((total - reported).abs() < 1e-7, "{total} vs {reported}");
    // I^2 R of 1 A through 4.794 mOhm.
    assert!((total - 4.7939e-3).abs() < 1e-6, "{total}");
    let img = std::fs::read(&png).expect("png");
    assert_eq!(&img[1..4], b"PNG");
    assert_eq!(&img[16..24], &[0, 0, 0, 240, 0, 0, 0, 84]);
}

#[test]
fn png_and_loss_out_need_the_dc_tool() {
    let dir = Dir::new("dc-usage");
    let b = dir.copy("strip.kicad_pcb");
    let mut o = Options::new("info", b);
    o.png = Some(dir.path().join("x.png"));
    let e = error(&o);
    assert_eq!(e.code, "E0706");
    assert_eq!(e.exit, 2);
}

#[test]
fn uniform_strip_has_uniform_density() {
    // 1 A through 5 mm x 35 um: 5.7143 A/mm2 in every strip cell.
    let s = solve("strip.kicad_pcb", STRIP);
    assert!(
        (s.max_density.0 - 1.0 / (5.0 * 0.035)).abs() < 1e-6,
        "{:?}",
        s.max_density
    );
    assert_eq!(s.max_density.1, "F.Cu");
}

#[test]
fn loss_file_that_cannot_be_written_is_e0904() {
    // Cleanup 084: E0904 had no test.
    let dir = Dir::new("dc-e0904");
    let mut o = dc_opts(&dir, "strip.kicad_pcb", STRIP);
    o.loss_out = Some(dir.path().join("missing").join("strip.loss"));
    let e = lohuwika_layout::run(&o).expect_err("no directory");
    assert_eq!(e.code, "E0904");
    assert!(
        e.to_string().starts_with("error E0904: cannot write '"),
        "{e}"
    );
    let mut o = dc_opts(&dir, "strip.kicad_pcb", STRIP);
    o.png = Some(dir.path().join("missing").join("strip.png"));
    assert_eq!(
        lohuwika_layout::run(&o).expect_err("no directory").code,
        "E0904"
    );
}
