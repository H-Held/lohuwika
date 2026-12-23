# 272 - `lohuwika emi`: shortest documented period is refused

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/272-emi-shortest-period
- Merge into: dev
- Needs: none
- Related: 105, 264
- Decision: none
- Version impact: Z

## Goal

The docs and the message E1353 name 33.3 ns, but the real limit is 1/30 MHz = 33.33 ns. `--period 33.3n` is refused with a message that contradicts itself.

## Requirements

- R1: message and docs name a value that is accepted.

## Affected areas

- `crates/lohuwika-core/src/emi.rs`, `docs/api/emi.md`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
