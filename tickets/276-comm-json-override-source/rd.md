# 276 - `comm check --json` names the data sheet as source of an own limit

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/276-comm-json-override-source
- Merge into: dev
- Needs: none
- Related: 041, 264
- Decision: none
- Version impact: Z

## Goal

With `[[comm_tolerance]]` in the project file the JSON shows the limit of the user together with the source and `verified: true` of the table. The text output is right.

## Requirements

- R1: source and `verified` in the JSON belong to the limit that is used.

## Affected areas

- `crates/lohuwika-cli/src/comm_cmd.rs`, `docs/api/`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
