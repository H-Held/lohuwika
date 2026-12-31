# 382 - Progress

Updated: 2026-12-31 04:39 UTC

## State

- Done: the search knows the vias that the net already has. Two tests, docs, CHANGELOG.

## Next step

- Batch, full run, CI, merge.

## Decisions and assumptions

- 2026-12-31: C3 expects exit 0, not 3: with 60 mm the pads are joined by tracks and one via. Better than the ticket assumed.
- 2026-12-31: two layer changes inside of one path can still be too close; that stays a conflict as before.

## Tests

| Command | Result |
|---|---|
| `cargo test --release -p lohuwika-route` (route, extensions) | 27 and 19 passed |
| `hole_distance` with the old `router.rs` | GND unrouted in both |
| small, dense, four, wall, corner: old and new program | same bytes |

## Test changes

None.
