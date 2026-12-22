# 089 - Layout `--compare`: same value is `same`; numbers in every list and nested list compared; `--detail summary` cuts nested lists - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `dc strip --save-baseline`, then `--compare --json` | all trends `same` |
| C2 | R1 | negative | change the source current, `--compare` | changed values not `same` |
| C3 | R2 | positive | `field strip --save-baseline`, `--compare --json` | `hotspots.density[0].density_a_mm2` is a compared object |
| C4 | R3 | positive | `field` board with 11 vias above `via_limit_a`, `--detail summary` | `hotspots.vias` has 10 entries, `truncated` true |
| C5 | R3 | negative | same board with 10 vias | 10 entries, `truncated` false |

## Required tests

- `all`

## Done when

- All checks pass, all existing tests unchanged and green.
