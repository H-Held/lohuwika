# 411 - Summary

- Result: with `capacitance = "full"` a track whose net is not in the netlist, or is a coil, is copper at 0 V and shields. A piece of a track
  without an own cell on the grid belongs to the nearest cell.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `9e99c562`.

## Decisions

| When | What | Why |
|---|---|---|
| 2027-01-01 | 0 V for a track without a node (assumed) | as planes without a node since 361 |

## Tests

New: `a_track_without_a_node_shields`, `a_track_without_a_node_shields_on_the_next_layer`; both fail on the old code (A to B 0.0348 pF instead
of 0). A board with 150 traces, all nets known: same bytes as before.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `9e99c562` (Linux, local; one batch with 410, 411) | 4745 passed, 35 ignored; 4 browser tests of `field` fail, no browser here |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check` | ok |
| CI 53061800366 at `9e99c562` | Linux, Windows, cargo deny: success |

Not checked: R3 (nearest cell) has no test of its own; no board was found that shows the difference.

## Test changes

None.
