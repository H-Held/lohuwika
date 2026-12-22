# 088 - Progress

Updated: 2026-12-22

## State

All 3 fixes, tests, docs done.

## Next step

CI green, then merge.

## Decisions and assumptions

- 2026-12-22: refused option in the place of the command: `usage` (rd.md, assumed). Unknown command
  `nope`: its name, as before.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --lib --test trace_cli --test layout_cli` | 58, 9, 16 passed; 0 failed |
| new tests with the old functions | all 3 fail |

## Test changes

None.

## Open problems

None.
