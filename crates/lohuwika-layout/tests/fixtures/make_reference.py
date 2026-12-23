# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Write the boards of LoHuWiKa#101 as text in the KiCad 10 format: mcu_decap, converter.

Run from this folder: python3 make_reference.py
Needs no KiCad. Own drawing, no layout of a manufacturer, no user data. Dimensions: README.md.
"""

import pathlib

from make_loops import board, track


def part(ref, value, x, y, turn, pads):
    """`pads`: number, x, y in the footprint, net; all 1 x 1 mm on the front. `turn`: degrees."""
    out = [
        f'  (footprint "own:{ref}" (layer "F.Cu") (at {x:g} {y:g} {turn:g})',
        f'    (property "Reference" "{ref}" (at 0 0) (layer "F.SilkS"))',
        f'    (property "Value" "{value}" (at 0 0) (layer "F.Fab"))',
    ]
    for n, px, py, net in pads:
        out.append(
            f'    (pad "{n}" smd rect (at {px:g} {py:g} {turn:g}) (size 1 1)'
            f' (layers "F.Cu" "F.Mask" "F.Paste") (net "{net}"))'
        )
    return out + ["  )"]


def chip(ref, value, x, y, turn, half, nets):
    """A part with two pads, `half` mm left and right of its origin."""
    pads = [("1", -half, 0, nets[0]), ("2", half, 0, nets[1])]
    return part(ref, value, x, y, turn, pads)


MCU = [
    ("1", -5, -2, "VDD"),
    ("2", -5, 0, "GND"),
    ("3", -5, 2, "SIG"),
    ("7", -2, 5, "VDD"),
    ("8", 0, 5, "GND"),
    ("13", 5, 2, "VDD"),
    ("14", 5, 0, "GND"),
    ("19", 2, -5, "VDD"),
    ("20", 0, -5, "GND"),
]
SUPPLY = ("VDD", "GND")

BOARDS = {
    "mcu_decap": board(
        part("U1", "MCU", 25, 20, 0, MCU),
        chip("C1", "100n", 18, 19, 270, 1, SUPPLY),
        chip("C2", "100n", 24, 28, 0, 1, SUPPLY),
        chip("C3", "100n", 31.5, 21, 90, 1, SUPPLY),
        chip("C4", "100n", 26, 11, 180, 1, SUPPLY),
        track("VDD", 0.5, [(18, 18), (20, 18)]),
        track("GND", 0.5, [(18, 20), (20, 20)]),
        track("VDD", 0.5, [(23, 28), (23, 25)]),
        track("GND", 0.5, [(25, 28), (25, 25)]),
        track("VDD", 0.5, [(31.5, 22), (30, 22)]),
        track("GND", 0.5, [(31.5, 20), (30, 20)]),
        track("VDD", 0.5, [(27, 11), (27, 15)]),
        track("GND", 0.5, [(25, 11), (25, 15)]),
    ),
    # U1 is turned by 90 degrees: VIN at (23, 23), SW at (23, 17), GND at (27, 23).
    "converter": board(
        part(
            "U1",
            "BUCK",
            25,
            20,
            90,
            [("1", -3, -2, "VIN"), ("2", 3, -2, "SW"), ("3", -3, 2, "GND"), ("4", 3, 2, "FB")],
        ),
        chip("C1", "10u", 25, 27, 0, 2, ("VIN", "GND")),
        chip("L1", "4u7", 28, 12, 0, 5, ("SW", "VOUT")),
        chip("C2", "22u", 33, 21.5, 270, 1.5, ("VOUT", "GND")),
        track("VIN", 1, [(23, 27), (23, 23)]),
        track("GND", 1, [(27, 23), (27.5, 23), (27.5, 27), (27, 27)]),
        track("SW", 1, [(23, 17), (23, 12)]),
        track("VOUT", 1, [(33, 12), (33, 20)]),
        track("GND", 1, [(33, 23), (27, 23)]),
    ),
}

if __name__ == "__main__":
    for name, text in BOARDS.items():
        text = text.replace("make_loops.py", "make_reference.py")
        pathlib.Path(f"{name}.kicad_pcb").write_text(text, newline="\n")
