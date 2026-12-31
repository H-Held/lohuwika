# 389 - Speed: `short_no_trip.cir` takes 28 s instead of 1 s - Eval

## Setup

`cargo build --release --locked`. Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika run` of the file, time and memory | within R1 |
| C2 | R2 | positive | run with the commit before and with the commit itself | times in `SUMMARY.md` |
| C3 | R3 | negative | `the_step_limit_still_stops_the_run` | still stops with the same message |
| C4 | R4 | positive | suite50 before and after | table, within R4 |

## Required tests

- `short_on_line`, `regress_223`, all of `lohuwika-core`.

## Done when

- All checks and required tests pass.
