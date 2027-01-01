# 047 - HF return current and near field - Eval

## Setup

`cargo build --release --locked -p lohuwika-cli`. Fixtures of 049 plus
`slot_cross.kicad_pcb` (signal trace crossing a slot in the plane) and
`line.kicad_pcb` (straight trace, known current).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `field return_paths --freq 1e7 --view v.html` | viewer shows the 10 MHz layer; \|J\| maximum under the trace |
| C2 | R2 | positive | same with DC toggle | DC view: maximum not under the trace (resistive split) |
| C3 | R3 | positive | `line`, 1 A at 1 MHz, height 1 mm | \|H\| above the middle within 1 % of the analytic Biot-Savart value of a finite straight conductor |
| C4 | R3 | negative | temporary copy: distance not squared in Biot-Savart | C3 test fails |
| C5 | R4 | positive | `slot_cross --json --freq 1e7` | hotspot at the slot crossing with position |
| C6 | R4 | negative | same board without slot | no hotspot there |
| C7 | R5 | positive | C1 twice | identical HTML and JSON |
| C8 | edge | negative | `--freq ""` | exit 1, `error E0944: no frequency given` |
| C9 | edge | negative | near-field height 0 | exit 1, `error E0943: near-field height must be > 0 mm above the copper` |
| C10 | R1 | negative | `--freq -5` | exit 1, error `E0951` of 049 passed through, no HTML written |
| C11 | R2 | negative | `--freq 1e-3`, both views | frequency view equals DC view within 1 % |
| C12 | R4 | positive | signal via without ground via within 1 mm, `--json --freq 1e7` | hotspot `layer change` with position |
| C13 | R4 | negative | same with ground via 0.5 mm away | no `layer change` hotspot |
| C14 | R4 | positive | `line`, `--json --freq 1e6` | near-field maximum listed with position within 2 mm of the trace |
| C15 | R4 | negative | same run | no near-field maximum farther than 5 mm from any current-carrying copper |
| C16 | R5 | negative | temporary copy: wall clock time written into the HTML | C7 test fails |

## Required tests

- all tests of `lohuwika-layout`.

## Done when

- All checks pass on Windows and Linux.
