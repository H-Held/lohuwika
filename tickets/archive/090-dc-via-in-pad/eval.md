# 090 - Layout `dc`: a via inside a pad joins the layers; count of cells with two nets - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | fixture via in pad, `dc` | exit 0, total current 1 A through the via |
| C2 | R1 | negative | same fixture without the via | E0900 as today |
| C3 | R2 | positive | thermal array of 4 vias | 4 entries in `results.vias`, currents sum to the total |
| C4 | R3 | positive | cell painted by 3 nets | warning counts 1 cell |
| C5 | R3 | negative | board without conflicts | no warning |
| C6 | R1 | positive | strip fixture: 200 mm × 5 mm, J1 on F.Cu, strip and J2 on B.Cu, 4 vias across the width inside J1; reference: same, vias just outside J1, joined to J1 by a 5 mm F.Cu track | source-to-sink voltage drop of both equal within 1 % |
| C7 | R2 | negative | strip with J1, J2 and strip on F.Cu, no via | `results.vias` empty |

## Required tests

- `all`

## Done when

- All checks pass, all existing tests unchanged and green.
