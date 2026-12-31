# 404 - `robust`: open and short of a coupled inductor

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bugs get their own ticket)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/404-robust-coupled-inductors
- Merge into: dev
- Needs: none
- Related: LoHuWiKa#331, #362
- Decision: none
- Version impact: Z

## Goal

`lohuwika robust` can break and short an inductor that a `K` line names. Today the part becomes a resistor, the `K` line finds no inductor, and the fault
counts as `breaks: no convergence (E1452: ... no inductor 'l1' in the netlist)`. No simulation ran, so the verdict means nothing.

## Requirements

- R1: `open`: the winding stays with its coupling, 1 TOhm in series. `short`: 1 mOhm between its ends, the coupling stays, so the short is seen by the other
  windings.
- R2: The same for the couplings of a board (`coupling=on`, #362).
- R3: Inductors without `K` and all other parts give the same reports as before.

## Edge cases and errors

- An inductor in several `K` lines: all of them stay.

## Affected areas

- `crates/lohuwika-spice/src/fault.rs`, `docs/api/robust.md`.

## Out of scope

- Faults of the coupling itself.

## Decisions and assumptions

- 2026-12-31: found while testing #362, seen with a plain `K` line on `c7cedb9c`.
