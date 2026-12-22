# 090 - Summary

- Result: a via inside a pad joins its layers in `layout dc` and `field`. The two-nets warning counts each cell once.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `cfa6977`, `tickets/090-dc-via-in-pad/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | the pad takes the place of the covered via land, same net only | painting stays, results without via in pad stay |
| 2026-12-22 | `field` reads the barrel current from `dc` (`Solution::via_current`) | the sum over lands is wrong when a pad replaces a land |
| 2026-12-22 | C3, C7 checked with `hotspots.vias` of `field` | `dc` has no `results.vias`; JSON keys are out of scope |
| 2026-12-22 | boards built in the test, not with `make_fixtures.py` | no KiCad on this machine; `via_board` did the same |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-layout --test dc` | 24 passed; 0 failed |
| the same with the old via and count code | 4 new tests fail |
| CI on `cfa6977` (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests of `field.rs`, which CI runs) | 1864 passed 0 failed 16 ignored |

eval.md: C1 to C7 pass.

## Test changes

None. New tests only.

## Not verified, open points

None.
