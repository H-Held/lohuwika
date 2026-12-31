// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#107 R6 acceptance with KiCad: `kicad-cli pcb drc` (KiCad 10) on the routed
//! reference boards gives 0 errors and 0 unconnected items. LoHuWiKa#240: the same for the
//! post steps (C6, C8, C11, C13), zones refilled.
//!
//! Needs `kicad-cli` (or env `KICAD_CLI`), which the CI images do not have: the tests are
//! ignored by default and run with `cargo test -p lohuwika-route --release --test kicad_drc --
//! --ignored`. The same boards pass the router's own check in `route.rs` on every CI run.

mod common;

use common::{kicad_drc, route, Dir, PLANES};
use lohuwika_route::post::PostSteps;
use lohuwika_route::Options;

fn routed(name: &str, planes: bool, tag: &str) -> (Dir, std::path::PathBuf) {
    let d = Dir::new(&format!("kicad-{tag}"));
    let board = d.copy(&format!("{name}.kicad_pcb"));
    if planes {
        d.write("lohuwika-layout.toml", PLANES);
    }
    let r = route(&Options::new(&board)).expect("route");
    assert_eq!(r.exit, 0, "{:?}", r.unrouted);
    (d, r.out)
}

fn post(name: &str, steps: PostSteps, tag: &str) -> (Dir, std::path::PathBuf) {
    let d = Dir::new(&format!("kicad-{tag}"));
    let board = d.copy(&format!("{name}.kicad_pcb"));
    let mut o = Options::new(&board);
    o.post = steps;
    let r = route(&o).expect("post step");
    assert_eq!(r.exit, 0);
    assert!(
        r.vias > 0 || r.json["vias_moved"].as_u64() > Some(0),
        "nothing done"
    );
    (d, r.out)
}

/// LoHuWiKa#108: routed with `config` in the folder of the board.
fn extended(name: &str, config: &str) -> (Dir, std::path::PathBuf) {
    let d = Dir::new(&format!("kicad-108-{name}"));
    let board = d.copy(&format!("{name}.kicad_pcb"));
    d.write("lohuwika-layout.toml", config);
    let r = route(&Options::new(&board)).expect("route");
    assert_eq!(r.exit, 0, "{:?}", r.findings);
    (d, r.out)
}

/// Medium class: 2.3 to 31 s each (release, median of 3, KiCad 10.0.8 start and DRC).
mod speed_medium {
    use super::*;

    /// LoHuWiKa#108 C1: the gap of 0.15 mm in the pair is below the clearance of 0.2 mm.
    #[test]
    #[ignore = "needs kicad-cli (KiCad 10)"]
    fn t108_c1_usb_pair_passes_kicad_drc() {
        let (_d, out) = extended("usb", "");
        assert_eq!(kicad_drc(&out, false), Ok(()));
    }

    /// KiCad does not know CAN_H and CAN_L as a pair: the clearance counts, not the gap.
    #[test]
    #[ignore = "needs kicad-cli (KiCad 10)"]
    fn t108_a_pair_with_other_names_passes_kicad_drc() {
        let d = Dir::new("kicad-108-can");
        let board = d.copy("usb.kicad_pcb");
        for (file, old, new) in [
            (board.clone(), ["USB_P", "USB_N"], ["CAN_H", "CAN_L"]),
            (
                board.with_extension("kicad_pro"),
                ["USB_*"; 2],
                ["CAN_*"; 2],
            ),
        ] {
            let text = std::fs::read_to_string(&file).expect("read");
            let text = text.replace(old[0], new[0]).replace(old[1], new[1]);
            std::fs::write(&file, text).expect("write");
        }
        let config = "[route.pairs]\nnets = [[\"CAN_H\", \"CAN_L\"]]\nmax_uncoupled_mm = 4\n";
        d.write("lohuwika-layout.toml", config);
        let r = route(&Options::new(&board)).expect("route");
        assert_eq!(r.exit, 0, "{:?}", r.findings);
        assert_eq!(kicad_drc(&r.out, false), Ok(()));
    }

    /// A clearance rule of the board wins over the gap of the pair.
    #[test]
    #[ignore = "needs kicad-cli (KiCad 10)"]
    fn t108_a_pair_under_a_custom_rule_passes_kicad_drc() {
        let d = Dir::new("kicad-108-dru");
        let board = d.copy("usb.kicad_pcb");
        let rule = "(version 1)\n(rule wide (constraint clearance (min 0.21mm)) (condition \"A.NetClass == 'USB'\"))\n";
        d.write("usb.kicad_dru", rule);
        let r = route(&Options::new(&board)).expect("route");
        assert_eq!(kicad_drc(&r.out, false), Ok(()));
    }

    #[test]
    #[ignore = "needs kicad-cli (KiCad 10)"]
    fn t108_a_pair_with_vias_passes_kicad_drc() {
        let (_d, out) = extended("usb_wall", "");
        assert_eq!(kicad_drc(&out, false), Ok(()));
    }

    #[test]
    #[ignore = "needs kicad-cli (KiCad 10)"]
    fn t108_c3_matched_bus_passes_kicad_drc() {
        let nets = "\"D0\", \"D1\", \"D2\", \"D3\", \"D4\", \"D5\", \"D6\", \"D7\"";
        let config = format!("[[route.match]]\nnets = [{nets}]\ntolerance_mm = 0.5\n");
        let (_d, out) = extended("bus", &config);
        assert_eq!(kicad_drc(&out, false), Ok(()));
    }

    #[test]
    #[ignore = "needs kicad-cli (KiCad 10)"]
    fn c1_small_board_passes_kicad_drc() {
        let (_d, out) = routed("small", false, "c1");
        assert_eq!(kicad_drc(&out, false), Ok(()));
    }

    #[test]
    #[ignore = "needs kicad-cli (KiCad 10)"]
    fn c2_dense_board_passes_kicad_drc() {
        let (_d, out) = routed("dense", false, "c2-dense");
        assert_eq!(kicad_drc(&out, false), Ok(()));
    }

    #[test]
    #[ignore = "needs kicad-cli (KiCad 10)"]
    fn c2_four_layer_board_passes_kicad_drc() {
        let (_d, out) = routed("four", true, "c2-four");
        // Plane zones are refilled around the new vias, as KiCad does on 'B'.
        assert_eq!(kicad_drc(&out, true), Ok(()));
    }

    #[test]
    #[ignore = "needs kicad-cli (KiCad 10)"]
    fn c15_impossible_clearance_rule_fails_the_acceptance() {
        // Route with the normal rules, then let KiCad check with a 2 mm clearance: the
        // acceptance helper must report errors.
        let (d, out) = routed("small", false, "c15");
        std::fs::write(
            out.with_extension("kicad_dru"),
            "(version 1)\n(rule \"far\" (constraint clearance (min 2mm)))\n",
        )
        .expect("rules");
        let e = kicad_drc(&out, false).expect_err("DRC must fail");
        assert!(e.contains("errors"), "{e}");
        drop(d);
    }
}

// LoHuWiKa#240, fast class: 1.15 to 1.66 s each (release, 3 runs, KiCad 10.0.9).
#[test]
#[ignore = "needs kicad-cli (KiCad 10)"]
fn post_c6_stitch_passes_kicad_drc() {
    let steps = PostSteps {
        stitch: Some("GND".to_owned()),
        ..PostSteps::default()
    };
    let (_d, out) = post("post", steps, "post-c6");
    assert_eq!(kicad_drc(&out, true), Ok(()));
}

#[test]
#[ignore = "needs kicad-cli (KiCad 10)"]
fn post_c8_via_pullback_passes_kicad_drc() {
    let steps = PostSteps {
        via_pullback: true,
        ..PostSteps::default()
    };
    let (_d, out) = post("pullback", steps, "post-c8");
    assert_eq!(kicad_drc(&out, false), Ok(()));
}

#[test]
#[ignore = "needs kicad-cli (KiCad 10)"]
fn post_c11_zone_vias_pass_kicad_drc() {
    let steps = PostSteps {
        zone_vias: true,
        ..PostSteps::default()
    };
    let (_d, out) = post("post", steps, "post-c11");
    assert_eq!(kicad_drc(&out, true), Ok(()));
}

#[test]
#[ignore = "needs kicad-cli (KiCad 10)"]
fn post_c13_shield_passes_kicad_drc() {
    let steps = PostSteps {
        shield: Some(("SIG1".to_owned(), "SIG2".to_owned())),
        ..PostSteps::default()
    };
    let (_d, out) = post("post", steps, "post-c13");
    assert_eq!(kicad_drc(&out, true), Ok(()));
}
