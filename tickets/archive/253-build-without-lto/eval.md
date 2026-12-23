# 253 - Release build without link time optimization - Eval

## Setup

One build with `lto = "off"`, one with `CARGO_PROFILE_RELEASE_LTO=fat`, each in its own
`CARGO_TARGET_DIR`. Idle machine for timings.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | build of 4 test programs of `lohuwika-cli` with both settings | `off` is faster |
| C2 | R2 | positive | long suite50 netlists, median of at least 5 runs | median within 3 % |
| C3 | R3 | positive | suite50 `same` with both programs | all equal |
| C4 | R3 | negative | tests of the suite50 tool | a different line is reported |

## Required tests

- `all`

## Done when

- All checks pass on Linux and Windows CI.
