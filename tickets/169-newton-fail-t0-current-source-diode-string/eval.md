# 169 - Transient: Newton fails at t=0 with a current source on a diode string - Eval

## Setup

`cargo build --release -p lohuwika-cli`, run from `tickets/169-newton-fail-t0-current-source-diode-string/repro/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika run leak_diode_string.cir -o out.csv` | exit 0, CSV reaches 100 us, `v(d)` = 23.00 V ± 0.01 V in every row (24 V − 10 uA · 100 kOhm) |
| C2 | R1 | negative | value check of C1 fed `v(d)` = 24 V (current source lost) | rejected |
| C3 | edge | negative | netlist without solution: `B1 a 0 V=(v(a)>0.5)?0:1`, `R1 a 0 1k`, `.tran 1u 10u` | exit 1, same exit code and error line as on the base commit (confirmed 2026-12-21: `Newton iteration failed ... (t=0 s, dt=9.54e-14 s)`) |

## Required tests

- All fast tests, plus one regression test per netlist in `repro/`.

## Done when

- All checks and required tests pass.
