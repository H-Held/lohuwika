# 194 - Memory budget `--max-ram` - Eval

## Setup

Release build, `CARGO_TARGET_DIR` of its own, idle machine for timings.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `--max-ram 1G` on `rc_l1_grid` with long `.tran` | spills (temporary file seen), CSV equal to default |
| C2 | R1 | negative | `--max-ram 8X` | exit 2, E1070 text exact |
| C3 | R2 | positive | Windows CI: run inside a job object with 2 GB limit | budget at most 60 % of the job room (debug line in `--timing`) |
| C4 | R5 | positive | `--max-ram 1G`, `.tran` T and 2T | RSS(2T) <= 1.1 RSS(T) |
| C5 | R4 | positive | suite50 `same` with `--max-ram 1G` and default | 50 of 50 |

## Required tests

- `all`; suite50 `same` against the base (output of default runs unchanged)

## Done when

- All checks pass on Linux and Windows CI.
