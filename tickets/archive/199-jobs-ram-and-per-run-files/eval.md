# 199 - `--jobs` limited by the RAM budget, files and timing per run - Eval

## Setup

Release build, `CARGO_TARGET_DIR` of its own, idle machine for timings.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R4 | positive | as R4 | peak RSS <= budget + 10 %, output equal to `--jobs 1` |
| C2 | R2 | positive | `--mc 5 -o out/` | 5 files, each equal to its rows in the single CSV |
| C3 | R3 | positive | `--timing` with `.step` | one record per step |
| C4 | R2 | negative | `-o out/` where `out` is a file | exit 1, error text exact |
| C5 | R1 | positive | `.step` of 8 runs, budget for 2 results, `--jobs 8` | at most 2 results held at once, output byte-identical to `--jobs 1` |
| C6 | R1 | negative | same with a budget far above all results | no wait, no notice |
| C7 | R3 | negative | `--timing` without `.step`/`--mc`/`--wc` | one record, no sum record |
| C8 | R4 | negative | result of one run larger than `--max-ram` allows as expected size | `notice: --jobs 1 because of --max-ram`, one run at a time |

## Required tests

- `all`; suite50 `same` against the base (output of default runs unchanged)

## Done when

- All checks pass on Linux and Windows CI.
