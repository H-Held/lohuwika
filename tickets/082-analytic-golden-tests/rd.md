# 082 - Golden tests from exact Laplace solutions

- Status: in-progress
- Difficulty: medium (formulas, tolerance per step size, test data)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/082-analytic-golden
- Merge into: dev
- Needs: none
- Related: 003 (test pairs), 078, 081
- Decision: none
- Version impact: Z

## Goal

Exact reference values independent of any other simulator: inverse Laplace
transform of simple linear circuits gives closed-form curves.

## Requirements

- R1: Test module `analytic` with at least: RC and RL step, RC ramp, RC sine
  (with transient part), series RLC step under-, over- and critically damped,
  parallel RLC current step, 2-stage RC ladder.
- R2: Each case: netlist, closed formula in a comment with derivation source
  (H(s) and inverse transform), compared at ≥ 200 time points.
- R3: Tolerance per case derived from `.tran` max step and method order, plus
  `reltol`·|value| + `abstol` of the run and the error of the first step (backward
  Euler after start and breakpoints) (documented formula), not a fixed loose number.
- R4: Runs in fast test class (< 1 s each).
- R5: `docs/TESTING.md` lists the module and the tolerance rule.

## Edge cases and errors

- Comparison failure prints case, time, expected, got, tolerance.

## Affected areas

- `crates/lohuwika-core/tests/analytic.rs` (or CLI tests), test netlists, `docs/TESTING.md`.

## Out of scope

- Nonlinear analytic cases.

## Decisions and assumptions

- 2026-12-09: Release: later (Henry).
- 2026-12-21: a tolerance from method order alone ignores step control (`reltol`, `abstol`) and the backward-Euler restart step (`transient.rs`, `restart`).
