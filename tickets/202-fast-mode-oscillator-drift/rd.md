# 202 - Fast mode: oscillators and resonators do not drift

- Status: in-progress
- Difficulty: medium (measure first)
- Task: none
- Requested by: Dennis (2026-12-18, performance order: resources, recording, parallel runs)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/202-fast-mode-oscillator-drift
- Merge into: dev
- Needs: none
- Related: 164, 160
- Decision: none
- Version impact: Z

## Goal

Fast mode (164) takes larger steps without tmax and has an oscillation guard. It is not
measured whether oscillators and resonators keep amplitude and frequency over long runs.

## Requirements

- R1: For every suite50 `osc_*` and `lc_*` netlist and a lossless LC tank over 1000 periods: amplitude and frequency in fast mode within 1 % of normal mode (assumed limit, measured first).
- R2: Where R1 fails, the guard is fixed without looser tolerances in normal mode; fast mode output of passing netlists unchanged.

## Edge cases and errors

- A netlist that cannot meet R1: the fast mode falls back to the normal step for it, notice on stderr.

## Affected areas

- `crates/lohuwika-core` (fast mode step control).

## Out of scope

- Normal mode.

## Decisions and assumptions

- 2026-12-18: 1 % assumed; first a table of today's drift.
