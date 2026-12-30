# 359 - Prototype: whole time steps as machine code

- Status: in-progress
- Difficulty: expert (code generator, same bits as today)
- Task: none
- Requested by: Henry
- Locked by: H-Held
- Base: dev
- Branch: ticket/359-whole-step-machine-code
- Merge into: dev
- Needs: none (163 done)
- Related: 163, 192, 364
- Decision: none
- Version impact: none

## Goal

Measure what it brings to compile the whole time step instead of only the equation system.

## Requirements

- R1: `LOHUWIKA_STEP=code` runs the loops around the equation system as machine code. Without it nothing changes.
- R2: The output has the same bytes with and without the switch.
- R3: A review names the split of the time, the limit, the measured gain and the next steps.

## Edge cases and errors

- No machine code (`LOHUWIKA_CODE=table`, other systems), saturating inductors, more than one core: today's loops run.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/compiled/`, `docs/reviews/`, `scripts/bench/`.

## Out of scope

- On by default, a whole Newton iteration, other modes: 364.

## Decisions and assumptions

- 2026-12-30: an environment variable like `LOHUWIKA_CODE`, not an option: it is a prototype.
