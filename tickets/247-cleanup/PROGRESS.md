# 247 - Progress

Updated: 2026-12-22

## State

Review and refactoring done: [report](../../docs/reviews/2026-12-22-247-cleanup.md). Base `9b4e93a`.

## Next step

CI green (full run), then merge.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-trace` | all pass |
| `cargo test --release -p lohuwika-cli --test calc_cli --test trace_cli` | 12 passed, 18 passed |
| outputs before and after (`calc` 862 calls, `trace --html` 20 calls) | byte-identical |

## Test changes

None: no test merged or removed, no expected value or limit changed.

## Open problems

None.
