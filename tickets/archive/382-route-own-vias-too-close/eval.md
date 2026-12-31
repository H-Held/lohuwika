# 382 - Bug: `route` never solves two vias of one net that are too close - Eval

## Setup

`cargo test --release -p lohuwika-route`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `four.kicad_pcb`, inner layers blocked, `min_hole_to_hole` 6.1 mm, only `GND` | exit 0, all holes of `GND` at least 6.1 mm apart; fails before the fix |
| C2 | R2 | positive | small, dense, four, wall, corner: program before and after | same bytes |
| C3 | R3 | negative | `min_hole_to_hole` 60 mm (larger than the board) | exit 3, `GND` in `nets_unrouted` |

## Required tests

- `cargo test -p lohuwika-route`

## Done when

- C1 to C3 pass; docs and CHANGELOG (Z).
