# 268 - Summary

- Result: `lohuwika run --live` gives the checks, statistics and yield of all runs also when the first run, or every
  run, cannot be built. Docs: [live.md](../../../docs/api/live.md).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/268-live-first-run-fails/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | names of the measurements come from the `.meas` and `.check` lines, not from a run that can be built | they are the same in every run, also known when no run can be built, right for run 1 with any `--jobs` |
| 2026-12-23 | no run can be built: `yield` 0, not null | the docs say null only without a `.check` |

Rejected: take the first run that can be built. It costs up to one more import per run and gives nothing when all fail.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test live` (C1, `--jobs` 1, 2 and 3) | 10 passed; 0 failed |
| the two new tests with the old `step_cmd.rs` | both fail, as wanted |
| C2: `.step` and `--mc 20` with valid runs, `--jobs 1`, old and new program | same bytes |
| `cargo test --release -p lohuwika-cli`, fast tests | passed |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2611 passed 0 failed 17 ignored (batch of 271 276 272 268 274) |

## Test changes

None.

## Not verified, open points

- Windows only in CI. The medium tests of `lohuwika-cli` were not run.
