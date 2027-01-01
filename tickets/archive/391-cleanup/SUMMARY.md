# 391 - Summary

- Result: 384, 385, 386, 387, 388 reviewed. 18 findings, 15 fixed, 3 kept with a reason. No bug, no behaviour change.
- Merged into: dev. Version impact: none.
- Findings and reasons: [report](../../../docs/reviews/2026-12-31-391-cleanup.md).
- Last complete progress: commit `f94d7b77`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | `part_limits` and `test_cmd` moved into suites | their reason to be programs of their own (open branch of 025) is gone |

## Tests

4 new tests of the checks in `tests/support/balance.rs`. `scripts/test-levels.py` gives the same table as before.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `f94d7b77` (Linux, local) | 4614 passed, 4 failed (browser), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52942279878 at `f94d7b77` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

## Test changes

None. No test was merged, removed or changed in what it checks. Tests of `part_limits` and `test_cmd` have the module name in front.

## Skipped files

As in the report of 374. No file of this cleanup is in a ticket that someone else holds.
