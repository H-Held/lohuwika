# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Write the boards and configs of LoHuWiKa#178 as text in the KiCad 10 format: coil_* and the board
of examples/pcb-coil.

Run from this folder: python3 make_coil.py
Needs no KiCad. Own drawing, no user data. Dimensions: README.md.
"""

import pathlib

from make_loops import part, track

TURNS, INNER, OUTER, WIDTH = 14, 9.5, 30.0, 0.4


def via(net, x, y, size=0.6, drill=0.3):
    return [
        f"  (via (at {x:g} {y:g}) (size {size:g}) (drill {drill:g})"
        f' (layers "F.Cu" "B.Cu") (net "{net}"))'
    ]


def arc(net, width, start, mid, end, layer="F.Cu"):
    s, m, e = (f"{p[0]:.6f} {p[1]:.6f}" for p in (start, mid, end))
    return [
        f"  (arc (start {s}) (mid {m}) (end {e}) (width {width:g})"
        f' (layer "{layer}") (net "{net}"))'
    ]


def zone(net, layer, points, filled=True):
    pts = " ".join(f"(xy {x:g} {y:g})" for x, y in points)
    out = [
        f'  (zone (net "{net}") (layer "{layer}") (hatch edge 0.5)',
        "    (connect_pads (clearance 0)) (min_thickness 0.1)",
        "    (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))",
        f"    (polygon (pts {pts}))",
    ]
    if filled:
        out.append(f'    (filled_polygon (layer "{layer}") (pts {pts}))')
    return out + ["  )"]


def rect(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


def board(width, height, *items):
    lines = [
        '(kicad_pcb (version 20260206) (generator "make_coil.py")',
        "  (general (thickness 1.6))",
        '  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))',
    ]
    for i in items:
        lines += i
    lines += [
        f"  (gr_rect (start 0 0) (end {width:g} {height:g}) (stroke (width 0.05) (type solid))"
        ' (fill no) (layer "Edge.Cuts"))',
        ")\n",
    ]
    return "\n".join(lines)


def area(layer, x0, y0, x1, y1):
    return f'{{ layer = "{layer}", from = [{x0:g}, {y0:g}], to = [{x1:g}, {y1:g}] }}'


def config(name, start, end, grid):
    return (
        f"[dc]\ngrid_mm = {grid:g}\n\n"
        f'[[coil]]\nname = "{name}"\nfrom = {start}\nto = {end}\n'
    )


def spiral(turns, inner, outer, width, centre):
    """Square spiral from the outside to the inside: corner points, start 3 mm to the left."""
    pitch = ((outer - inner) / 2 - width) / (turns - 1)
    r = [(outer - width) / 2 - k * pitch for k in range(turns + 1)]
    pts = [(-r[0] - 3, -r[0])]
    for k in range(turns):
        pts += [(r[k], -r[k]), (r[k], r[k]), (-r[k], r[k]), (-r[k], -r[k + 1])]
    return [(round(centre + x, 4), round(centre + y, 4)) for x, y in pts]


SPIRAL = spiral(TURNS, INNER, OUTER, WIDTH, 20)
LEFT, TOP = SPIRAL[0]
INSIDE = SPIRAL[-1]
SPIRAL_COPPER = [
    *track("ANT", WIDTH, SPIRAL),
    *via("ANT", *INSIDE),
    *track("ANT", WIDTH, [INSIDE, (LEFT, INSIDE[1])], "B.Cu"),
]
SPIRAL_ENDS = (
    area("F.Cu", LEFT - 0.3, TOP - 0.3, LEFT + 0.3, TOP + 0.3),
    area("B.Cu", LEFT - 0.3, INSIDE[1] - 0.3, LEFT + 0.3, INSIDE[1] + 0.3),
)
STRAIGHT_ENDS = (area("F.Cu", 4, 4, 5.5, 6), area("F.Cu", 104.5, 4, 106, 6))
TWO_ENDS = (area("F.Cu", 4, 4, 5.5, 6), area("B.Cu", 4, 4, 5.5, 6))

BOARDS = {
    # 100 x 1 mm, 99 mm free between the ends. The track has flat ends only in the zone.
    "coil_straight_track": (
        board(110, 10, track("N", 1, [(5, 5), (105, 5)])),
        config("bar", *STRAIGHT_ENDS, 0.1),
    ),
    "coil_straight_zone": (
        board(110, 10, zone("N", "F.Cu", rect(5, 4.5, 105, 5.5))),
        config("bar", *STRAIGHT_ENDS, 0.1),
    ),
    # Back and forth, 1 mm apart (2 mm from centre to centre).
    "coil_hairpin": (
        board(110, 10, track("N", 1, [(5, 4), (105, 4), (105, 6), (5, 6)])),
        config("pair", area("F.Cu", 4, 3, 5.5, 4.7), area("F.Cu", 4, 5.3, 5.5, 7), 0.1),
    ),
    # Front to the right, through a via, back on the other side.
    "coil_two_layer": (
        board(
            50,
            10,
            track("N", 1, [(5, 5), (45, 5)]),
            via("N", 45, 5),
            track("N", 1, [(45, 5), (5, 5)], "B.Cu"),
        ),
        config("fold", *TWO_ENDS, 0.1),
    ),
    "coil_spiral": (board(40, 40, SPIRAL_COPPER), config("ant", *SPIRAL_ENDS, 0.1)),
    "coil_spiral_ground": (
        board(40, 40, SPIRAL_COPPER, zone("GND", "B.Cu", rect(12, 22, 38, 38))),
        config("ant", *SPIRAL_ENDS, 0.1),
    ),
}

# Example: 8 turns, 10 to 26 mm, with a connector J1; the way back is on the other side.
COIL = spiral(8, 10, 26, 0.5, 20)
(X, Y), CENTRE = COIL[0], COIL[-1]
EXAMPLE = board(
    40,
    40,
    part("J1", "coil", [("1", X, Y, "COIL"), ("2", X, CENTRE[1], "COIL")]),
    track("COIL", 0.5, COIL),
    via("COIL", *CENTRE),
    track("COIL", 0.5, [CENTRE, (X + 1.2, CENTRE[1])], "B.Cu"),
    via("COIL", X + 1.2, CENTRE[1]),
    track("COIL", 0.5, [(X + 1.2, CENTRE[1]), (X, CENTRE[1])]),
)
EXAMPLES = pathlib.Path("../../../../examples/pcb-coil")

if __name__ == "__main__":
    EXAMPLES.mkdir(exist_ok=True)
    (EXAMPLES / "coil.kicad_pcb").write_text(EXAMPLE, newline="\n")
    for name, (text, toml) in BOARDS.items():
        pathlib.Path(f"{name}.kicad_pcb").write_text(text, newline="\n")
        pathlib.Path(f"{name}.toml").write_text(toml, newline="\n")
