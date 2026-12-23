# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Write the boards kelvin_* (LoHuWiKa#085, #086) and divider (LoHuWiKa#086) as text in the KiCad 10 format.

Run from this folder: python3 make_kelvin.py
Needs no KiCad. Own drawing, no user data. Dimensions: README.md.
"""

import math
import pathlib

CENTRE = (30.0, 20.0)  # middle of the shunt on the board
PAD_X = 3.05  # pad centre: 4.7 mm gap, 1.4 mm wide pads
EDGE = 2.35  # inner pad edge


def turn(p, deg):
    """KiCad rotation: counter-clockwise on screen, y down."""
    a = math.radians(deg)
    return (p[0] * math.cos(a) + p[1] * math.sin(a), -p[0] * math.sin(a) + p[1] * math.cos(a))


class Board:
    def __init__(self, deg=0.0):
        self.deg = deg
        self.items = []

    def at(self, p):
        x, y = turn(p, self.deg)
        return f"{CENTRE[0] + x:.6f} {CENTRE[1] + y:.6f}"

    def part(self, ref, value, lib, pos, pads, extra="", rot=0.0):
        """`pads`: number, x, y, width, height, net; in part coordinates."""
        rot += self.deg
        out = [
            f'  (footprint "{lib}" (layer "F.Cu") (at {self.at(pos)} {rot:g})',
            f'    (property "Reference" "{ref}" (at 0 0) (layer "F.SilkS"))',
            f'    (property "Value" "{value}" (at 0 0) (layer "F.Fab"))',
        ]
        if extra:
            out.append(f"    {extra}")
        for n, x, y, w, h, net in pads:
            net = f' (net "{net}")' if net else ""
            out.append(
                f'    (pad "{n}" smd rect (at {x:g} {y:g} {rot:g}) (size {w:g} {h:g})'
                f' (layers "F.Cu" "F.Mask" "F.Paste"){net})'
            )
        self.items += out + ["  )"]

    def track(self, net, points, width=0.25):
        for a, b in zip(points, points[1:]):
            self.items.append(
                f'  (segment (start {self.at(a)}) (end {self.at(b)}) (width {width:g})'
                f' (layer "F.Cu") (net "{net}"))'
            )

    def shunt(self):
        self.part(
            "R1", "5m", "own:R_2512", (0, 0),
            [("1", -PAD_X, 0, 1.4, 3.4, "VBUS"), ("2", PAD_X, 0, 1.4, 3.4, "VOUT")],
        )

    def load(self, y2=0.0, width2=3):
        """Current connectors with tracks to the middle of the shunt pads, or `y2` beside it."""
        for ref, x, net, y, width in [
            ("J1", -12, "VBUS", 0, 3),
            ("J2", 12, "VOUT", y2, width2),
        ]:
            self.part(ref, "M4", "own:Terminal", (x, 0), [("1", 0, 0, 5, 5, net)])
            self.track(net, [(x, y), (math.copysign(PAD_X, x), y)], width)

    def tie(self, ref, tap, out, current, sense, rot=None):
        """Net tie: pad 1 at `tap` on the shunt, pad 2 0.4 mm further in direction `out` or `rot`."""
        if rot is None:
            rot = 0.0 if out > 0 else 180.0
        self.part(
            ref, "NetTie_2", "own:NetTie-2_0.2mm", tap,
            [("1", 0, 0, 0.2, 0.3, current), ("2", 0.4, 0, 0.2, 0.3, sense)],
            '(net_tie_pad_groups "1, 2")\n'
            "    (fp_poly (pts (xy 0 -0.15) (xy 0.4 -0.15) (xy 0.4 0.15) (xy 0 0.15))"
            ' (stroke (width 0) (type solid)) (fill yes) (layer "F.Cu"))',
            rot,
        )

    def ina(self, plus, minus):
        """SOT-23-8, pins 1 to 4 at the shunt side; inputs on pins 1 and 2."""
        x = [-0.325, 0.325, 0.975, 1.625]
        nets = [plus, minus, "GND", "ALERT"]
        pads = [(str(k + 1), x[k], 0, 0.4, 0.9, nets[k]) for k in range(4)]
        nets = ["SDA", "SCL", "VCC", "GND"]
        pads += [(str(k + 5), x[3 - k], 2.6, 0.4, 0.9, nets[k]) for k in range(4)]
        self.part("U1", "INA", "own:SOT-23-8", (0, 6), pads)

    def text(self):
        return "\n".join(
            [
                '(kicad_pcb (version 20260206) (generator "make_kelvin.py")',
                "  (general (thickness 1.6))",
                '  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))',
                *self.items,
                '  (gr_rect (start 10 5) (end 50 35) (stroke (width 0.05) (type solid))'
                ' (fill no) (layer "Edge.Cuts"))',
                ")\n",
            ]
        )


def tied(tap1=(-2.45, 0.0), tap2=(2.45, 0.0), way1=None, way2=None, deg=0.0, load=()):
    """Two net ties and the sense pair; `tap`: centre of pad 1 of the net tie."""
    b = Board(deg)
    b.shunt()
    b.load(*load)
    b.tie("NT1", tap1, 1, "VBUS", "SENSE_P")
    b.tie("NT2", tap2, 1 if tap2[0] > PAD_X else -1, "VOUT", "SENSE_N")
    b.ina("SENSE_P", "SENSE_N")
    b.track("SENSE_P", way1 or [(-2.05, tap1[1]), (-0.25, tap1[1]), (-0.25, 6)])
    b.track("SENSE_N", way2 or [(2.05, 0), (0.25, 0), (0.25, 6)])
    return b


def on_track():
    """Tap 2 at the lower edge of the current track, 2 mm outside of the pad."""
    b = Board()
    b.shunt()
    b.load()
    b.tie("NT1", (-2.45, 0), 1, "VBUS", "SENSE_P")
    b.tie("NT2", (3.75 + 2, 1.35), 1, "VOUT", "SENSE_N", -90)
    b.ina("SENSE_P", "SENSE_N")
    b.track("SENSE_P", [(-2.05, 0), (-0.25, 0), (-0.25, 6)])
    b.track("SENSE_N", [(5.75, 1.75), (5.75, 2.75), (0.25, 2.75), (0.25, 6)])
    return b


def divider():
    """Supply and ground track, 30 x 3 mm between the pads; taps in the middle and at the end."""
    b = Board()
    for y, net, refs in [(0, "VOUT", ("J1", "J2")), (8, "GND", ("J3", "J4"))]:
        for ref, x in zip(refs, (-16.5, 16.5)):
            b.part(ref, "M3", "own:Terminal", (x, y), [("1", 0, 0, 3, 3, net)])
        b.track(net, [(-16.5, y), (16.5, y)], 3)
    # Pad 1 up, pad 2 down. The net FB has no tracks.
    for ref, value, x, y, up, down in [
        ("R71", "10k", 0, -4, "FB", "VOUT"),
        ("R72", "10k", 0, 4, "FB", "GND"),
        ("R73", "10k", 16.5, -4, "FB", "VOUT"),
        ("C3", "10u", 16.5, 4, "VOUT", "GND"),
    ]:
        pads = [("1", 0, -0.8, 0.8, 0.8, up), ("2", 0, 0.8, 0.8, 0.8, down)]
        b.part(ref, value, "own:0603", (x, y), pads)
    b.track("VOUT", [(0, 0), (0, -3.2)], 0.5)
    b.track("VOUT", [(16.5, -3.2), (16.5, 3.2)], 0.5)
    b.track("GND", [(0, 4.8), (0, 8)], 0.5)
    b.track("GND", [(16.5, 4.8), (16.5, 8)], 0.5)
    return b


def shared():
    """Input 1 is wired to the current track, input 2 has its own track from the pad."""
    b = Board()
    b.shunt()
    b.load()
    b.ina("VBUS", "VOUT")
    b.track("VBUS", [(-7, 0), (-7, 6), (-0.325, 6)])
    b.track("VOUT", [(2.45, 0), (0.25, 0), (0.25, 6)])
    return b


def four_terminal():
    b = Board()
    pads = [("1", -PAD_X, 0, 1.4, 3.4, "VBUS"), ("2", -1.6, 0, 0.6, 0.6, "SENSE_P")]
    pads += [("3", 1.6, 0, 0.6, 0.6, "SENSE_N"), ("4", PAD_X, 0, 1.4, 3.4, "VOUT")]
    b.part("R1", "5m", "own:R_2512_Kelvin", (0, 0), pads)
    b.load()
    b.ina("SENSE_P", "SENSE_N")
    b.track("SENSE_P", [(-1.6, 0), (-0.25, 0), (-0.25, 6)])
    b.track("SENSE_N", [(1.6, 0), (0.25, 0), (0.25, 6)])
    return b


BOARDS = {
    "good": tied(),
    # Tap 2 on the outer edge; its track goes round the pad, the load track beside it.
    "outer": tied(
        tap2=(3.65, 0),
        way2=[(4.05, 0), (4.5, 0), (4.5, 2.5), (0.25, 2.5), (0.25, 6)],
        load=(-1.2, 1),
    ),
    "offset": tied(tap1=(-2.45, -1.2)),
    "wide": tied(
        way1=[(-2.05, 0), (-2, 0), (-2, 2.2), (-4.5, 2.2), (-4.5, 5.2), (-0.325, 5.2), (-0.325, 6)],
        way2=[(2.05, 0), (2, 0), (2, 5.2), (0.325, 5.2), (0.325, 6)],
    ),
    "shared": shared(),
    "4t": four_terminal(),
    "rotated": tied(deg=37.0),
    "track": on_track(),
}

if __name__ == "__main__":
    for name, board in BOARDS.items():
        pathlib.Path(f"kelvin_{name}.kicad_pcb").write_text(board.text(), newline="\n")
    pathlib.Path("divider.kicad_pcb").write_text(divider().text(), newline="\n")
