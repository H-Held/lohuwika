# 248 - Progress

Updated: 2026-12-22 UTC

## State

- Base: `dev` `1e8aac7`. Review done: 8 findings, 5 fixed, 3 kept; 1 bug: ticket 249.
- Findings, comparisons and benchmarks: `docs/reviews/2026-12-22-248-cleanup.md`.

## Next step

Merge `dev` after 160 and 003, full run, merge.

## Decisions and assumptions

- 2026-12-22: review by hand by the author of the tickets, no independent review.
- 2026-12-22: no test changed.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout` | all pass but 4 browser tests of `field` (no Chromium here, CI runs them) |
| `trace_cli`, `layout_cli`, `measure`, `record_none` | `19 passed`, `10 passed`, `25 passed`, `14 passed` |
| `cargo clippy -p lohuwika-layout -p lohuwika-cli --all-targets` | clean |

## Test changes

None.

## Open problems

None.
