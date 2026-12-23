# 265 - Summary

- Result: `layout loops` and `layout decoupling` find a crossing also in a corner, in a pad or along a piece that the way takes twice. The parts add up, each positive, and the warning `crosses itself` comes.
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/265-loop-crossing-in-corner/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | a crossing needs that the two parts of the way change sides, in the corner or from the start to the end of a common piece | a way that only touches itself has the right area already |
| 2026-12-23 | a piece that runs there and back is left out before the check, also when it goes across another piece; before, that gave the warning | its current cancels; R3 |
| 2026-12-23 | a way with a crossing gets its area from strips with the number of turns; a part with two turns in one direction counts twice, as before | independent of the first pad; the old splitting depends on the order of the crossings |
| 2026-12-23 | with several crossings, parts of opposite direction that lie on each other can give less than before | the turns cancel there; ways with one crossing keep their value |
| 2026-12-23 | places closer than 1 um (`copper::SAME`) are the same corner | same limit as in the graph of the copper |
| 2026-12-23 | without a crossing the area still comes from `geom::polygon_area` on the unchanged points | bit-identical results |
| 2026-12-23 | the warning still looks only at the placement | as documented; its text speaks of the pad order |

## Rejected approaches

- split the way at every corner that it visits twice: a way that touches itself from inside would get a too large area.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout`, fast, without the 4 browser tests | 236 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs` | 17 passed; 0 failed |
| without the fix (old `area`) | `crossing_in_a_corner`, `touching_is_no_crossing`, `area_of_random_ways_by_counting`, `a_way_that_crosses_itself_in_a_corner` fail |
| `area_of_random_ways_by_counting`: 5000 random ways against the turns around every cell of a grid | passed |
| C1, C2: `lohuwika layout loops` with the board of the review | 50 mm2, warning and finding for both loops |
| clippy, whole workspace; format | clean |
| full local run | 2593 passed 0 failed 17 ignored (batch of 273 277 265 269 270) |

## Test changes

None, only new tests.

## Not verified, open points

- When only the routed way crosses itself, its area is right but no warning comes. This was so before.
- The boards are written by a script, not opened in KiCad.
