# 211 - Physics invariant tests and manufactured solutions

- Status: in-progress
- Difficulty: expert (numerics, branch currents of every device, tolerance from method order)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/211-physics-invariants
- Merge into: dev
- Needs: none
- Related: 082 (analytic Laplace cases), 003, 210, 213 (protects `tests/oracle/`)
- Decision: Henry, 2026-12-21 (first oracle data in protected folders of 213)
- Version impact: none

## Goal

Tests whose reference is fixed by maths and physics, not by another simulator
and not by own output. They check the solver (the way of computing), not the
part models. A wrong sign, a missing stamp or a wrong integration step breaks
an invariant at once, and nobody can "fix" the expected value.

## Requirements

- R1: Tellegen: for ≥ 6 circuits (linear RLC, diode bridge, MOSFET switch,
  ideal switch, transformer/coupled L, library part `generic_opamp`), at every
  stored time point: |Σ v_k·i_k| ≤ 1e-9 · Σ |v_k·i_k| + 1e-15 W over all
  branches.
- R2: Kirchhoff current law: same circuits, every node, every stored time point:
  |Σ i| ≤ 1e-9 · Σ |i| + 1e-15 A.
- R3: Lossless LC (no R): trapezoidal keeps E = ½CV² + ½LI² within 1e-6
  relative over 100 periods. Backward Euler: E strictly decreasing.
- R4: Superposition: linear circuit, two sources. Result with both = sum of
  results with each alone, ≤ 1e-9 relative, every node, every time point.
- R5: Impedance scaling: all R and L × k, all C / k (k = 10, 1e3): node voltages
  equal, currents / k, ≤ 1e-9 relative.
- R6: Convergence order: RC and series RLC with closed solution, max step h,
  h/2, h/4, h/8. Observed order log2(e_h / e_h/2) within ±0.3 of method order
  (trapezoidal 2, backward Euler 1).
- R7: Manufactured solutions: chosen v(t) = 1 + 0.5 sin(2π·1kHz·t) + e^(−t/1ms)
  on an RC node; current source computed from it analytically; solver result
  within the step-size bound of R6.
- R8: Formulas, circuits and tolerances in `crates/lohuwika-core/tests/oracle/`
  (data + derivation in comments). Test code in
  `crates/lohuwika-core/tests/invariants.rs` and `mms.rs`.
  Each circuit sets `reltol`, `abstol` and `vntol` in its oracle data tight
  enough for the limits above (default `reltol` 1e-4 is not).
- R9: Every check fails with one line: `<INVARIANT>: <circuit>: t=<s>,
  node|branch=<name>, value=<x>, limit=<y>`.
- R10: Each test fast class (≤ 2 s, release, median of 3).
- R11: `docs/TESTING.md` lists invariants, tolerance rule and R6 method.

## Edge cases and errors

- Device whose branch current is not observable: test support adds a probe;
  device must not be left out silently. List of covered devices in
  `tests/oracle/README.md`.
- Ideal switch event: invariants also hold at the event time point.
- Wrong data must be detected: each checker has a unit test with one corrupted
  value (sign of one branch current flipped) that must fail with R9 text.

## Affected areas

- `crates/lohuwika-core/tests/invariants.rs`, `mms.rs`, `tests/oracle/` (new)
- `crates/lohuwika-core/tests/support/` (probe helpers)
- `docs/TESTING.md`

## Out of scope

- No engine change. A broken invariant becomes a bug ticket with the R9 line,
  not a looser limit.
- Accuracy of part models vs real parts.
- Cases of 082.

## Decisions and assumptions

- 2026-12-21: tolerances above are start values (assumed). Builder may make them
  tighter, never looser without Henry's decision.
- 2026-12-21: invariants check computing, models are a separate check against
  measurements (Henry).
- 2026-12-21: solver tolerances per circuit, invariant limits unchanged (assumed).
