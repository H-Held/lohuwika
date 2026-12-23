# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Write the board of LoHuWiKa#034 as text in the KiCad 10 format: decap.

Run from this folder: python3 make_decap.py
Needs no KiCad. Own drawing, no user data. Dimensions: README.md.
"""

import pathlib

from make_loops import board, part, track

U1 = [
    ("1", 20, 14, "VCC"),
    ("2", 20, 16, "SIG"),
    ("3", 20, 18, "SIG2"),
    ("4", 20, 20, "GND"),
    ("5", 26, 20, "SIG3"),
    ("6", 26, 18, "SIG4"),
    ("7", 26, 16, "VCC"),
    ("8", 26, 14, "GND"),
]

DECAP = board(
    part("U1", "IC", U1),
    part("C1", "100n", [("1", 27.5, 16, "VCC"), ("2", 27.5, 14, "GND")]),
    part("C2", "100n", [("1", 38, 16, "VCC"), ("2", 38, 14, "GND")]),
    part("C3", "100n", [("1", 10, 30, "A"), ("2", 10, 32, "B")]),
    # One line per piece, so that a test can remove single ones.
    track("VCC", 0.5, [(26, 16), (27.5, 16)]),
    track("GND", 0.5, [(26, 14), (27.5, 14)]),
    track("VCC", 0.5, [(27.5, 16), (38, 16)]),
    track("GND", 0.5, [(27.5, 14), (38, 14)]),
).replace("make_loops.py", "make_decap.py")

if __name__ == "__main__":
    pathlib.Path("decap.kicad_pcb").write_text(DECAP, newline="\n")
