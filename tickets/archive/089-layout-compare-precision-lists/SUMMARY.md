# 089 - Summary

- Result: `--compare` on an unchanged board: every value `same`, `delta` 0. Lists without a key are compared by position. `--detail summary` cuts lists at any depth.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `c85bd57`, `tickets/089-layout-compare-precision-lists/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | both sides compared as written (4 decimals) | the baseline has no more |
| 2026-12-22 | `delta` 0 is `same` also with `same_percent = 0` | before: `changed` |
| 2026-12-22 | entries with the same key pair in their order | two pads with one number: before, both were compared with the first |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-layout --test config_baseline` | 17 passed; 0 failed |
| the same with the old `lib.rs` | 4 new tests fail |
| CI on `c85bd57` (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests of `field.rs`, which CI runs) | 1864 passed 0 failed 16 ignored |

eval.md: C1 to C5 pass.

## Test changes

None. New tests only.

## Not verified, open points

None.
