# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Write the boards of LoHuWiKa#033 as text in the KiCad 10 format: loop_square, buck_good, buck_bad.

Run from this folder: python3 make_loops.py
Needs no KiCad. Own drawing, no user data. Dimensions: README.md.
"""

import pathlib


def part(ref, value, pads):
    """`pads`: number, x, y, net; all 1 x 1 mm on the front, in board coordinates."""
    x0, y0 = pads[0][1:3]
    out = [
        f'  (footprint "own:{ref}" (layer "F.Cu") (at {x0:g} {y0:g})',
        f'    (property "Reference" "{ref}" (at 0 0) (layer "F.SilkS"))',
        f'    (property "Value" "{value}" (at 0 0) (layer "F.Fab"))',
    ]
    for n, x, y, net in pads:
        out.append(
            f'    (pad "{n}" smd rect (at {x - x0:g} {y - y0:g}) (size 1 1)'
            f' (layers "F.Cu" "F.Mask" "F.Paste") (net "{net}"))'
        )
    return out + ["  )"]


def track(net, width, points, layer="F.Cu"):
    return [
        f"  (segment (start {a[0]:g} {a[1]:g}) (end {b[0]:g} {b[1]:g}) (width {width:g})"
        f' (layer "{layer}") (net "{net}"))'
        for a, b in zip(points, points[1:])
    ]


def via(net, x, y):
    return [f'  (via (at {x:g} {y:g}) (size 0.8) (drill 0.4) (layers "F.Cu" "B.Cu") (net "{net}"))']


def board(*items):
    lines = [
        '(kicad_pcb (version 20260206) (generator "make_loops.py")',
        "  (general (thickness 1.6))",
        '  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))',
    ]
    for i in items:
        lines += i
    lines += [
        '  (gr_rect (start 0 0) (end 50 45) (stroke (width 0.05) (type solid))'
        ' (fill no) (layer "Edge.Cuts"))',
        ")\n",
    ]
    return "\n".join(lines)


CORNERS = [(10, 10), (20, 10), (20, 20), (10, 20)]


def square():
    parts = [part(f"J{k + 1}", "pin", [("1", x, y, "N")]) for k, (x, y) in enumerate(CORNERS)]
    # One track per edge, so that a test can remove single ones.
    edges = [track("N", 0.5, [CORNERS[k], CORNERS[(k + 1) % 4]]) for k in range(4)]
    return board(*parts, *edges)


def buck(cap_x, ground):
    """Input capacitor, two switches. `ground`: way from Q2 to the capacitor."""
    return board(
        part("C1", "10u", [("1", cap_x, 20, "VIN"), ("2", cap_x, 24, "GND")]),
        part("Q1", "FET", [("D", 24, 20, "VIN"), ("S", 27, 20, "SW"), ("G", 27, 18, "G1")]),
        part("Q2", "FET", [("D", 27, 24, "SW"), ("S", 24, 24, "GND"), ("G", 24, 26, "G2")]),
        part("L1", "10u", [("1", 33, 22, "SW"), ("2", 40, 22, "VOUT")]),
        track("VIN", 1, [(cap_x, 20), (24, 20)]),
        track("SW", 1, [(27, 20), (29, 20), (29, 24), (27, 24)]),
        track("SW", 2, [(29, 22), (33, 22)]),
        *ground,
    )


BOARDS = {
    "loop_square": square(),
    "buck_good": buck(20, [track("GND", 0.8, [(24, 24), (20, 24)])]),
    "buck_bad": buck(
        10,
        [
            track("GND", 0.8, [(24, 24), (24, 30)]),
            via("GND", 24, 30),
            track("GND", 0.6, [(24, 30), (10, 30)], "B.Cu"),
            via("GND", 10, 30),
            track("GND", 0.8, [(10, 30), (10, 24)]),
        ],
    ),
}

if __name__ == "__main__":
    for name, text in BOARDS.items():
        pathlib.Path(f"{name}.kicad_pcb").write_text(text, newline="\n")
