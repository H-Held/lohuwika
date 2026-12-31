# 393 - Corners of single pulses are skipped, pulses too small without a warning - Eval

## Setup

`cargo build --release --locked`. The netlist of `rd.md` as test input.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | unit test: period 10 us, delay 0 and 1 ms, 500 periods, walk with `next_event` | 4 corners per period, times within 1e-12 s of `delay + k * period + offset` |
| C2 | R2 | positive | `lohuwika run` with `.tran 20u 6m` and `.tran 1u 6m 0 5u` | every pulse 1.00 uVs, mean 0.1 V |
| C3 | R1 | negative | limited number of pulses, `t` after the last one | no further corner (infinity) |
| C4 | R1 | negative | the old line `start + 2.0 * period` | C1 and C2 fail |

## Required tests

- `cargo test --workspace`

## Done when

- All checks and required tests pass.
