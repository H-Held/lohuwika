# 150 - Part format: limit the state of a `tau` signal (anti-wind-up), use it in `generic_opamp` - Eval

## Setup

`cargo build --release --locked`. Reference tests of `library/parts/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | Test part with `tau`, `min`, `max`; target steps far above `max` | state and signal stop at `max`, never above |
| C2 | R1 | negative | Same part without `min`/`max` | results byte-identical to base |
| C3 | R1 | negative | `min` > `max`, and `min` without `tau` | load error with documented code, no run |
| C4 | R3, R4 | positive | `generic_opamp` gain 10, input overdrives 10 x for 10 ms, then 0.1 V 1 kHz | output linear again within 100 us after the overdrive ends |
| C5 | R4 | negative | Same circuit on base (option A only) | recovery slower than 1 ms (shows the test catches wind-up) |
| C6 | R5 | positive | Gain 10, 0.1 V 1 kHz | 2 V peak to peak, tolerance of the 010 test |
| C7 | R2 | positive | Read `library/SPEC.md` | `min`, `max`, units, behaviour at the limit and errors described |

## Required tests

- All library reference tests, unit tests for C1 to C3.

## Done when

- All checks and required tests pass.
