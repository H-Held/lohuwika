# 202 - Fast mode: oscillators and resonators do not drift - Eval

## Setup

Release build, `CARGO_TARGET_DIR` of its own, idle machine for timings.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | osc/lc netlists, `--fast` and normal, `.meas` of amplitude and period at the end | within 1 % |
| C2 | R2 | negative | netlist that drifts today (if any) | after the fix within 1 % |

## Required tests

- `all`; suite50 `same` against the base (output of default runs unchanged)

## Done when

- All checks pass on Linux and Windows CI.
