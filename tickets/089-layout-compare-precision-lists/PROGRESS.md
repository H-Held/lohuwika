# 089 - Progress

Updated: 2026-12-22

## State

Fix, tests, docs done.

## Next step

CI green, then merge.

## Decisions and assumptions

- 2026-12-22: both sides compared as written (4 decimals), because the baseline has no more.
- 2026-12-22: `delta` 0 is `same` also with `same_percent = 0`. Before: `changed`.
- 2026-12-22: entries with the same key (two pads with one number) pair in their order. Before: all with the first, so an unchanged board was not `same`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-layout --test config_baseline` | 17 passed |
| the same with the old `lib.rs` | 4 new tests fail |

## Test changes

None.

## Open problems

None.
