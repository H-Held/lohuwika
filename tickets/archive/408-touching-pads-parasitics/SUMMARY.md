# 408 - Summary

- Result: pads of two parts that touch or overlap are one node; the run does not end with `inductor must be positive finite` any more. The table says `<pad b> touches <pad a>`.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `da708531`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | pads and lands of vias that touch on the grid are one point before the net is solved | all are ideal copper; so the order of the parts does not count |
| 2026-12-31 | pads that touch only because the grid is coarse: the net stays ideal with `closes a gap` | no copper joins them |
| 2026-12-31 | short branches of the tree are joined shortest first; between two terminals the resistance of the copper counts | the junction went to the wrong pad, its resistance was lost |

## Tests

C1, C2: `t408_two_touching_pads_are_ideal`. C3: `t408_touching_pads_and_a_trace` (4 orders, 2 grids), `t408_touching_pads_share_a_node` (netlist).
C4: `t408_a_short_piece_of_a_long_trace`: on a board instead of numbers, because the unit tests in `src/` are locked by #392. Also `t408_pads_that_meet_at_a_land`.
C5: the program before ends with exit 1 on the boards of C1 and C3; the inductance of the short piece was 0.
A net with 60 parts without touching pads: same bytes.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `da708531` (Linux, local; one batch with 406, 408, 409) | 4713 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser on the machine), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 53040832549 at `da708531` | Linux, Windows, cargo deny: success |

## Test changes

None.
