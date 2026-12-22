# 070 - Part ratings - Eval

## Setup

`cargo build --release --locked`. `cargo run -p lohuwika-libcheck --release --locked -- library/` for format.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2, R3 | positive | 100 Ω, `pmax=0.25`, 10 V DC (1 W) | table row power, limit 0.25 W, worst 1.000 W, at 0 s |
| C2 | R2 | positive | same with 4 V (0.16 W) | no row, exit 0 |
| C3 | R4 | negative | C1 with `--ratings strict` | exit 3, `error E1090: 1 rating violations` |
| C4 | R4 | positive | C1 default | exit 0, table printed |
| C5 | R4 | positive | C1 `--ratings off` | no table |
| C6 | R5 | positive | pulse 10 % duty 1 W peak, `pavg=0.2` | no average violation (0.1 W), instantaneous only if `pmax` set |
| C7 | R1 | positive | library part with `[ratings]` passes libcheck | exit 0 |
| C8 | R1 | negative | library part with `[ratings] vmax = -5` | libcheck error names file and key |
| C9 | - | negative | `vmax=0` in netlist | exit 1, `error E1091: R1: vmax must be > 0` |
| C10 | - | positive | golden transient results | unchanged |
| C11 | R2 | negative | `pmax=1` at exactly 1 W | no violation (only above counts) |
| C12 | R3 | negative | no violation | no table, one line `ratings: no violations` |
| C13 | R5 | negative | 50 % duty, 1 W peak, `pavg=0.2` | `pavg` violation row, average 0.5 W |

## Required tests

- `all`

## Done when

- All checks pass.
