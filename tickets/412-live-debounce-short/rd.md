# 412 - `lohuwika live`: a slow look at the file shortens the 300 ms

- Status: in-progress
- Difficulty: easy (one place, time comes from the caller)
- Task: none
- Requested by: Henry
- Locked by: H-Held
- Base: dev
- Branch: ticket/412-live-debounce-short
- Merge into: dev
- Needs: none
- Related: 113, 398
- Decision: none
- Version impact: Z

## Goal

A change counts when the file stayed the same for 300 ms ([docs/api/live.md](../../docs/api/live.md)). The program takes the time of a look before it reads the file. A save between the two counts from before the save, so the 300 ms are too short by the length of the look.

Seen in CI on Windows (run 53081904839, `3e41763d`): `speed_medium::c1_the_lines_come_within_1_s` measured 0.2887 s from the save to the last check, the test needs at least 0.29 s. That this is the reason there is likely, not proven.

## Requirements

- R1: The 300 ms of a new content count from the end of the look that found it.
- R2: The 300 ms end at the start of a look: a look that only ends after them does not settle the content.

## Edge cases and errors

- A look without a duration: same times as before.
- Content that changes again within the 300 ms: they start anew, also after a slow look.

## Affected areas

- `crates/lohuwika-cli/src/live_cmd/watch.rs`, `mod.rs`.

## Out of scope

- The 300 ms, the time between looks, and the limits of the test `c1_the_lines_come_within_1_s`.
