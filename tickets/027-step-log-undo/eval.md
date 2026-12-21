# 027 - AI step log, undo, removal - Eval

## Setup

Fake IPC server plus real KiCad run, copy of a `demos/` board. A script makes
10 AI steps: 5 moves, 3 tracks, 2 vias, on different items unless a check says
otherwise. Session `--allow read,edit`, `--confirm=off` for tests.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | run 10 steps | `steps.jsonl` has 10 lines with `step` 1 to 10 and all fields of R1 |
| C2 | R1 | negative | edit that KiCad rejects | line has `status: failed`; no `applied` line for it |
| C3 | R2 | positive | undo step 10, compare file | first 10 lines byte for byte equal to before; one line added |
| C4 | R2 | negative | try to delete a line by hand and run `steps_list` | `skipped corrupt line` only for damaged lines; no line is rewritten (SHA-256 of intact lines) |
| C5 | R3 | positive | `steps_list(from=3, to=5)` | steps 3, 4, 5 with status |
| C6 | R3 | negative | `steps_list(from=5, to=3)` | error `from must not be greater than to` |
| C7 | R4 | positive | `step_undo(10)` | item state equals state before step 10 (compare saved copy) |
| C8 | R4 | negative | `step_undo(7)` while 10 is newest `applied` | error `step 7 is not the newest applied step; use step_remove or steps_undo_since` |
| C9 | R5 | positive | `step_remove(3)` (move of a footprint no later step touches) | footprint back at its old place; steps 4 to 10 still `applied` |
| C10 | R5 | negative | step 2 moves R5, step 8 moves R5 again; `step_remove(2)` | error `cannot remove step 2: item <uuid> was changed later by step 8`; board unchanged |
| C11 | R5 | negative | user moves R5 after step 2 by hand; `step_remove(2)` | error `cannot remove step 2: item <uuid> was changed later by the user`; board unchanged |
| C12 | R6 | positive | `steps_undo_since(6)` | steps 10 to 6 `undone`; steps 1 to 5 `applied`; board equals state after step 5 |
| C13 | R6 | negative | make step 8 impossible to undo (user deleted its item), `steps_undo_since(6)` | steps 10 and 9 undone, stops at 8 with its error; 7 and 6 untouched |
| C14 | R7 | positive | Ctrl+Z in KiCad after step 10 | status line for step 10 is `undone_by_user` |
| C15 | R7 | negative | Ctrl+Z of a user edit that is not an AI step | no status line is written |
| C16 | R8 | negative | session `--allow read`, `step_undo(10)` | `permission denied: tool step_undo needs level edit, session has read` |
| C21 | R8 | positive | session `--allow read,edit`, `--confirm=off`, unlocked item; `step_undo(10)` | undo applied, no permission or lock error |
| C22 | R4 | negative | user moves the item of step 10 by hand; `step_undo(10)` | error `cannot remove step 10: item <uuid> was changed later by the user`; board unchanged |
| C23 | R6 | negative | user moves the item of step 8 by hand; `steps_undo_since(6)` | steps 10 and 9 undone, stops at 8 with that conflict error; hand move kept |
| C17 | R9 | positive | kill `lohuwika-eda` between `pending` line and KiCad commit; restart | step marked `failed`; board unchanged |
| C18 | R9 | negative | kill after the commit but before `applied` is written; restart | step shown as `failed` but KiCad has the item; restart output names step and warns `step <n> may be applied in KiCad; check the board` |
| C19 | R1 | negative | log folder read-only, make an edit | `cannot write step log <path>: <reason>`; board unchanged |
| C20 | R4 | negative | `step_undo(99)`; `step_undo(10)` twice | `unknown step 99`; `step 10 is already undone` |

## Required tests

- `cargo test -p lohuwika-eda`, plus all fast tests.

## Done when

- All checks and required tests pass.
