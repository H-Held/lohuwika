# 276 - Progress

Updated: 2026-12-23 03:26 UTC

## State

Done. Not committed.

## Next step

Full test run and merge by the coordinator.

## Decisions and assumptions

- 2026-12-23: with an own limit `source` is `project file (reason: <reason>)`, the text of the normal output.
  `verified` is `false`: nobody compared the limit with a source.
- 2026-12-23: the notice "this limit is not verified against its source" still comes only for limits of the table;
  an own limit already has its own notice.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test comm` (C1, C2) | 14 passed; 0 failed |
| the same with the old `comm_cmd.rs` | `c5_override_with_reason_and_notice` fails, 13 passed; 1 failed |
| `--lib`, `docs_commands`, `test_pairs` | 88 + 7 + 3 passed; 0 failed |
| clippy, whole workspace | clean |

## Test changes

None. `c5_override_with_reason_and_notice` has further checks; the old ones are unchanged.

## Open problems

None.
