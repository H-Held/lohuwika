# 199 - Summary

- Result: with `.step`, `--mc`, `--wc` a run starts only when the RAM budget has room for its
  result; rows are written run by run. `-o <dir>/` writes one file per run, `--timing` one record
  per run and the sum. Docs: [docs/api/step.md](../../../docs/api/step.md)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `26928bd`, `tickets/199-jobs-ram-and-per-run-files/PROGRESS.md`

R4, C1: 8 steps, 300 000 rows of 4 columns each (9.6 MB), `--jobs 8`, one measurement each:

| Option | Peak RSS before | Peak RSS now |
|---|---|---|
| none | 410 MB | 86 MB |
| `--max-ram 40M` | 415 MB | 48 MB |

The CSV and the binary file are byte for byte the same in every case.

## Decisions

- 2026-12-22: with `--max-ram` the first run is alone and measured, as R1 says. With `auto` it
  estimates its size after 5 % of its time, else a default run would lose the time of one step.
- 2026-12-22: a result counts with its full size, also when a part is in the temporary file. So the
  notice of C8 comes for a result larger than the budget.
- 2026-12-22: `.meas` takes the rows one by one here too; the second copy of the result is gone.
  Measurements that need the whole run (`duty`, `.fft`) still copy it.
- 2026-12-22: the files of `--mc` and `--wc` in a folder have no columns for the values, so the values
  are on standard error.
- 2026-12-22: a binary file of a failed run is removed, so that no old result looks new.

## Rejected

- Whole CSV in RAM until the end (state before): this was the largest part of the memory.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test many_runs` (C1 to C8) | `9 passed; 0 failed` |
| unit tests of `room.rs` (C5, C6, C8: at most 2 results at once) | passed |
| suite50 `same`, base `ticket/195-record-checks-window` | `same: 50 of 50 equal` |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2060 passed 0 failed 16 ignored |

C1 on the base: 415 MB, limit of the test 64 MiB.

## Test changes

- TC-199-1: `unwritten_rows_give_a_message` uses the new writer; expected texts unchanged. In the
  same commit as the code, because the test does not compile without it.
- Reasons and evidence: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md)
