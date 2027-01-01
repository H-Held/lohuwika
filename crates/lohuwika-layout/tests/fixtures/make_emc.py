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


def ends(x0, y0, x1, y1):
    """Pads J1, J2 of SIG on F.Cu and J3, J4 of GND on B.Cu at the ends of a track."""
    back = '"B.Cu" "B.Mask"'
    return [
        pad("J1", x0, y0, "SIG"),
        pad("J2", x1, y1, "SIG"),
        pad("J3", x0, y0, "GND", back),
        pad("J4", x1, y1, "GND", back),
    ]


def slotted(x0, x1):
    """GND plane on B.Cu with a slot from x0 to x1, closed only at y = 1 to 3."""
    return zone("GND", "B.Cu", [(1, 1, x0, 13), (x1, 1, 23, 13), (x0, 1, x1, 3)])


def slot_overlap():
    """Slot x = 11 to 13 under two tracks that overlap from x = 12 to 12.2."""
    items = [
        track(2.5, 7.5, 12.2, 7.5, 1, "SIG"),
        track(12, 7.5, 21.5, 7.5, 1, "SIG"),
        slotted(11, 13),
    ]
    return board(items + ends(2.5, 7.5, 21.5, 7.5), 24, 14, 0.4)


def slot_pad():
    """Slot x = 10 to 14 with a pad TP1 of SIG in its middle, on the track."""
    items = [
        track(2.5, 7.5, 21.5, 7.5, 1, "SIG"),
        slotted(10, 14),
        pad("TP1", 12, 7.5, "SIG"),
    ]
    return board(items + ends(2.5, 7.5, 21.5, 7.5), 24, 14, 0.4)


def pad_clearance():
    """Full GND plane with the clearance (11, 6.5) to (13, 8.5) of a plated pad TP1 of SIG."""
    items = [
        track(2.5, 7.5, 21.5, 7.5, 1, "SIG"),
        zone("GND", "B.Cu", [(1, 1, 23, 6.5), (1, 8.5, 23, 13), (1, 6.5, 11, 8.5), (13, 6.5, 23, 8.5)]),
        pad("TP1", 12, 7.5, "SIG", '"*.Cu" "*.Mask"', "thru_hole", 1, " (drill 0.5)"),
    ]
    return board(items + ends(2.5, 7.5, 21.5, 7.5), 24, 14, 0.4)


def meander():
    """Track SIG 0.5 mm with five legs 1.5 mm apart over a full GND plane."""
    pts = [(2, 5), (4, 5)]
    for k in range(4):
        y = 8 if k % 2 == 0 else 2
        pts += [(4 + 1.5 * k, y), (5.5 + 1.5 * k, y)]
    pts += [(10, 5), (12, 5)]
    items = [track(*a, *b, 0.5, "SIG") for a, b in zip(pts, pts[1:])]
    return board(items + [zone("GND", "B.Cu", [(0, 0, 14, 10)])] + ends(2, 5, 12, 5), 14, 10, 0.4)


def hairpin_slot():
    """Track SIG out along y = 6 and back along y = 9, both over the slot x = 11 to 13."""
    pts = [(2.5, 6), (21.5, 6), (21.5, 9), (2.5, 9)]
    items = [track(*a, *b, 1, "SIG") for a, b in zip(pts, pts[1:])]
    return board(items + [slotted(11, 13)] + ends(2.5, 6, 2.5, 9), 24, 14, 0.4)


def ground_strap():
    """Track SIG and 2 mm beside it a GND track on F.Cu, with a GND via to the full plane at each end."""
    items = [
        track(2.5, 7.5, 26.5, 7.5, 1, "SIG"),
        track(2.5, 9.5, 26.5, 9.5, 1, "GND"),
        via(2.5, 9.5, 1, 0.5, "GND"),
        via(26.5, 9.5, 1, 0.5, "GND"),
        zone("GND", "B.Cu", [(1, 1, 28, 15)]),
    ]
    return board(items + ends(2.5, 7.5, 26.5, 7.5), 29, 16, 1.6)


def via_at_1mm():
    """Signal via at y = 2.2 and GND via at y = 1.2: in floating point a little more than 1 mm."""
    items = [
        track(2.25, 2.2, 10.25, 2.2, 0.5, "SIG"),
        via(10.25, 2.2, 0.5, 0.25, "SIG"),
        track(10.25, 2.2, 18.25, 2.2, 0.5, "SIG", "B.Cu"),
        via(10.25, 1.2, 0.4, 0.2, "GND"),
        pad("J1", 2.25, 2.2, "SIG", size=0.5),
        pad("J2", 18.25, 2.2, "SIG", '"B.Cu" "B.Mask"', size=0.5),
    ]
    return board(items, 20, 10)


def island():
    """GND plane with an island of VCC (no port) under 40 % of the track, x = 10 to 20."""
    items = [
        track(2.5, 7.5, 27.5, 7.5, 1, "SIG"),
        zone("GND", "B.Cu", [(1, 1, 10, 13), (20, 1, 29, 13), (10, 1, 20, 4)]),
        zone("VCC", "B.Cu", [(10, 5, 20, 13)]),
    ]
    return board(items + ends(2.5, 7.5, 27.5, 7.5), 30, 14, 0.4)


def slot_long_overlap():
    """Slot x = 11 to 13 under two tracks that overlap by more than their width, x = 11.4 to 12.6."""
    items = [
        track(2.5, 7.5, 12.6, 7.5, 1, "SIG"),
        track(11.4, 7.5, 21.5, 7.5, 1, "SIG"),
        slotted(11, 13),
    ]
    return board(items + ends(2.5, 7.5, 21.5, 7.5), 24, 14, 0.4)


def slot_double(y):
    """Slot x = 11 to 13 under two tracks of SIG that touch: along y = 7.5 and along `y`."""
    items = [
        track(2.5, 7.5, 21.5, 7.5, 1, "SIG"),
        track(2.5, y, 21.5, y, 1, "SIG"),
        slotted(11, 13),
    ]
    return board(items + ends(2.5, 7.5, 21.5, 7.5), 24, 14, 0.4)


def slot_no_net():
    """`slot_cross` without any net name."""
    return slot_cross().replace(' (net "SIG")', "").replace('(net "GND")', '(net "")')


def wide_clearance():
    """Full GND plane with a hole of 5 x 5 mm around a plated pad TP1 of SIG: 2 mm of clearance."""
    items = [
        track(2.5, 7.5, 21.5, 7.5, 1, "SIG"),
        zone("GND", "B.Cu", [(1, 1, 10, 13), (15, 1, 23, 13), (10, 1, 15, 5), (10, 10, 15, 13)]),
        pad("TP1", 12.5, 7.5, "SIG", '"*.Cu" "*.Mask"', "thru_hole", 1, " (drill 0.5)"),
    ]
    return board(items + ends(2.5, 7.5, 21.5, 7.5), 24, 14, 0.4)


def crossings():
    """Full GND plane with three short tracks of other nets on B.Cu that cross under SIG."""
    items = [track(2.5, 7.5, 21.5, 7.5, 1, "SIG"), zone("GND", "B.Cu", [(1, 1, 23, 13)])]
    items += [track(x, 6, x, 9, 1, f"X{x:g}", "B.Cu") for x in (7.5, 11.5, 15.5)]
    return board(items + ends(2.5, 7.5, 21.5, 7.5), 24, 14, 0.4)


def own_copper():
    """Track SIG over a pour of SIG (x = 4 to 20), then over GND with a slot x = 26 to 28."""
    gnd = [(1, 1, 3, 15), (3, 1, 35, 4), (3, 11, 21, 15), (21, 4, 26, 15), (28, 4, 35, 15)]
    items = [
        track(2.5, 7.5, 33.5, 7.5, 1, "SIG"),
        zone("SIG", "B.Cu", [(4, 5, 20, 10)]),
        zone("GND", "B.Cu", gnd),
    ]
    return board(items + ends(2.5, 7.5, 33.5, 7.5), 36, 16, 0.4)


def slot_thin_first():
    """Slot x = 11 to 13; a leftover of 0.3 mm lies before the track of 5 mm, same end points."""
    items = [
        track(2.5, 7.5, 21.5, 7.5, 0.3, "SIG"),
        track(2.5, 7.5, 21.5, 7.5, 5, "SIG"),
        slotted(11, 13),
    ]
    return board(items + ends(2.5, 7.5, 21.5, 7.5), 24, 14, 0.4)


def three_tracks():
    """Three tracks of SIG, each 2 mm wide, side by side over a full GND plane."""
    items = [track(2.5, y, 21.5, y, 2, "SIG") for y in (5, 7, 9)]
    items.append(zone("GND", "B.Cu", [(0, 0, 24, 14)]))
    return board(items + ends(2.5, 7, 21.5, 7), 24, 14, 0.4)


def slanted_slot():
    """GND plane with an open slot of 5 mm at 45 degrees (in steps of 1 mm) and a plated pad TP1."""
    gnd = [(1, 1, 23, 3)]
    for y in range(3, 13):
        gnd += [(1, y, y + 2, y + 1), (y + 7, y, 23, y + 1)]
    items = [
        track(2.5, 7.5, 21.5, 7.5, 1, "SIG"),
        zone("GND", "B.Cu", gnd),
        pad("TP1", 11.5, 7.5, "SIG", '"*.Cu" "*.Mask"', "thru_hole", 1, " (drill 0.5)"),
    ]
    return board(items + ends(2.5, 7.5, 21.5, 7.5), 24, 14, 0.4)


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
    "slot_overlap": slot_overlap(),
    "slot_pad": slot_pad(),
    "pad_clearance": pad_clearance(),
    "meander": meander(),
    "hairpin_slot": hairpin_slot(),
    "ground_strap": ground_strap(),
    "via_at_1mm": via_at_1mm(),
    "island": island(),
    "slot_long_overlap": slot_long_overlap(),
    "slot_twice": slot_double(7.5),
    "slot_side": slot_double(8.5),
    "slot_no_net": slot_no_net(),
    "wide_clearance": wide_clearance(),
    "crossings": crossings(),
    "own_copper": own_copper(),
    "slot_thin_first": slot_thin_first(),
    "three_tracks": three_tracks(),
    "slanted_slot": slanted_slot(),
}

if __name__ == "__main__":
    for name, text in BOARDS.items():
        pathlib.Path(f"{name}.kicad_pcb").write_text(text)
