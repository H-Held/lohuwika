# 035 - Layout tool: crossings - Eval

## Setup

`cargo build --release --locked -p lohuwika-cli`. Fixtures (KiCad 10, own drawing):
`cross_x.kicad_pcb` (net A pads at (0,0),(10,10); net B pads at (0,10),(10,0)),
`cross_none.kicad_pcb` (same 4 pads, net A (0,0),(10,0), net B (0,10),(10,10):
parallel, no crossing; same refs as `cross_x` for compare),
`star.kicad_pcb` (net N with 4 pads, known MST), `near.kicad_pcb` (two
parallel sticks 0.3 mm apart).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R4 | positive | `crossings cross_x.kicad_pcb` | `crossings` = 1, at (5,5) |
| C2 | R4 | negative | `cross_none.kicad_pcb` | `crossings` = 0 |
| C3 | R1 | positive | `star.kicad_pcb` | 3 sticks, total length equals hand MST |
| C4 | R1 | negative | temporary copy: connect all pad pairs instead of MST | C3 test fails (6 sticks) |
| C5 | R2, R4 | positive | `near`, width 0.25 mm, clearance 0.2 mm | `collisions` = 1 (0.3 < 0.45) |
| C6 | R2, R4 | negative | `near`, width 0.05 mm, clearance 0 | `collisions` = 0 |
| C7 | R2 | positive | `current_a = 10`, ΔT 10 K, 35 µm | width equals IPC-2221 hand value in test within 0.01 mm |
| C8 | R2 | negative | `current_a = 0` | exit 1, `error E0730: current_a must be > 0 for net 'A'` |
| C9 | R3 | positive | net `GND` with zone | `GND` in excluded list, no sticks of `GND` |
| C10 | R3 | negative | same, `exclude_nets = []` and zone removed | `GND` sticks counted |
| C11 | R5 | positive | baseline `cross_x`, compare `cross_none` | `trend` `better` |

## Required tests

- all tests of `lohuwika-layout`.

## Done when

- All checks pass on Windows and Linux. R6 text in `docs/api/layout.md`.
