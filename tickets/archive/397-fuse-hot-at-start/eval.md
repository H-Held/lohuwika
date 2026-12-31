# 397 - `layout scenario`: a fuse above its melting point at the start - Eval

## Setup

The scenario with two fuses of `crates/lohuwika-layout/tests/scenario.rs`, `ambient_from_board = false`, `t_melt` = 419.5 °C.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | ambient 419.76, 450 and 500 °C, 80 A and 0.001 A | exit without error, fuses blown at t = 0 |
| C2 | R1 | positive | one fuse of two above `t_melt` | only this one is blown at t = 0 |
| C3 | R1 | negative | ambient 419.4 °C, 0.001 A | not blown at t = 0 |
| C4 | R2 | negative | unit test of `advance` with an element above `t_melt` | no step of 0 or below |
| C5 | R3 | positive | read the error table | program and docs name the same texts |

## Required tests

- `cargo test -p lohuwika-layout --test scenario`

## Done when

- All checks and required tests pass.
