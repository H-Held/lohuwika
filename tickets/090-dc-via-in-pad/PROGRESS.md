# 090 - Progress

Updated: 2026-12-22

## State

Fix, tests, docs done.

## Next step

CI green, then merge.

## Decisions and assumptions

- 2026-12-22: the pad takes the place of the covered via land, same net only. Pad painting unchanged.
- 2026-12-22: C3, C7 name `results.vias` of `dc`, which does not exist; JSON keys are out of scope. Checked with `hotspots.vias` of `field` and `Solution::via_current`.
- 2026-12-22: boards built in the test instead of `make_fixtures.py` (no KiCad here; `via_board` does the same).
- 2026-12-22: `field` reads the barrel current from `dc`; the sum over lands is wrong when a pad replaces a land.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-layout --test dc` | 24 passed |
| the same with the old via and count code | 4 new tests fail |

## Test changes

None.

## Open problems

None.
