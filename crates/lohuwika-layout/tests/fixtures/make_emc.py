# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Write the boards of `field --freq` (LoHuWiKa#047) as text in the KiCad 10 format.

Run from this folder: python3 make_emc.py
Needs no KiCad. Own drawing, no user data. Dimensions: README.md.
"""

import pathlib

from make_peec import board, pad, zone


def track(x0, y0, x1, y1, width, net, layer="F.Cu"):
    return (
        f"  (segment (start {x0:g} {y0:g}) (end {x1:g} {y1:g}) (width {width:g})"
        f' (layer "{layer}") (net "{net}"))'
    )


def via(x, y, size, drill, net):
    return (
        f'  (via (at {x:g} {y:g}) (size {size:g}) (drill {drill:g}) (layers "F.Cu" "B.Cu")'
        f' (net "{net}"))'
    )


def line():
    """Straight track 0.5 mm wide on F.Cu, x = 5 to 25 at y = 9.75; no return copper."""
    return board([track(5, 9.75, 25, 9.75, 0.5, "LINE")], 30, 20)


def slot_cross(slot=True):
    """Track SIG on F.Cu over a GND plane on B.Cu, board 0.4 mm; R1 from the track end to the plane.

    With `slot`: the plane has a slot 2 mm wide (x = 11 to 13) from y = 3 to y = 12 under the track.
    """
    if slot:
        rects = [(1, 1, 11, 13), (13, 1, 23, 13), (11, 1, 13, 3), (11, 12, 13, 13)]
    else:
        rects = [(1, 1, 23, 13)]
    items = [
        track(2.5, 7.5, 21.5, 7.5, 1, "SIG"),
        zone("GND", "B.Cu", rects),
        pad("J1", 2.5, 7.5, "SIG"),
        pad("J2", 21.5, 7.5, "SIG"),
        pad("J3", 2.5, 7.5, "GND", '"B.Cu" "B.Mask"'),
        pad("J4", 21.5, 7.5, "GND", '"B.Cu" "B.Mask"'),
    ]
    return board(items, 24, 14, 0.4)


def return_detour():
    """U-shaped track SIG on F.Cu over a full GND plane on B.Cu, board 0.4 mm.

    The track runs from J1 (2.5, 12.5) up to y = 3.5, along to x = 19.5 and down to J2 (19.5, 12.5).
    GND pads J3, J4 on B.Cu under J1, J2; R1 from J2 to J4. The shortest return is along y = 12.5.
    """
    items = [
        track(2.5, 12.5, 2.5, 3.5, 1, "SIG"),
        track(2.5, 3.5, 19.5, 3.5, 1, "SIG"),
        track(19.5, 3.5, 19.5, 12.5, 1, "SIG"),
        zone("GND", "B.Cu", [(1, 1, 21, 15)]),
        pad("J1", 2.5, 12.5, "SIG"),
        pad("J2", 19.5, 12.5, "SIG"),
        pad("J3", 2.5, 12.5, "GND", '"B.Cu" "B.Mask"'),
        pad("J4", 19.5, 12.5, "GND", '"B.Cu" "B.Mask"'),
    ]
    return board(items, 22, 16, 0.4)


def layer_change(ground_via=False):
    """Track SIG from J1 on F.Cu to a via at (10.25, 5.25), then on B.Cu to J2.

    With `ground_via`: a GND via 0.5 mm away (centre to centre) at (10.25, 5.75).
    """
    items = [
        track(2.25, 5.25, 10.25, 5.25, 0.5, "SIG"),
        via(10.25, 5.25, 0.5, 0.25, "SIG"),
        track(10.25, 5.25, 18.25, 5.25, 0.5, "SIG", "B.Cu"),
        pad("J1", 2.25, 5.25, "SIG", size=0.5),
        pad("J2", 18.25, 5.25, "SIG", '"B.Cu" "B.Mask"', size=0.5),
    ]
    if ground_via:
        items.append(via(10.25, 5.75, 0.4, 0.2, "GND"))
    return board(items, 20, 10)


def plane(thickness):
    """Track SIG 1.5 mm wide along y = 12 over a full GND plane, board 30 x 24 mm."""
    items = [
        track(3.5, 12, 26.5, 12, 1.5, "SIG"),
        zone("GND", "B.Cu", [(0, 0, 30, 24)]),
        pad("J1", 3.5, 12, "SIG"),
        pad("J2", 26.5, 12, "SIG"),
        pad("J3", 3.5, 12, "GND", '"B.Cu" "B.Mask"'),
        pad("J4", 26.5, 12, "GND", '"B.Cu" "B.Mask"'),
    ]
    return board(items, 30, 24, thickness)


def slot_pieces():
    """`slot_cross` with the track in ten pieces of 1.9 mm, as a router leaves it."""
    whole = track(2.5, 7.5, 21.5, 7.5, 1, "SIG")
    x = [2.5 + 1.9 * k for k in range(11)]
    pieces = [track(a, 7.5, b, 7.5, 1, "SIG") for a, b in zip(x, x[1:])]
    return slot_cross().replace(whole, "\n".join(pieces))


def slot_diagonal():
    """Diagonal track SIG from (2.5, 3.5) to (21.5, 10.5) over the slotted plane of `slot_cross`."""
    items = [
        track(2.5, 3.5, 21.5, 10.5, 1.6, "SIG"),
        zone("GND", "B.Cu", [(1, 1, 11, 13), (13, 1, 23, 13), (11, 1, 13, 3)]),
        pad("J1", 2.5, 3.5, "SIG"),
        pad("J2", 21.5, 10.5, "SIG"),
        pad("J3", 2.5, 3.5, "GND", '"B.Cu" "B.Mask"'),
        pad("J4", 21.5, 10.5, "GND", '"B.Cu" "B.Mask"'),
    ]
    return board(items, 24, 14, 0.4)


def return_vias():
    """Track SIG over a full GND plane; the GND pads J3, J4 are on F.Cu, each with a GND via.

    The return current goes through the two GND vias; the signal changes no layer.
    """
    items = [
        track(2.5, 7.5, 21.5, 7.5, 1, "SIG"),
        zone("GND", "B.Cu", [(1, 1, 23, 13)]),
        pad("J1", 2.5, 7.5, "SIG"),
        pad("J2", 21.5, 7.5, "SIG"),
        pad("J3", 2.5, 9.5, "GND"),
        pad("J4", 21.5, 9.5, "GND"),
        track(2.5, 9.5, 2.5, 11.5, 1, "GND"),
        track(21.5, 9.5, 21.5, 11.5, 1, "GND"),
        via(2.5, 11.5, 1, 0.5, "GND"),
        via(21.5, 11.5, 1, 0.5, "GND"),
    ]
    return board(items, 24, 14, 0.4)


def change_over_plane(near):
    """`layer_change` with a GND plane on B.Cu under the first half of the track.

    `near`: "other": a via of net OTHER 0.5 mm from the signal via; "pad": a plated GND pad there.
    """
    items = [
        track(2.25, 5.25, 10.25, 5.25, 0.5, "SIG"),
        zone("GND", "B.Cu", [(1, 1, 9, 9)]),
        via(10.25, 5.25, 0.5, 0.25, "SIG"),
        track(10.25, 5.25, 18.25, 5.25, 0.5, "SIG", "B.Cu"),
        pad("J1", 2.25, 5.25, "SIG", size=0.5),
        pad("J2", 18.25, 5.25, "SIG", '"B.Cu" "B.Mask"', size=0.5),
    ]
    if near == "other":
        items.append(via(10.25, 5.75, 0.4, 0.2, "OTHER"))
    else:
        items.append(
            pad("J5", 10.25, 6.15, "GND", '"*.Cu" "*.Mask"', "thru_hole", 0.5, " (drill 0.3)")
        )
    return board(items, 20, 10)


BOARDS = {
    "line": line(),
    "slot_cross": slot_cross(),
    "slot_plain": slot_cross(False),
    "return_detour": return_detour(),
    "layer_change": layer_change(),
    "layer_change_gnd": layer_change(True),
    "plane_1mm6": plane(1.6),
    "plane_3mm2": plane(3.2),
    "slot_pieces": slot_pieces(),
    "slot_diagonal": slot_diagonal(),
    "return_vias": return_vias(),
    "change_other_via": change_over_plane("other"),
    "change_gnd_pad": change_over_plane("pad"),
}

if __name__ == "__main__":
    for name, text in BOARDS.items():
        pathlib.Path(f"{name}.kicad_pcb").write_text(text)
