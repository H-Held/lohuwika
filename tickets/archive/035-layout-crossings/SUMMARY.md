# 035 - Summary

- Result: `lohuwika layout crossings` counts crossings and near-collisions of straight connections between pads.
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `e2cbd13`, `tickets/035-layout-crossings/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | net classes come from the config (`[[crossings.class]]`) | KiCad keeps its classes in `.kicad_pro`, which the reader does not load |
| 2026-12-22 | `worst` ranks crossings first, then by missing distance | a crossing always needs a layer change or a detour |
| 2026-12-22 | E0730 comes when the config is read, also with other tools | all config errors work like that |
| 2026-12-22 | test boards are written in the test, not with KiCad | no KiCad on this machine |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-layout --test crossings` | 8 passed; 0 failed |
| unit test: tree against all 125 trees of 5 points | pass |
| C4: all pad pairs instead of the tree | the C3 test fails (6 sticks) |
| CI on the last commit (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests of `field.rs`, which CI runs) | 1922 passed 0 failed 16 ignored |

eval.md: C1 to C11 pass.

## Test changes

TC-035-1: `crossings` in the expected tool list of `unknown_tool_is_an_error`.

## Not verified, open points

None.
