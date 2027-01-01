// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Reader and tool `info` (R1, R2, R5, R7, R8): eval checks C1, C2, C3, C7, C8, C11, C12, C13.

mod common;

use std::fs;

use common::{error, fixture, info, json, Dir};
use lohuwika_layout::json::J;
use lohuwika_layout::{run, Detail, Options};
use serde_json::{json, Value};

fn close(v: &Value, want: f64) -> bool {
    v.as_f64().is_some_and(|x| (x - want).abs() <= 0.001)
}

#[test]
fn c1_counts_equal_the_hand_counts() {
    let v = json(&info(&fixture("two_layer_small.kicad_pcb")));
    let c = &v["results"]["counts"];
    // tests/fixtures/README.md
    assert_eq!(
        c,
        &json!({"footprints": 4, "pads": 14, "nets": 3, "tracks": 6, "arcs": 1, "vias": 2,
                "zones": 1, "copper_layers": 2, "findings": 5})
    );
    let b = &v["results"]["board"];
    assert!(
        close(&b["width_mm"], 40.0) && close(&b["height_mm"], 30.0),
        "{b}"
    );
    assert!(
        close(&b["min_x_mm"], 0.0) && close(&b["max_y_mm"], 30.0),
        "{b}"
    );
    assert!(close(&b["thickness_mm"], 1.6));
    assert_eq!(v["results"]["file_version"], 20_260_206);
    assert_eq!(v["tool"], "info");
    assert_eq!(v["board"], "two_layer_small.kicad_pcb");
    assert_eq!(v["config_sha256"], Value::Null);
    assert_eq!(v["warnings"], json!([]));
    let items: Vec<&str> = v["findings"].as_array().map_or(vec![], |f| {
        f.iter().filter_map(|x| x["item"].as_str()).collect()
    });
    assert_eq!(items, vec!["U1.1", "U1.3", "U1.5", "U1.6", "U1.7"]);
}

#[test]
fn c1_track_lengths_and_zone_area_equal_kicad() {
    let v = json(&info(&fixture("two_layer_small.kicad_pcb")));
    let nets = v["results"]["nets"].as_array().cloned().unwrap_or_default();
    let names: Vec<&str> = nets.iter().filter_map(|n| n["name"].as_str()).collect();
    assert_eq!(names, vec!["VCC", "SIG", "GND"], "longest tracks first");
    // KiCad 10 GetLength: VCC 15.550816, SIG 12.344327 (README).
    assert!(close(&nets[0]["track_length_mm"], 15.550816));
    assert!(close(&nets[1]["track_length_mm"], 12.344327));
    assert_eq!(
        (&nets[0]["pads"], &nets[0]["tracks"]),
        (&json!(3), &json!(3))
    );
    assert_eq!((&nets[1]["vias"], &nets[2]["vias"]), (&json!(1), &json!(1)));
    let z = &v["results"]["zones"][0];
    assert_eq!((&z["net"], &z["layers"]), (&json!("GND"), &json!(["B.Cu"])));
    assert!(close(&z["outline_area_mm2"], 1064.0));
    let fps = v["results"]["footprints"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let refs: Vec<&str> = fps.iter().filter_map(|f| f["ref"].as_str()).collect();
    assert_eq!(refs, vec!["C1", "R1", "R2", "U1"]);
    assert_eq!(fps[2]["side"], "back");
    assert!(close(&fps[3]["rotation_deg"], 90.0));
}

#[test]
fn pad_positions_equal_kicad() {
    let (b, _) =
        lohuwika_layout::board::read(&fixture("two_layer_small.kicad_pcb")).expect("board");
    // KiCad 10 GetPosition (README).
    for (addr, x, y) in [
        ("R1.1", 9.175, 10.0),
        ("R1.2", 10.825, 10.0),
        ("U1.1", 18.095, 17.475),
        ("U1.8", 18.095, 12.525),
        ("C1.1", 10.775, 20.0),
        ("R2.1", 29.175, 10.0),
        ("R2.2", 30.825, 10.0),
    ] {
        let (_, p) = b.pad(addr).expect(addr);
        assert!(
            (p.pos.0 - x).abs() < 1e-6 && (p.pos.1 - y).abs() < 1e-6,
            "{addr}: {:?}",
            p.pos
        );
    }
    assert!(b.pad("U9.1").is_none() && b.pad("U1.99").is_none() && b.pad("U1").is_none());
}

#[test]
fn c2_kicad6_board_is_rejected() {
    let path = fixture("kicad6_board.kicad_pcb");
    let e = error(&info(&path));
    assert_eq!(e.exit, 1);
    assert_eq!(
        e.to_string(),
        format!(
            "error E0701: '{}' is not a KiCad 10 board (version 20211014)",
            path.display()
        )
    );
}

#[test]
fn c2_other_files_are_not_boards() {
    let d = Dir::new("not-board");
    for (name, text, why) in [
        (
            "lib.kicad_sym",
            "(kicad_symbol_lib (version 20260206))",
            "version none",
        ),
        (
            "noversion.kicad_pcb",
            "(kicad_pcb (generator pcbnew))",
            "version none",
        ),
        (
            "broken.kicad_pcb",
            "(kicad_pcb (version 20260206)\n(segment (start 1 1)",
            "line 2: 2 list(s) not closed",
        ),
        ("text.kicad_pcb", "hello", "line 1: text outside of a list"),
    ] {
        let p = d.write(name, text);
        let e = error(&info(&p));
        assert_eq!(
            e.to_string(),
            format!(
                "error E0701: '{}' is not a KiCad 10 board ({why})",
                p.display()
            )
        );
        assert_eq!(e.exit, 1);
    }
}

#[test]
fn c3_unknown_tokens_are_skipped() {
    let d = Dir::new("c3");
    let text = fs::read_to_string(fixture("two_layer_small.kicad_pcb")).expect("read");
    let patched = text
        .replacen(
            "\t(generator \"pcbnew\")",
            "\t(lohuwika_test 1)\n\t(generator \"pcbnew\")",
            1,
        )
        .replacen(
            "\t(segment\n",
            "\t(segment\n\t\t(lohuwika_test 1 (nested \"x\"))\n",
            1,
        );
    assert_ne!(patched, text, "patch applied");
    let p = d.write("two_layer_small.kicad_pcb", &patched);
    let a = json(&info(&fixture("two_layer_small.kicad_pcb")));
    let b = json(&info(&p));
    assert_eq!(a["results"], b["results"]);
    assert_ne!(a["board_sha256"], b["board_sha256"]);
}

#[test]
fn c7_same_input_gives_byte_identical_json_equal_to_the_golden_file() {
    let o = info(&fixture("two_layer_small.kicad_pcb"));
    let first = run(&o).expect("run").stdout;
    let second = run(&o).expect("run").stdout;
    assert_eq!(first, second);
    let golden = fs::read_to_string(fixture("two_layer_small.info.json")).expect("golden");
    assert_eq!(first, golden);
}

#[test]
fn c8_unfixed_float_format_would_be_caught() {
    // The golden text uses 4 decimals. Written with Rust's shortest float format instead, the
    // same tree gives other bytes: the C7 test would fail.
    let golden = fs::read_to_string(fixture("two_layer_small.info.json")).expect("golden");
    let tree = J::from_value(&serde_json::from_str(&golden).expect("golden is JSON"));
    assert_eq!(
        tree.to_text(),
        golden,
        "fixed format reproduces the golden file"
    );
    let loose = tree.to_text_with(&|v: f64| v.to_string());
    assert_ne!(loose, golden);
    assert!(loose.contains("\"width_mm\": 40\n") && golden.contains("\"width_mm\": 40.0000\n"));
}

#[test]
fn c11_missing_board_file() {
    let d = Dir::new("c11");
    let p = d.path().join("missing.kicad_pcb");
    let e = error(&info(&p));
    assert_eq!(e.exit, 1);
    let prefix = format!("error E0700: cannot read board '{}': ", p.display());
    assert!(e.to_string().starts_with(&prefix), "{e}");
}

#[test]
fn c12_summary_shortens_lists_to_10() {
    let mut o = info(&fixture("thirty_findings.kicad_pcb"));
    o.detail = Detail::Summary;
    let v = json(&o);
    assert_eq!(v["findings"].as_array().map(Vec::len), Some(10));
    assert_eq!(
        v["results"]["footprints"].as_array().map(Vec::len),
        Some(10)
    );
    assert_eq!(
        v["results"]["counts"]["findings"], 30,
        "totals stay complete"
    );
    assert_eq!(v["results"]["counts"]["footprints"], 15);
    assert_eq!(v["truncated"], true);
    assert_eq!(v["hint"], "use --detail full");
    assert_eq!(v["detail"], "summary");
    assert_eq!(
        v["findings"][9]["item"], "R5.2",
        "first 10 in order R1.1 ... R5.2"
    );
    let mut t = o.clone();
    t.json = false;
    let text = run(&t).expect("text").stdout;
    assert!(
        text.contains("lists shortened to 10 entries; use --detail full"),
        "{text}"
    );
}

#[test]
fn c13_full_keeps_all_30() {
    let v = json(&info(&fixture("thirty_findings.kicad_pcb")));
    assert_eq!(v["findings"].as_array().map(Vec::len), Some(30));
    assert_eq!(
        v["results"]["footprints"].as_array().map(Vec::len),
        Some(15)
    );
    assert_eq!(v["truncated"], false);
    assert_eq!(v["hint"], Value::Null);
    assert_eq!(v["detail"], "full");
}

#[test]
fn summary_of_a_small_board_cuts_nothing() {
    let mut o = info(&fixture("two_layer_small.kicad_pcb"));
    o.detail = Detail::Summary;
    let v = json(&o);
    assert_eq!(v["truncated"], false);
    assert_eq!(v["findings"].as_array().map(Vec::len), Some(5));
}

#[test]
fn board_without_outline_warns() {
    let d = Dir::new("no-outline");
    let text = fs::read_to_string(fixture("two_layer_small.kicad_pcb")).expect("read");
    let start = text.find("\t(gr_rect").expect("outline in fixture");
    let end = start + text[start..].find("\n\t)\n").expect("end of gr_rect") + 4;
    let p = d.write(
        "b.kicad_pcb",
        &format!("{}{}", &text[..start], &text[end..]),
    );
    let v = json(&info(&p));
    assert_eq!(v["results"]["board"], Value::Null);
    assert_eq!(
        v["warnings"],
        json!(["no board outline (Edge.Cuts): board size unknown"])
    );
    assert_eq!(v["results"]["counts"]["footprints"], 4);
}

#[test]
fn text_report_lists_counts_and_findings() {
    let out = run(&Options::new("info", fixture("two_layer_small.kicad_pcb")))
        .expect("run")
        .stdout;
    assert!(
        out.starts_with("layout info: two_layer_small.kicad_pcb (detail full)\n"),
        "{out}"
    );
    assert!(
        out.contains("  footprints: 4\n") && out.contains("  width_mm: 40.0000\n"),
        "{out}"
    );
    assert!(out.contains("findings:\n  pad U1.1 has no net\n"), "{out}");
}

#[test]
fn unknown_tool_is_an_error() {
    let e = error(&Options::new(
        "nosuch",
        fixture("two_layer_small.kicad_pcb"),
    ));
    // TC-036-1: the tool list names `dc` (LoHuWiKa#036). TC-046-1: and `field` (LoHuWiKa#046).
    // TC-035-1: and `crossings` (LoHuWiKa#035). TC-085-1: and `kelvin` (LoHuWiKa#085).
    // TC-033-1: and `loops` (LoHuWiKa#033), which was the unknown name here before.
    // TC-034-1: the list names `decoupling` (LoHuWiKa#034).
    // TC-110-1: the list of tools gets `stray` (LoHuWiKa#110).
    // TC-049-1: the list of tools gets `hf` (LoHuWiKa#049).
    // TC-037-1: and `thermal` (LoHuWiKa#037).
    // TC-178-1: the list of tools gets `coil` (LoHuWiKa#178).
    // TC-080-1: the list of tools gets `peec` (LoHuWiKa#080).
    assert_eq!(
        e.to_string(),
        "error E0706: unknown layout tool 'nosuch' (tools: info, dc, field, crossings, kelvin, loops, decoupling, stray, hf, thermal, coil, peec)"
    );
    assert_eq!(e.exit, 1);
}
