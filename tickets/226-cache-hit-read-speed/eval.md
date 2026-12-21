# 226 - Cache hit slower than a new run: entry read at 70 MB/s - Eval

## Setup

Release build. 1 GB entry as in 191 SUMMARY. Base and branch interleaved, median of 5.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | profile of a hit | time split recorded in `PROGRESS.md` |
| C2 | R2 | positive | hit with `--save v(n1)` | >= 300 MB/s or faster than the new run |
| C3 | R3 | positive | hit output against `dev` | byte-identical |
| C4 | R3 | negative | entry with one damaged block | same W1460 / E1012 text as on `dev` |
| C5 | R1 | negative | sum of the recorded time parts against the measured hit time | a split that misses more than 10 % of the time is rejected |
| C6 | R2 | negative | same measurement on the base | fails C2 (the gain comes from the change) |

## Required tests

- `crates/lohuwika-cli/tests/cache.rs`; all fast tests

## Done when

- All checks and required tests pass.
