# 035 - Progress

- State: done on the branch. Next: CI green, then merge.
- How: `crossings.rs`: Prim tree per net, sweep over x, exact segment distance.

## Decisions and assumptions

- 2026-12-22: net classes come from the config (`[[crossings.class]]`). Reason: KiCad keeps its classes in `.kicad_pro`, which the reader does not load.
- 2026-12-22: `worst` ranks crossings first, then by missing distance.
- 2026-12-22: E0730 comes when the config is read, so also with other tools. All config errors work like that.
- 2026-12-22: test boards are written in the test, not with KiCad. No KiCad on this machine.

## Tests

- `cargo test -p lohuwika-layout --test crossings`: 8 passed; 0 failed.
- Unit tests: the tree equals the best of all 125 trees of 5 points.

## Test changes

- TC-035-1: tool list of `unknown_tool_is_an_error`.

## Open problems

None.
