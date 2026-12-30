# 359 - Prototype: whole time steps as machine code - Eval

## Setup

`cargo build --release --locked`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `LOHUWIKA_STEP=code cargo test --release --locked -p lohuwika-core` | all pass |
| C2 | R1 | negative | same without the variable | all pass, golden data unchanged |
| C3 | R2 | positive | 50 netlists of suite50 and `rc_ladder_300.cir`, `--threads 1` and `auto`, with and without the variable | every pair of CSV files has the same bytes |
| C4 | R2 | negative | same comparison with one changed digit in one file | reported as different |
| C5 | R3 | positive | `docs/reviews/2026-12-30-whole-circuit-machine-code.md` | tables for split, limit and gain |

## Required tests

- `lohuwika-core`: all

## Done when

- All checks and required tests pass.
