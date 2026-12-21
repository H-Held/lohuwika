# 160 - Transient: PWM into an inductive LED line stops with a step collapse - Eval

## Setup

`cargo build --release --locked`. `T=tickets/160-pwm-inductive-load-step-collapse`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3, R4 | positive | `lohuwika run $T/repro/led_line_clamp.cir --max-steps 1000000 -o clamp.csv` | exit 0; vdmax 25.005 V, ilk 2.1824 A, idmax 2.1454 A, idavg 68.47 mA, each within 2 % |
| C2 | R1, R3, R4 | positive | as C1 with `--fixed-step` | as C1 |
| C3 | R2, R3, R4 | positive | `lohuwika run $T/repro/led_line_no_clamp.cir --max-steps 1000000 -o open.csv` | exit 0; vdmax 175.25 V, ilk 2.2551 A, each within 2 % |
| C4 | R1, R2 | negative | C1 to C3 on the base commit | each exits 1 with `maximum step count 1000000 exceeded at t = ` or another solver error (proof that the tests detect the fault) |
| C5 | R4 | negative | C1 with `--max-steps 1000` | exit 1, `error: simulation failed: maximum step count 1000 exceeded at t = ` and `; raise it with --max-steps` |
| C6 | R3 | negative | test of C1 with the clamp diode removed from the netlist | `vdmax` check fails |
| C7 | R6 | negative | `git diff` of `engine-golden/`, default `Settings`, existing tests against base | no change |
| C8 | R5 | positive | read `SUMMARY.md` | cause and measurement named |
| C9 | R6 | positive | all existing tests and golden tests | pass |
| C10 | R5 | negative | the measurement named in `SUMMARY.md`, repeated on the base commit and with the fix | the value named as cause differs; if it is the same, the named cause is rejected |
| C11 | R1, R2 | positive | Rust test: both netlists, adaptive, `Settings::compiled = false`, `max_steps` 1000000 | both reach 384 us |

## Required tests

- all

## Done when

- All checks and required tests pass.
