# 225 - `method=gear` with a `pulse` source: step limit on a plain RC

- Status: in-progress
- Difficulty: hard (cause unknown, step control)
- Task: none
- Requested by: ticket 196 (found while testing)
- Locked by: H-Held
- Base: dev
- Branch: ticket/225-gear-pulse-step-limit
- Merge into: dev
- Needs: none
- Related: 196
- Decision: none
- Version impact: Z

## Goal

Gear integration must run a plain RC with a pulse source. Today it stops with the step limit.

## Findings

- 2026-12-21, ticket 196, on base dev `3b9ed2b`: this netlist stops with
  `maximum step count 3000000 exceeded`:

  ```
  V1 in 0 pulse(0 5 0.1m 20u 30u 0.4m 1m)
  R1 in out 1k
  C1 out 0 47n
  .options method=gear
  .tran 2u 1m
  ```

- Same circuit with a DC source or a sine source: runs. Default method (trapezoidal): runs
  (assumed, check first).
- 196 tests use a sine source for the general solver because of this.

## Requirements

- R1: The netlist of Findings ends with exit 0 under `method=gear`.
- R2: Its `v(out)` matches the trapezoidal run within the existing transient tolerances of
  the test suite (no new, looser tolerance).
- R3: Golden data and suite50 results unchanged (`same: 50 of 50 equal`), unless a golden
  case uses gear with a pulse source; then decision for Henry.

## Edge cases and errors

- Pulse with rise or fall 0: no step limit either.
- A circuit that really needs more steps than the limit: still the same step limit error.

## Affected areas

- `crates/lohuwika-core` transient step control for gear, breakpoints of `pulse` sources.

## Out of scope

- Step limit value, trapezoidal method.

## Decisions and assumptions

- 2026-12-21: first find the cause (breakpoints, order reset after a corner, LTE).
