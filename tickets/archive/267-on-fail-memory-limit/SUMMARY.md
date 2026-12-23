# 267 - Summary

- Result: `lohuwika run --record on-fail` and `pre-post` keep `--max-ram`. The rows a run holds until its checks are
  known count, also when it passes. Docs: [step.md](../../../docs/api/step.md#ram-budget).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/267-on-fail-memory-limit/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | a passed run tells the budget the most bytes it held | the next run needs as much |
| 2026-12-23 | rows of `on-fail` above the budget go to the temporary file, as with `all` | keeps the budget when a later run is larger than those before |
| 2026-12-23 | `pre-post` tells the size of a run that fails | the next run may fail |
| 2026-12-23 | a run above the whole budget goes alone; the known notice `--jobs 1 because of --max-ram` now also comes here | no run waits forever |

Rejected: always reserve 4 MiB (short runs wait without need); wait for room in the middle of a run (runs could wait
for each other); drop rows early (the notice of the repeated run would depend on `--jobs`).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --lib` (C1: runs at once and bytes, counted by `Room`) | 92 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test record_on_fail` (C2, `--jobs` 1 and 8) | 10 passed; 0 failed |
| without the fix | 5 new tests fail, as wanted |
| old and new program, runs that fail and pass, `--jobs` 1 and 8, `--max-ram` auto and 8M | same bytes |
| `cargo test --release -p lohuwika-cli`, fast tests | 1021 passed; 0 failed, and the medium test of `record_on_fail`: 1 passed; 0 failed |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2684 passed 0 failed 17 ignored (batch of 267 243 079) |

Peak RSS, 51 steps of 200000 rows, all pass, `--max-ram 8M --jobs 32`, median of 5, two series, other builds running:

| `--record` | Before | After |
|---|---|---|
| `on-fail` | 122 and 117 MiB, 0.8 and 1.0 s | 23 and 21 MiB, 1.8 and 2.1 s |
| `all` | 43 and 35 MiB | 38 and 38 MiB |

## Test changes

None.

## Not verified, open points

- `on-fail` with a small budget takes longer, because fewer runs go at once.
- Without `--max-ram` the peak stays near 100 MiB with 32 jobs: the budget is 60 % of the free RAM.
- Windows only in CI.
