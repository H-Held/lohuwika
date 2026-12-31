# 400 - Corners of sources late in a long run are skipped - Eval

## Setup

`cargo build --release --locked`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | first netlist above | maximum of v(a) 1 V within 1e-6, area 2 nVs within 1e-3 |
| C2 | R3 | positive | second netlist, `linexact=1` | v(b) at 3640 s within 1e-6 of the exact value |
| C3 | R1 | positive | `PULSE(0 1 0 1n 1n 5 20)` in an RC, `linexact=1` and `0`, `.tran 10 20060` | both within 1e-3 of each other |
| C4 | R2 | negative | walk with `next_event` over 1000 periods at t > 1e4 s | no corner twice, none left out |
| C5 | R4 | negative | golden files and suite50 against `dev` | same bytes |
| C6 | R1 | negative | the old tolerance | C1 to C3 fail |

## Required tests

- `cargo test --workspace`

## Done when

- All checks and required tests pass.
