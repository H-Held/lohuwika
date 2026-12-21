# 022 - MCP PCB edit tools - Eval

## Setup

Fake IPC server with recorded session for tests; one run against real KiCad
10.0.8 with a copy of a `demos/` board (never the original). Session started
with `--allow read,edit`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `pcb_place_footprint` for `Resistor_SMD:R_0603_1608Metric`, ref `R99`, (50, 50) | footprint exists at (50, 50) in the editor |
| C2 | R1 | negative | `pcb_move_item` with an unknown uuid | error `the requested item ID is not present in the given document`; board unchanged |
| C3 | R2 | positive | call `pcb_add_track`; press Ctrl+Z once | track gone after one undo |
| C4 | R2 | negative | in the recorded session check the request order for one call | exactly one `BeginCommit` and one `EndCommit`; no item request outside |
| C5 | R3 | positive | `pcb_move_item` from (50, 50) to (52, 50) | answer has `commit_id`, uuid, before (50, 50), after (52, 50) |
| C6 | R3 | negative | call that fails | no `commit_id` in the answer |
| C7 | R4 | positive | call with confirm on, run `lohuwika-eda confirm <id>` within 60 s | edit applied |
| C8 | R4 | negative | call with confirm on, no confirm | after 60 s error `edit not confirmed within 60 s`; board unchanged (SHA-256 of saved copy equal) |
| C9 | R4 | negative | AI client token used on the control channel | refused `wrong token`; edit still pending |
| C10 | R5 | positive | KiCad rejects an item (fake server returns `AS_BAD_REQUEST`) | KiCad text returned unchanged; `EndCommit` sent with drop |
| C11 | R5 | negative | KiCad closes between `CreateItems` and `EndCommit` | error `KiCad closed during the request`; no crash |
| C12 | R6 | positive | edit an unlocked footprint | works |
| C13 | R6 | negative | edit a locked footprint | error `item <uuid> is locked`; no `BeginCommit` or item write request sent to KiCad |
| C14 | R7 | negative | session `--allow read`; call `pcb_add_via` | `permission denied: tool pcb_add_via needs level edit, session has read` |
| C17 | R7 | positive | session `--allow read,edit`; call `pcb_add_via` | via is created; no permission error |
| C15 | R1 | negative | `pcb_add_track` with net `NOPE` | `net 'NOPE' not found`; board unchanged |
| C16 | R1 | negative | `pcb_place_footprint` with ref `R99` twice | second call `reference 'R99' already exists`; one footprint |

## Required tests

- `cargo test -p lohuwika-eda`, plus all fast tests.

## Done when

- All checks and required tests pass.
