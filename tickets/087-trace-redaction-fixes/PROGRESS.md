# 087 - Progress

Updated: 2026-12-22

## State

Both fixes, tests, docs done.

## Next step

CI green, then merge.

## Decisions and assumptions

- 2026-12-22: also turned around for the character after the home path: any character that cannot
  continue a name ends it. Before, `/home/al` followed by a line break or tab was not shortened.
- 2026-12-22: `-I`, `-L` count as flags only at the start or after a character that ends a path
  (`/x-I/home/al` stays).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-trace` | 12, 2, 2, 7, 15, 1 passed; 0 failed |
| new tests with the old functions | all 3 fail |

## Test changes

None.

## Open problems

None.
