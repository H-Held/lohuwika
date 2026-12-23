# 198 - Plan once for all runs of `.step`, `--mc`, `--wc` - Eval

## Setup

Release build, `CARGO_TARGET_DIR` of its own, idle machine for timings.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R2 | positive | `tests/step.rs`, `tests/tolerance.rs` | all pass, output equal |
| C2 | R3 | positive | `--mc 1000` on suite50 short netlists, before and after | speed-up >= 1.3 median |
| C3 | R4 | negative | step with a value that changes the structure | full build, output equal to today |
| C4 | R1 | positive | `.step` with 10 element values, test counter of imports and plans | 1 import, 1 plan |
| C5 | R1 | negative | same counter on the step of C3 | more than 1 plan |
| C6 | R2 | negative | byte comparison of C1 fed one changed value | reports the difference |
| C7 | R4 | positive | step that changes only a value | no full build after the first run |

## Required tests

- `all`; suite50 `same` against the base (output of default runs unchanged)

## Done when

- All checks pass on Linux and Windows CI.
