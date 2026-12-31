# 108 - Summary

- Result: `lohuwika route` routes differential pairs side by side, gives groups of nets the same length and takes nets in a given order.
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `e07c328a`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | a pair is one centre line, as wide as both tracks with their gap; both tracks are parallel lines of it | the gap is exact, also at corners |
| 2026-12-31 | too much uncoupled length is `pair_uncoupled`; exit 3 only with `[route.pairs]` | R1 sets a limit; boards without a config keep their exit code |
| 2026-12-31 | two nets with the names of a pair, but a class track more than twice as wide as its pair width, are no pair; a warning says so | `BAT+` and `BAT-` would get 0.2 mm tracks without a word |
| 2026-12-31 | no `pair_incomplete` for a lone `_N` | deviation from the ticket: `RESET_N` and others are active low |
| 2026-12-31 | the gap below the clearance counts only for names that KiCad takes as a pair, and not against a clearance of `.kicad_dru` | KiCad reports errors else; the tests with KiCad cover both |
| 2026-12-31 | serpentines never change a coupled section | R1 goes first; so the two nets of a pair can miss a small tolerance |
| 2026-12-31 | nets of `[route] order` keep their first route | the order counts also without collisions; only conflicts among themselves route them again |

## Tests

- `route/tests/extensions.rs` (19), unit tests in `pairs.rs` and `tune.rs`, `route.rs` C8 with another order and other pairs, five tests with `kicad-cli`.
- A second review (another agent) found 12 points before the merge. Wrong results are fixed with a test each, but for a reported number after matching
  (no test alone) and a finished pair between tight pads (no test).
- `kicad_drc -- --ignored t108` with KiCad 10.0.8: 5 passed (USB pair, pair with vias, own names, custom rule, matched bus: 0 errors, 0 unconnected).
- 6 harder boards, not in the repository (ends swapped, headers in line, wall on F.Cu, 3 crossing pairs with 16 nets, narrow gap, 90 degrees): all nets
  routed, KiCad 0 errors; 4 of 6 say `pair_uncoupled`.
- Boards small, dense, four, wall, corner: old and new program write the same bytes.
- `two_nets_of_the_order_solve_their_conflict` fails without the fix (seen).
- Not checked: a real product board; memory of the pair search on large boards (limit of 6 million states, about 300 MB by calculation); KiCad on Windows.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `e07c328a` (Linux, local; one batch with 328, 378, 108, 382) | 4574 passed; 4 failed; 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52903834073 at `e07c328a` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

## Test changes

None.

## Open points

- Coupled sections come first and stay. On a tight board they can shut in another net; a line on standard error names the way without pairs.
- Ctrl+C counts only after all pairs are placed.
- Two vias of one net that are closer than the hole to hole distance stay a conflict in all passes, also without an order. Older than this ticket;
  ticket of its own.
- Bumps of both tracks of a pair together, to match pairs with each other. Vias inside of a coupled section.
