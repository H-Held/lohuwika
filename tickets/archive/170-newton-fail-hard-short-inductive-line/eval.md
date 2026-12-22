# 170 - Transient: Newton fails on a hard short on an inductive line - Eval

## Setup

`cargo build --release -p lohuwika-cli`, run from `tickets/170-newton-fail-hard-short-inductive-line/repro/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika run short_no_trip.cir -o out.csv` | exit 0; max `v(ds)` 73.6 V and max \|`i(vsh)`\| 233 A, each within 5 % (corrected 2026-12-22: the ticket named `v(drain)`, see SUMMARY.md) |
| C2 | R2 | positive | `lohuwika run long_line_1pct.cir -o out.csv` | exit 0; max `v(drain)` 26.2 V and max \|`i(vsh)`\| 0.39 A, each within 5 % |
| C3 | R1 | negative | `lohuwika run short_no_trip.cir --max-steps 10 -o out.csv` | step limit error, exit code 1 |
| C4 | R2 | negative | value check of C2 fed `v(drain)` and `i(vsh)` 10 % higher | rejected |
| C5 | edge | negative | netlist without solution: `B1 a 0 V=(v(a)>0.5)?0:1`, `R1 a 0 1k`, `.tran 1u 10u` | exit 1, same exit code and error line as on the base commit (confirmed 2026-12-21: `Newton iteration failed ... (t=0 s, dt=9.54e-14 s)`) |

## Required tests

- All fast tests, plus one regression test per netlist in `repro/`.

## Done when

- All checks and required tests pass.
