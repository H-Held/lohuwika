# 379 - Summary

- Result: review of 375, 376, 377, 023, 074, 114. 5 findings fixed without a change of behaviour, 10 are bugs in own tickets, 3 kept.
- Report with all findings: [docs/reviews/2026-12-31-379-cleanup.md](../../../docs/reviews/2026-12-31-379-cleanup.md).
- Merged into: dev. Version impact: none.
- Last complete progress: commit `93aede47`.

## Bug tickets

LoHuWiKa#380 (`create_part`, `run_erc`), LoHuWiKa#381 (`lohuwika session`, stepwise engine), and one more requirement in LoHuWiKa#378.

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `93aede47` (Linux, local; one batch with 102, 380, 381) | 4538 passed, 4 failed (browser), 30 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52895827356 at `93aede47` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

In a debug build `sim_tools::c8_c9_c10_long_run_running_percent_and_stop` fails: the first estimate comes after 54 s, its limit is 20 s. It passes in the release build,
which the rules ask for.

## Test changes

None.

## Skipped files

See the report.
