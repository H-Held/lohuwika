# 269 - Summary

- Result: `layout kelvin` gives the same tap for a load track in one or several pieces, straight, bent or with branches.
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/269-kelvin-tap-split-load-track/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the walk along the sense track goes on over the load track; if it leaves the pad or branches there, the tap is where the width first changed on the pad | the width is the only thing in the board that tells the two tracks apart |
| 2026-12-23 | with one width all the way through the pad, the tap is the place of the track next to the centre, now also between two corners | the same copper in one piece gives this already |
| 2026-12-23 | pieces of the same width and direction (0.001 rad) are one track | a branch at a cut else ends the track only when it is cut there |
| 2026-12-23 | a wider piece that ends on the pad belongs to the sense track | nothing shows that it carries the load |

## Rejected approaches

- only join the pieces of one line before the walk: a bent load track, or one with two widths, stays wrong.
- change `copper.rs`: `loops` and `decoupling` use the graph too.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout`, fast, without the 4 browser tests | 233 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs` | 17 passed; 0 failed |
| without the fix (old `kelvin.rs`) | `a_track_in_several_pieces_has_the_same_tap` fails: `two: 0.85` |
| C1: the boards `sep`, `touch`, `split` of the review | depth 0.1 mm, no finding |
| C2: tests of LoHuWiKa#258 | unchanged, passed |
| clippy, whole workspace; format | clean |
| full local run | 2593 passed 0 failed 17 ignored (batch of 273 277 265 269 270) |

## Test changes

None, only new tests.

## Not verified, open points

- Ambiguous: sense and load track of the same width. A load track of this width from the end of the sense track now counts as a track through the pad, also in two pieces (0.7 mm instead of 0.1 mm in the test board).
- Ambiguous: a load that goes on in a zone from a wide piece that ends on the pad: the tap is the end of that piece.
- Ambiguous: a sense track that gets wider on the pad before the load track starts: the tap is at its first change of width when the way leaves the pad or branches.
- Arcs: a track that branches off inside of an arc still ends the sense track there.
- The boards are written by a script, not opened in KiCad.
