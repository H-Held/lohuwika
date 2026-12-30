// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Write the boards and the config of `examples/fuse-cascade` (LoHuWiKa#039 R1):
//!
//! ```sh
//! cargo run --release --locked -p lohuwika-layout --example make_fuse_board [<folder>]
//! ```
//!
//! Own drawing, no KiCad needed. All sizes are assumed; `README.md` of the folder explains them.

use std::fmt::Write;
use std::path::PathBuf;

/// Distance of two fuses, mm.
pub const PITCH: f64 = 20.0;
/// Edge of the board to the copper, mm.
const EDGE: f64 = 4.0;
/// Rows of the board from the top, mm: screw, input pads and output pads of the fuses, bus bar.
const SCREW_Y: f64 = 16.0;
const IN_Y: f64 = 110.0;
const OUT_Y: f64 = 126.0;
const BAR_Y: f64 = 140.0;
/// Bottom of the input copper, top of the output copper, lower edge of all copper.
const IN_END: f64 = 114.0;
const OUT_START: f64 = 122.0;
const COPPER_END: f64 = 144.0;

/// Where the screw sits.
#[derive(Clone, Copy, PartialEq)]
pub enum Screw {
    Centre,
    /// In line with fuse 1.
    Edge,
}

/// Middle of fuse `k` (from 0), mm.
pub fn fuse_x(k: usize) -> f64 {
    EDGE + PITCH / 2.0 + k as f64 * PITCH
}

/// The board as KiCad 10 text: 70 µm copper on both layers, `fuses` blade fuses in a row.
pub fn board(fuses: usize, screw: Screw) -> String {
    let width = fuses as f64 * PITCH;
    let right = EDGE + width;
    let middle = EDGE + width / 2.0;
    let screw_x = match screw {
        Screw::Centre => middle,
        Screw::Edge => fuse_x(0),
    };
    let mut o = "\
(kicad_pcb (version 20260206) (generator \"make_fuse_board\")
  (general (thickness 1.6))
  (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))
  (setup (stackup
    (layer \"F.Cu\" (type \"copper\") (thickness 0.07))
    (layer \"dielectric 1\" (type \"core\") (thickness 1.46) (material \"FR4\"))
    (layer \"B.Cu\" (type \"copper\") (thickness 0.07))))
"
    .to_owned();
    let mut part = |lib: &str, name: &str, value: &str, x: f64, y: f64, pads: &[String]| {
        let _ = writeln!(
            o,
            "  (footprint \"own:{lib}\" (layer \"F.Cu\") (at {x} {y})\n    \
             (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\"))\n    \
             (property \"Value\" \"{value}\" (at 0 0) (layer \"F.Fab\"))\n{}  )",
            pads.concat()
        );
    };
    let pad = |number: u8, shape: &str, y: f64, size: (f64, f64), drill: f64, net: &str| {
        format!(
            "    (pad \"{number}\" thru_hole {shape} (at 0 {y}) (size {} {}) (drill {drill}) \
             (layers \"*.Cu\" \"*.Mask\") (net \"{net}\"))\n",
            size.0, size.1
        )
    };
    let hole = pad(1, "circle", 0.0, (12.0, 12.0), 5.3, "IN");
    part("Screw_M5", "J1", "M5", screw_x, SCREW_Y, &[hole]);
    for k in 0..fuses {
        let pads = [
            pad(1, "rect", IN_Y - 118.0, (8.0, 8.0), 1.5, "IN"),
            pad(2, "rect", OUT_Y - 118.0, (8.0, 8.0), 1.5, "OUT"),
        ];
        let name = format!("F{}", k + 1);
        part("Fuse_Blade_Regular", &name, "25A", fuse_x(k), 118.0, &pads);
    }
    let bar = pad(1, "rect", 0.0, (width, 8.0), 1.5, "OUT");
    part("Bus_Bar", "J2", "0 V", middle, BAR_Y, &[bar]);
    for (net, top, bottom) in [("IN", EDGE, IN_END), ("OUT", OUT_START, COPPER_END)] {
        for layer in ["F.Cu", "B.Cu"] {
            let points = format!(
                "(pts (xy {EDGE} {top}) (xy {right} {top}) (xy {right} {bottom}) (xy {EDGE} {bottom}))"
            );
            let _ = writeln!(
                o,
                "  (zone (net \"{net}\") (layer \"{layer}\")\n    (polygon {points})\n    \
                 (filled_polygon (layer \"{layer}\") {points})\n  )"
            );
        }
    }
    let _ = writeln!(
        o,
        "  (gr_rect (start 0 0) (end {} {}) (stroke (width 0.05) (type solid)) (fill no) (layer \"Edge.Cuts\"))\n)",
        right + EDGE,
        COPPER_END + EDGE
    );
    o
}

/// `lohuwika-layout.toml` of the folder.
pub const CONFIG: &str = "\
# Written by make_fuse_board (LoHuWiKa#039). Same for all scenarios of this folder.

[dc]
grid_mm = 2.0

# The bus bar behind the fuses.
[[dc_sink]]
name = \"bus\"
pad = \"J2.1\"
voltage = 0.0

[thermal]
ambient_c = 25.0
h = 10.0                        # still air (assumed)
emissivity = 0.9                # solder mask (assumed)
dt = 5.0                        # longest time step; the scenario takes shorter ones when needed
";

/// All files of the folder that this program writes.
pub fn files() -> Vec<(&'static str, String)> {
    vec![
        ("sym.kicad_pcb", board(10, Screw::Centre)),
        ("edge.kicad_pcb", board(10, Screw::Edge)),
        ("n8.kicad_pcb", board(8, Screw::Centre)),
        ("lohuwika-layout.toml", CONFIG.to_owned()),
    ]
}

#[allow(dead_code)] // The tests take only the functions above.
fn main() -> std::io::Result<()> {
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/fuse-cascade");
    let folder = PathBuf::from(std::env::args().nth(1).unwrap_or(own.to_owned()));
    for (name, text) in files() {
        std::fs::write(folder.join(name), text)?;
    }
    Ok(())
}
