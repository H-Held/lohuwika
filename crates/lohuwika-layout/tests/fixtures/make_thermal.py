# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Write the board of LoHuWiKa#037 as text in the KiCad 10 format: fin.

Run from this folder: python3 make_thermal.py
Needs no KiCad. Own drawing, no user data. Dimensions: README.md.
"""

import pathlib

FIN = """\
(kicad_pcb (version 20260206) (generator "make_thermal.py")
  (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
  (setup (stackup
    (layer "F.Cu" (type "copper") (thickness 0.07))
    (layer "dielectric 1" (type "core") (thickness 1.46) (material "FR4"))
    (layer "B.Cu" (type "copper") (thickness 0.07))))
  (footprint "own:R1" (layer "F.Cu") (at 0.5 5)
    (property "Reference" "R1" (at 0 0) (layer "F.SilkS"))
    (property "Value" "heater" (at 0 0) (layer "F.Fab"))
    (pad "1" smd rect (at 0 0) (size 1 10) (layers "F.Cu" "F.Mask" "F.Paste") (net "S"))
  )
  (footprint "own:TP1" (layer "F.Cu") (at 99.5 5)
    (property "Reference" "TP1" (at 0 0) (layer "F.SilkS"))
    (property "Value" "end" (at 0 0) (layer "F.Fab"))
    (pad "1" smd rect (at 0 0) (size 1 10) (layers "F.Cu" "F.Mask" "F.Paste") (net "S"))
  )
  (zone (net "S") (layer "F.Cu")
    (polygon (pts (xy 0 0) (xy 100 0) (xy 100 10) (xy 0 10)))
    (filled_polygon (layer "F.Cu") (pts (xy 0 0) (xy 100 0) (xy 100 10) (xy 0 10)))
  )
  (gr_rect (start 0 0) (end 100 10) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts"))
)
"""

if __name__ == "__main__":
    pathlib.Path("fin.kicad_pcb").write_text(FIN, newline="\n")
