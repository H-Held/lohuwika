# 333 - `timer_l1` 1.3 times faster (rest of 192 R4)

- Status: dropped
- Difficulty: hard (formulas are done; the rest is device or matrix time)
- Task: none
- Requested by: Henry (192 R4, moved by dennisclaude1 on 2026-12-26)
- Locked by: none
- Base: dev
- Branch: ticket/333-timer-l1-speed
- Merge into: dev
- Needs: 192 merged
- Related: 192, 163
- Decision: [192: timer_l1 speed](../../../decisions/closed/2026-12-26-192-timer-l1-speed.md) (closed: A)
- Version impact: Z

## Goal

R4 of 192 asked 1.3 times faster `solve_s` for `timer_l1` of suite50. With the formulas of
192 in the compiled loops it is 1.02 to 1.18 times (machine under load); the formulas were
only about 19 % of `solve_s`. Henry decides whether the limit stays.

## Requirements

- R1: `timer_l1_monostable_ring` (suite50): `solve_s` at least 1.3 times faster than `dev`
  before 192 (one core, median of 5, release, same machine), same CSV bits as before 192 or
  within 163 R3 of the general solver. Number as the decision says.

## Edge cases and errors

- No change of results beyond 163 R3.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/compiled/`.

## Out of scope

- Formulas (192).

## Decisions and assumptions

- 2026-12-26: moved from 192 R4, see the decision.
