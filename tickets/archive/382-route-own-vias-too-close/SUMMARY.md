# 382 - Summary

- Result: a new via of `lohuwika route` keeps the hole to hole distance to the vias that its net already has. Before, such a net stayed unrouted.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `e07c328a`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | C3 expects exit 0 with one via, not exit 3 | with 60 mm the pads are joined by tracks; better than the ticket assumed |
| 2026-12-31 | two layer changes inside of one path can still be too close | rare; stays a conflict as before |

## Tests

- `route.rs`: `vias_of_one_net_keep_the_hole_distance`, `a_hole_distance_larger_than_the_board_leaves_one_via`. With the old code `GND` is unrouted in both (seen).
- Negative for unrouted nets: `c4_keepout_around_a_pad_leaves_one_net_unrouted`, unchanged.
- Boards small, dense, four, wall, corner: old and new program write the same bytes.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `e07c328a` (Linux, local; one batch with 328, 378, 108) | 4574 passed; 4 failed; 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52903834073 at `e07c328a` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

## Test changes

None.
