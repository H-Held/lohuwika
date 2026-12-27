# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Write the boards of the tool hf (LoHuWiKa#049) as text in the KiCad 10 format.

Run from this folder: python3 make_peec.py
Needs no KiCad. Own drawing, no user data. Dimensions: README.md.
"""

import pathlib


def rect(x0, y0, x1, y1):
    return f"(xy {x0:g} {y0:g}) (xy {x1:g} {y0:g}) (xy {x1:g} {y1:g}) (xy {x0:g} {y1:g})"


def zone(net, layer, rects):
    """Filled zone: one filled polygon per rectangle."""
    x0 = min(r[0] for r in rects)
    y0 = min(r[1] for r in rects)
    x1 = max(r[2] for r in rects)
    y1 = max(r[3] for r in rects)
    fills = "\n".join(
        f'    (filled_polygon (layer "{layer}") (pts {rect(*r)}))' for r in rects
    )
    return (
        f'  (zone (net "{net}") (layer "{layer}") (hatch edge 0.5)\n'
        f"    (polygon (pts {rect(x0, y0, x1, y1)}))\n{fills}\n  )"
    )


def pad(ref, x, y, net, layers='"F.Cu" "F.Mask"', kind="smd", size=1.0, drill=""):
    side = '"B.Cu"' if layers.startswith('"B.Cu"') else '"F.Cu"'
    return (
        f'  (footprint "own:Pad" (layer {side}) (at {x:g} {y:g})\n'
        f'    (property "Reference" "{ref}" (at 0 0) (layer "F.SilkS"))\n'
        f'    (pad "1" {kind} rect (at 0 0) (size {size:g} {size:g}){drill} (layers {layers})'
        f' (net "{net}"))\n  )'
    )


def board(items, width, height, thickness=1.6):
    return "\n".join(
        [
            '(kicad_pcb (version 20260206) (generator "make_peec.py")',
            f"  (general (thickness {thickness:g}))",
            '  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))',
            *items,
            f"  (gr_rect (start 0 0) (end {width:g} {height:g}) (stroke (width 0.05) (type solid))"
            ' (fill no) (layer "Edge.Cuts"))',
            ")\n",
        ]
    )


def bar():
    """Straight bar 20 mm x 1 mm x 35 um on F.Cu, x = 5 to 25, y = 9.5 to 10.5."""
    return board([zone("BAR", "F.Cu", [(5, 9.5, 25, 10.5)])], 30, 20)


def two_bars():
    """Two bars as `bar`, centre lines at y = 10 and y = 13: 2 mm gap."""
    return board(
        [
            zone("A", "F.Cu", [(5, 9.5, 25, 10.5)]),
            zone("B", "F.Cu", [(5, 12.5, 25, 13.5)]),
        ],
        30,
        20,
    )


def return_paths():
    """Signal track over a return loop with two paths, board 0.4 mm thick (README.md)."""
    track = (
        '  (segment (start 4 5) (end 26 5) (width 1) (layer "F.Cu") (net "SIG"))'
    )
    via = '  (via (at 26 5) (size 1) (drill 0.5) (layers "F.Cu" "B.Cu") (net "SIG"))'
    plane = zone(
        "SIG",
        "B.Cu",
        [
            (3.5, 4.5, 26.5, 5.5),
            (3.5, 4.5, 4.5, 25.5),
            (25.5, 4.5, 26.5, 25.5),
            (3.5, 24.5, 26.5, 25.5),
        ],
    )
    return board(
        [
            track,
            via,
            plane,
            pad("J1", 4, 5, "SIG"),
            pad("J2", 4, 5, "SIG", '"B.Cu" "B.Mask"'),
        ],
        30,
        30,
        0.4,
    )


def overlap():
    """The same bar on F.Cu and B.Cu of a board 0.000001 mm thick, joined by THT pads."""
    items = [
        zone("BAR", "F.Cu", [(5, 9.5, 25, 10.5)]),
        zone("BAR", "B.Cu", [(5, 9.5, 25, 10.5)]),
    ]
    for ref, x in [("J1", 4.5), ("J2", 25.5)]:
        items.append(pad(ref, x, 10, "BAR", '"*.Cu" "*.Mask"', "thru_hole", 1.0, " (drill 0.5)"))
    return board(items, 30, 20, 0.000001)


def large():
    """Plane 100 mm x 100 mm on F.Cu."""
    return board([zone("GND", "F.Cu", [(0, 0, 100, 100)])], 100, 100)


BOARDS = {
    "bar": bar(),
    "two_bars": two_bars(),
    "return_paths": return_paths(),
    "peec_overlap": overlap(),
    "peec_large": large(),
}

if __name__ == "__main__":
    for name, text in BOARDS.items():
        pathlib.Path(f"{name}.kicad_pcb").write_text(text)
