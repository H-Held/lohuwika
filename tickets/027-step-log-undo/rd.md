# 027 - AI step log with trace, undo and removal of single steps

- Status: blocked
- Difficulty: expert (inverse edits on live user data, conflicts with later changes, append-only log)
- Task: INT-13
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/027-step-log-undo
- Merge into: dev
- Needs: LoHuWiKa#022: PCB edit tools with commit and before/after values; LoHuWiKa#026: event stream; 241: events from the fork (client name, user undo)
- Related: LoHuWiKa#028, eda#004
- Decision: none
- Version impact: Y

## Goal

Every single AI step is written to its own line in a log file. A human can read
the log, trace what the AI did, and undo or remove steps one by one. Part of
INT-13 (watch mode, [KICAD_FORK.md](../../docs/integration/KICAD_FORK.md) section 9a).

KiCad's undo is one linear stack (Ctrl+Z). Removing a step from the middle is
not what that stack does. So this ticket does not use it: `lohuwika-eda` undoes
a step with a new commit that applies the inverse (assumed; verify that IPC
has no undo call). Removal of an older step works only when no later change
touches the same items. Otherwise it is refused with the conflict named.

## Requirements

- R1: One MCP edit call (LoHuWiKa#022, LoHuWiKa#028) writes one record before it
  reports success. File: `<project>-lohuwika/steps/steps.jsonl`, append only, one
  JSON object per line: `step` (integer, from 1, never reused), `t`, `tool`,
  `args`, `commit_id`, `by` (`ai`), `status` (`applied`), `items` (per item:
  `uuid`, `op`, `before`, `after`). Item data is stored so the step can be
  reversed (KiCad text format of the item, or protobuf text, record the choice).
- R2: The log is never rewritten. Undo, removal and user changes add new lines
  (`kind: "status"`, `step`, `status`, `t`, `reason`). Current status of a step
  is the last line about it.
- R3: Tool `steps_list(from, to, status)` (level `read`) returns steps with
  status.
- R4: Tool `step_undo(step)` (level `edit`) applies the inverse of the newest
  `applied` step as one commit, only if each of its items still equals its
  `after` value in KiCad (a deleted item must still be absent). Otherwise the
  conflict error of R5 and nothing changed. Older step: refused, use R5.
- R5: Tool `step_remove(step)` (level `edit`) removes an older step if no
  later `applied` step has the same item UUID and each of its items still equals
  its `after` value in KiCad. Otherwise error `cannot remove step <n>: item
  <uuid> was changed later by step <m>` or `... by the user`. Nothing changed.
- R6: Tool `steps_undo_since(step)` undoes all `applied` steps from the newest
  down to `step`, newest first, each with the conflict check of R4. It stops at
  the first failure and reports which steps were undone.
- R7: If the user undoes a step in KiCad (Ctrl+Z, event `undo` with the
  `commit_id`), the status becomes `undone_by_user`.
- R8: Edits and undo follow the same rules as LoHuWiKa#022 R4 to R7:
  permission level, confirmation, locked items.
- R9: Crash safety: a record is flushed to disk before the KiCad commit
  starts as `pending` and set to `applied` or `failed` after. At start,
  `pending` records with no commit are marked `failed`.

## Edge cases and errors

- Unknown step: `unknown step <n>`.
- Step already undone: `step <n> is already undone`.
- Log file not writable: the edit is refused: `cannot write step log <path>:
  <reason>`. No edit without a log.
- Corrupt line when reading: skipped with `skipped corrupt line <n> in <file>`;
  never rewritten.
- Inverse of a deleted item that cannot be created again (library part gone):
  error with the part name; nothing changed.

## Affected areas

- `crates/lohuwika-eda/`, `docs/api/` (log format, tools).

## Out of scope

- Follow view, narration, speed and step mode, allowed area (rest of INT-13).
- Git. Undo of user steps.

## Decisions and assumptions

- 2026-12-03: log must be written even when the activity log (LoHuWiKa#026) is off.
  It is the safety record of AI edits. It contains design data only, stays
  local. (assumed)
- 2026-12-21: `step_undo` and `steps_undo_since` had no conflict check and could overwrite hand edits; same rule and error text as `step_remove`.
