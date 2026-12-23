# 258 - Summary

- Result: the Kelvin check takes the end of the sense track as the tap, with corners, arcs and tracks of the load,
  and on every layer of a plated hole. `--suggest` needs one net tie per shunt pad.
- Merged into: `dev`
- Version impact: Z

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the check follows the sense track from the edge of the pad to its end; it stops at a branch | the shortest way to the centre of the pad leaves the track too early |
| 2026-12-23 | a track that leaves the pad again: its place next to the centre is the tap | there is no end; same result as before |
| 2026-12-23 | the graph of the copper stays as it is | the tool `loops` uses it too |

## Tests

- 2442 passed 0 failed 16 ignored (batch of 254 258 259 260 261)
- `a_track_that_ends_too_deep_is_found_with_corners_and_arcs` (one piece, two, arc; with and without load track),
  `the_layer_of_the_track_does_not_change_the_tap_of_a_hole`, `no_suggestion_with_both_net_ties_on_one_pad`: all three
  fail without the fix.

## Test changes

None, only new tests.

## Open points

- The boards are written by a script, not opened in KiCad.
