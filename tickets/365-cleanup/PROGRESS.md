# 365 - Progress

Updated: 2026-12-30

## State

- Base: `0a45e200`. Review done, bug tickets 366 to 373 on `dev`, refactors done, `clippy` without a finding.
- Findings list with file, kind and result: `docs/reviews/2026-12-30-365-cleanup.md`.

## Next step

- Benchmark of 037-2, merge `dev` after 025 and 026, full run, CI, merge.

## Decisions and assumptions

- 2026-12-30: no test is changed, Henry plans the test rebuild. Missing tests: 373.
- 2026-12-30: files that 221, 358 and 359 changed are not touched, also when no lock covers them (order of Dennis).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | ok |

## Test changes

None.
