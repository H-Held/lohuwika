# 200 - Shooting: perturbed periods in parallel - Eval

## Setup

Release build, `CARGO_TARGET_DIR` of its own, idle machine for timings.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | 030 golden tests with `--jobs 1` and default | equal bits |
| C2 | R2 | positive | new circuit with N >= 16 (RC ladder, pulse source), idle machine with >= 8 cores, shooting phase with `--jobs 1` and `--jobs 8`, median of 3 | speed-up >= 4.8; table in SUMMARY |
| C3 | R1 | negative | bit comparison of C1 fed a result with one bit of one value flipped | rejected |
| C4 | R2 | negative | speed-up check of C2 fed the `--jobs 1` time for both | 1.0 < 4.8, rejected |
| C5 | R1 | positive | 030 circuit with N+1 < workers, `--jobs 8` | runs, bits equal to `--jobs 1` |

## Required tests

- `all`; suite50 `same` against the base (output of default runs unchanged)

## Done when

- C1, C3 to C5 pass on Linux and Windows CI; C2 passes on an idle machine (CI timing is not reliable).
