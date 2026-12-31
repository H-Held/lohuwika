# 108 - Progress

Updated: 2026-12-31 04:21 UTC

## State

- R1, R2, R3 done: `src/pairs.rs`, `src/tune.rs`, `[route]` config, docs, CHANGELOG, tests, 4 new boards.

## Next step

- Clippy of the workspace, tests of the CLI, batch, full run, CI, merge.

## Decisions and assumptions

- 2026-12-31: a pair is one centre line, as wide as both tracks with their gap; both tracks are parallel lines of it. So the gap is exact.
- 2026-12-31: `pair_uncoupled` (more than the allowed length) is a finding; exit 3 only with `[route.pairs]`, so that boards without a config
  keep their exit code. The ticket names no text for it.
- 2026-12-31: no `pair_incomplete` for a lone `_N` (`RESET_N`). Small deviation from the ticket.
- 2026-12-31: supply nets (`BAT+`, `BAT-`) with wide tracks are no pair; found by a second review.
- 2026-12-31: serpentines never change a coupled section, so matching the two nets of a pair can fail. R1 goes first.
- 2026-12-31: nets of the order keep their first route. So the order counts also when nets do not collide.

## Ideas

- Bumps of both tracks of a pair together, to match pairs with each other. Vias in the coupled section.

## Tests

| Command | Result |
|---|---|
| `cargo test --release -p lohuwika-route` | all passed |
| `kicad_drc -- --ignored t108` with KiCad 10.0.8 | 5 passed |
| 6 harder boards (ends swapped, headers in line, wall on F.Cu, 3 crossing pairs with 16 other nets, narrow gap, 90 degrees), not in the repository | all nets routed, KiCad DRC 0 errors; 4 of 6 say `pair_uncoupled` |
| boards small, dense, four, wall, corner: old and new program | output the same, byte by byte |

| `two_nets_of_the_order_solve_their_conflict` without `stuck` | fails: 60 passes, D1 unrouted |

## Test changes

None. `route.rs` C8 got one more case.
