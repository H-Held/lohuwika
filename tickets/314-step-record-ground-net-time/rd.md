# 314 - Bug: `.step --record pre-post` writes the time for a net that a part shorts to ground

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/314-step-record-ground-net-time
- Merge into: dev
- Needs: none
- Related: 311, 267
- Decision: none
- Version impact: Z

## Goal

With `--record pre-post=<x>,<y>` the CSV of a `.step` run has the time instead of 0 in the column of a net that a part shorts to
ground: `v(x1.t_rise)` of `generic_motor_dc` is 0.002 at 2 ms. Exit 0, no message. `--record all` and `on-fail` give 0. Cause by
reading: `row[k]` with `k` = 0 in `Around::row`.

## Requirements

- R1: Such a net is 0 in every record mode of `.step`, `--mc` and `--wc`, in CSV and in every other format.

## Edge cases and errors

- `--save` of only this net.
- Every other place that reads a solver row by the column index of a net.

## Affected areas

- `crates/lohuwika-cli/src/record_cmd.rs`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: 
