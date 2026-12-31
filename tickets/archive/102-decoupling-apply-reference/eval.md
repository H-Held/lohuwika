# 102 - Decoupling: apply the manufacturer reference layout automatically - Eval

## Setup

`cargo build --release --locked`; KiCad with the MCP server of 022; test
board copy with two caps 4 mm away from the reference positions.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `--reference --apply` on the test copy | both caps at reference position ±0.01 mm and rotation ±0.1° |
| C2 | R2 | positive | same run | backup file exists and is byte-identical to the board before the run |
| C3 | R2 | negative | backup folder read-only | exit 1, `error E1326: cannot write backup '...': ...`, board hash unchanged |
| C4 | R3 | positive | `--dry-run` | planned moves printed, board hash unchanged, no backup written |
| C5 | R4 | negative | reference position covered by another part | `reference_apply_blocked: C5: courtyard collision with U2`, C5 not moved |
| C6 | R5 | positive | after C1 | line `apply: 2 moved, 0 blocked, 0 deviations left` |
| C7 | R6 | positive | cap with tracks | finding `reroute_needed: C4` |
| C8 | - | negative | board with unsaved changes in KiCad | exit 1, `error E1325: board has unsaved changes in KiCad; save or close it first`, nothing changed |
| C9 | R1 | negative | `--apply` without `--reference` | exit 2, `error: --apply needs --reference`, board unchanged |
| C10 | R3 | negative | `--dry-run` with a blocked move | blocked move listed, board hash unchanged |
| C11 | R4 | positive | reference position free | part moved, no `reference_apply_blocked` |
| C12 | R5 | negative | run where one move is blocked | summary `apply: 1 moved, 1 blocked, 1 deviations left` |
| C13 | R6 | negative | cap without tracks moved | no `reroute_needed` for it |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
