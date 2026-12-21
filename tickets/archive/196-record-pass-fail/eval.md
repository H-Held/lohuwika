# 196 - Pass/fail mode: measurements while running, no waveform - Eval

## Setup

Release build, `CARGO_TARGET_DIR` of its own, idle machine for timings.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | all measurement tests of `tests/` with `--record none` | same values, same exit |
| C2 | R2 | positive | RC netlist, T and 4T | RSS(4T) <= 1.1 RSS(T) |
| C3 | R3 | negative | a measurement that needs the whole run | exit 1, E1073 |
| C4 | - | negative | `--record none -o x.csv` | exit 2, E1074, no file |

## Required tests

- `all`; suite50 `same` against the base (output of default runs unchanged)

## Done when

- All checks pass on Linux and Windows CI.
