# 249 - Trace: home path before a full stop is not shortened

- Status: in-progress
- Difficulty: easy (one function in `lohuwika-trace`)
- Task: none
- Requested by: cleanup 248
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/249-trace-home-full-stop
- Merge into: dev
- Needs: none
- Related: 087, 248
- Decision: none
- Version impact: patch

## Goal

A trace file does not show the user name when a sentence ends with the home path. Today
`cannot open /home/al. Try again` keeps `/home/al`, because a full stop counts as part of a name
(`/home/al.old`).

## Requirements

- R1: Home path, then one or more `.`, then the end of the text or a character that belongs to no
  file name: shortened to `~`, the full stops stay.
- R2: `/home/al.old/x` and `/home/al..old` stay as they are.

## Edge cases and errors

- `/home/al./x`: the same folder, shortened to `~./x`.

## Affected areas

- `crates/lohuwika-trace/src/redact.rs`: `shorten_home`.
- `docs/api/trace.md`, section "Redaction".

## Out of scope

- Everything before the home path (`continues_path`).

## Decisions and assumptions

- 2026-12-22: found while reading the code of 087, confirmed with the program.
