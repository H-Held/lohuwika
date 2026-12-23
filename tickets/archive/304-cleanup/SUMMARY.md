# 304 - Summary

- Result: cleanup after 279, 110, 287, 288, 101 and parts of 233 and 237. 11 bugs found and shown by runs (B1 to B11), none
  fixed here. Refactoring in `lohuwika-layout` only: shared helpers for the config, for findings and for part files. No
  change in results. Report: [2026-12-23-304-cleanup.md](../../../docs/reviews/2026-12-23-304-cleanup.md).
- Merged into: dev
- Version impact: N
- Last complete progress: `tickets/304-cleanup/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | refactoring only in `lohuwika-layout` | the libformat files with findings get bug tickets first |
| 2026-12-23 | new helpers are `pub(crate)` | the public API stays |
| 2026-12-23 | test helpers `number` and `changed` in `tests/common/mod.rs` | same body, no test and no check changed |
| 2026-12-23 | no entry in `CHANGELOG.md` | users see no difference, as in 278, 289 and 298 |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout`, fast tests | passed, except 4 browser tests of `tests/field.rs` (no Chromium here) |
| `cargo test --release -p lohuwika-cli`, 8 test files | 96 passed; 0 failed |
| 1073 layout configs, program before and after | same output, messages and exit codes |
| clippy, whole workspace; `cargo fmt --all --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 3264 passed 0 failed 17 ignored (batch of 281 298 013 173 304) |

## Test changes

None.

## Not verified, open points

- The bugs B1 to B11 are LoHuWiKa#306 to LoHuWiKa#310.
- Files not read are listed in the report for the next cleanup.
