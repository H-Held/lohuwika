# 197 - Summary

- Result: `--record on-fail` keeps only the rows of runs with a failed `.check`, `--record
  pre-post=<x>,<y>` only those around the failure. Docs:
  [table-file.md](../../../docs/api/table-file.md#only-failed-runs).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/197-record-on-fail-ring/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | a run is repeated only when its rows exceed 4 MiB, not always when the failure is known at the end (R3) | rows still in RAM are the same bits without a second run |
| 2026-12-22 | a long `on-fail` run is repeated also when the check fails on the way | its first rows are gone; only `pre-post` never repeats |
| 2026-12-22 | failure row: the first row at which a check is certain to fail | defined for every function; for `max` it is the crossing, not the peak |
| 2026-12-22 | exceeded ratings alone do not keep rows | R1 names checks only |
| 2026-12-22 | `pre-post` without `.step`, `--mc`, `--wc` and with `--window` is refused | single runs are out of scope; both choose rows |
| 2026-12-22 | CSV output of spilled rows holds 8 MiB instead of 64 MiB | needed for R4; writing 1.87 s against 1.82 s (one run), whole command equal (median 8.1 s, 5 runs) |

## R4: output and memory

`--jobs 1`, `.step` with 5 columns, 1 failing check:

| Sweep | `all` | `on-fail` | Factor |
|---|---|---|---|
| 100 steps, output | 3219 MB | 31.8 MB | 101 |
| 100 steps, all fail, output (C9) | 3219 MB | 3219 MB | 1 |
| 3 steps of 60 000 000 rows, peak RSS | 2379 MiB | 35 MiB | 68 |

The peak RSS does not depend on the number of steps: since 199 the rows of a run leave the RAM when
they are written. So a sweep of short runs cannot reach a factor of 50 in RAM (100 steps above:
45 MiB with `all`, of which 12 MiB are the program). The factor holds for runs of about 2 GB.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test record_on_fail` (C1 to C7) | 8 passed; 0 failed |
| `cargo test --release -p lohuwika-spice --lib watch` | 3 passed; 0 failed |
| suite50 `same` against the base | same: 50 of 50 equal |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2430 passed 0 failed 16 ignored (batch of 156 197 198 230) |

## Test changes

- TC-197-1: the message for a wrong `--record` value lists the new values.

## Open points

- `pre-post` rows are in RAM: a very large `x` or `y` needs memory outside `--max-ram`.
