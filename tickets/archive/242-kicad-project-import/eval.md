# 242 - Read-only KiCad project import: schematic to netlist - Eval

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R8 | positive | import `examples/kicad-rc`, run it and the hand-written netlist | exit 0; every node voltage equal within 1e-9 relative |
| C2 | R2, R3 | positive | test project with two units, rotated and mirrored symbols, bus, hierarchical sheet used twice | nets equal the committed reference list (made once with `kicad-cli sch export netlist`, version noted) |
| C3 | R2 | negative | two wires that cross without junction | two nets |
| C4 | R4 | positive | same symbol with project file entry, `Sim.*` fields and `Value` | entry of the project file is used; without it `Sim.*`; without both `Value` |
| C5 | R4 | negative | `[kicad.parts]` names `R99`, not in the schematic | exit 1, `E1493` with `R99` |
| C6 | R5 | negative | IC without a model | exit 1, `E1491` names reference and value; no output file |
| C7 | R4 | positive | same IC with `Sim.Enable` 0 | exit 0, IC not in the netlist |
| C8 | R6 | negative | board with one pad on another net | `W1490` names the reference; netlist written |
| C9 | R6 | positive | board that matches | no `W1490` |
| C10 | R7 | positive | SHA-256 of every KiCad file before and after C1 to C9 | unchanged |
| C11 | R7 | negative | `-o` names a file of the project with ending `.kicad_sch` | exit 2, file unchanged |
| C12 | edge | negative | cut file; missing sheet file; newer file version; sheet that contains itself | `E1490`, `E1492`, `E1494`, `E1495`, exit 1, no crash |
| C13 | R1 | negative | file does not exist | exit 1, error names the file |
| C14 | R3 | negative | labels `GND` and `0` in one project | both are net `0`, warning names both |
| C15 | R8 | positive | link check of the docs page | valid |

## Required tests

- all

## Done when

- All checks and required tests pass.
