# 263 - Currents of pins are slow with many diodes

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 254
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/263-pin-current-speed
- Merge into: dev
- Needs: none
- Related: 219, 254
- Decision: none
- Version impact: Z

## Goal

For every pin the solver looks at all junctions of the circuit in every step. 400 diodes with `cjo` behind one pin: 0.93 s without, 6.64 s with `.probe i(x1.p)` (one run each).

## Requirements

- R1: only the junctions of the devices at the pin are visited.
- R2: same bits in the results.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/pin_current.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 254; a cleanup does not fix bugs.
