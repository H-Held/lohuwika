# 093 - Summary

- Result: the action names a report by the file name of the netlist without its last extension, also in a folder with a dot.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `ac8a435`, `tickets/093-action-report-name/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | `.cir` stays whole | `rd.md` R2, assumed |

## Tests

| Command | Result (summary line) |
|---|---|
| `examples/ci/selftest.sh <lohuwika>` | `selftest ok` |
| the same with the old `ci-action.sh` | fails: `two netlists named 'a'` |
| CI on `ac8a435` (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests of `field.rs`, which CI runs) | 1864 passed 0 failed 16 ignored |

eval.md: C1 to C6 pass.

## Test changes

None. New tests only.

## Not verified, open points

None.
