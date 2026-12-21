# 047 - HF return current and near field - Eval

## Setup

`cargo build --release --locked -p lohuwika-cli`. Fixtures of 049 plus
`slot_cross.kicad_pcb` (signal trace crossing a slot in the plane) and
`line.kicad_pcb` (straight trace, known current).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `field return_paths --freq 1e7 --view v.html` | viewer shows the 10 MHz layer; |J| maximum under the trace |
| C2 | R2 | positive | same with DC toggle | DC view: maximum not under the trace (resistive split) |
| C3 | R3 | positive | `line`, 1 A at 1 MHz, height 1 mm | |H| above the middle within 1 % of the analytic Biot-Savart value of a finite straight conductor |
| C4 | R3 | negative | temporary copy: distance not squared in Biot-Savart | C3 test fails |
| C5 | R4 | positive | `slot_cross --json --freq 1e7` | hotspot at the slot crossing with position |
| C6 | R4 | negative | same board without slot | no hotspot there |
| C7 | R5 | positive | C1 twice | identical HTML and JSON |
| C8 | edge | negative | `--freq ""` | exit 1, `error E0944: no frequency given` |
| C9 | edge | negative | near-field height 0 | exit 1, `error E0943: near-field height must be > 0 mm above the copper` |

## Required tests

- all tests of `lohuwika-layout`.

## Done when

- All checks pass on Windows and Linux.
