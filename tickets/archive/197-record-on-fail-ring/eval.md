# 197 - Keep only failed runs, ring buffer around the failure - Eval

## Setup

Release build, `CARGO_TARGET_DIR` of its own, idle machine for timings.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `--mc 100` with tight check | CSV has rows only of failed runs, their values equal to `--record all` |
| C2 | R2 | positive | `pre-post=10,10` | at most 21 rows per failed run around the failure time |
| C3 | R3 | positive | check on `avg` | repeat named, rows equal to full run |
| C4 | R1 | negative | `on-fail` without `.check` | exit 2, E1075 |
| C5 | R1 | negative | `--mc 20 --record on-fail` with a check that always passes | CSV has the header only, statistics count 20 runs |
| C6 | R2 | negative | `pre-post=0,0` | exit 2, E1076 |
| C7 | R3 | negative | check that fails at a time point inside the run | no repeat notice on stderr |
| C8 | R4 | positive | 100 steps, 1 fails, `--jobs 1`, sweep with at least 2 GB output at `--record all` | bytes written and peak RSS at most 1/50 of `--record all` (SUMMARY) |
| C9 | R4 | negative | same sweep, all 100 runs fail | bytes written equal to `--record all` within 1 % |

## Required tests

- `all`; suite50 `same` against the base (output of default runs unchanged)

## Done when

- All checks pass on Linux and Windows CI.
