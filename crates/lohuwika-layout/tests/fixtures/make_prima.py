# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Write the board of the tool peec (LoHuWiKa#080) as text in the KiCad 10 format.

Run from this folder: python3 make_prima.py
Needs no KiCad. Own drawing, no user data. Dimensions: README.md.
"""

import pathlib

from make_peec import board, pad, zone


def two_port():
    """Signal track over a return loop, a tap in the middle: two ports (README.md)."""
    track = '  (segment (start 4.5 5.5) (end 15.5 5.5) (width 1) (layer "F.Cu") (net "SIG"))'
    via = '  (via (at 15.5 5.5) (size 1) (drill 0.5) (layers "F.Cu" "B.Cu") (net "SIG"))'
    plane = zone(
        "SIG",
        "B.Cu",
        [
            (4, 5, 16, 6),
            (4, 5, 7, 13),
            (13, 5, 16, 13),
            (4, 10, 16, 13),
        ],
    )
    return board(
        [
            track,
            via,
            plane,
            pad("J1", 4.5, 5.5, "SIG"),
            pad("J2", 4.5, 5.5, "SIG", '"B.Cu" "B.Mask"'),
            pad("J3", 10.5, 5.5, "SIG"),
        ],
        20,
        16,
        0.4,
    )


if __name__ == "__main__":
    pathlib.Path("prima_two_port.kicad_pcb").write_text(two_port())
