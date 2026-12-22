# 028 - MCP schematic edit tools - Eval

## Setup

Fork build with eda#002, copy of a `demos/` schematic. Fake IPC server for
error tests. Session `--allow read,edit`, `--confirm=off` unless a check says
otherwise.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `sch_add_symbol` `Device:R` at (50.8, 50.8) | symbol exists at that position in the editor |
| C2 | R1 | negative | `sch_add_symbol` `Nope:Nothing` | error names `Nope:Nothing`; schematic unchanged |
| C3 | R1 | positive | `sch_add_wire` with 2 points | wire exists |
| C4 | R1 | negative | `sch_add_wire` with 1 point | `a wire needs at least 2 points`; schematic unchanged |
| C5 | R1 | positive | `sch_list_sheets`, `sch_get_netlist` | sheets and nets equal the editor's |
| C6 | R1 | negative | `sch_list_sheets` with the schematic closed | `the requested document <name> is not open` |
| C7 | R2 | positive | `sch_set_field` then Ctrl+Z once | old value back after one undo |
| C8 | R2 | negative | recorded session of one call | exactly one `BeginCommit` and one `EndCommit` |
| C9 | R3 | positive | `sch_move_item` | answer has `commit_id`, uuid, before, after |
| C10 | R3 | negative | failing call | no `commit_id` |
| C11 | R4 | positive | confirm on, `lohuwika-mcp confirm <id>` | edit applied |
| C12 | R4 | negative | confirm on, no confirm | after 60 s `edit not confirmed within 60 s`; schematic unchanged |
| C13 | R4 | negative | session `--allow read`; `sch_delete_items` | `permission denied: tool sch_delete_items needs level edit, session has read` |
| C14 | R5 | positive | on the fork `get_status` | features include `schematic_edit` |
| C15 | R5 | negative | same call on plain KiCad 10.0.8 | `this KiCad has no schematic API; use lohuwika-eda`; no request reaches KiCad |
| C16 | R1 | negative | `sch_add_label` on sheet `nope` | `sheet 'nope' not found; sheets: <list>` |

## Required tests

- `cargo test -p lohuwika-mcp`, plus all fast tests.

## Done when

- All checks and required tests pass.
