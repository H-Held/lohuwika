# 201 - GPU: many runs of one small circuit at once - Eval

## Setup

Release build, `CARGO_TARGET_DIR` of its own, idle machine for timings.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | to be written when GPU work is decided | - |
| C2 | R1 | negative | `--gpu` on a machine without GPU | error, no silent CPU fallback |

## Required tests

- `all`; suite50 `same` against the base (output of default runs unchanged)

## Done when

- All checks pass on Linux and Windows CI.
