# 081 - Exact time steps for linear subcircuits (matrix exponential), measure first

- Status: in-progress
- Difficulty: expert (partitioning, matrix exponential accuracy, coupling to nonlinear part)
- Task: ENG-20 (speed idea that needs a measurement first)
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/081-exact-linear-steps
- Merge into: dev
- Needs: none
- Related: 029, 080, 008 (sparse LU)
- Decision: none
- Version impact: Y

## Goal

Linear parts (filters, RLC, reduced board models) have an exact solution
per step: x(t+h) = e^(Ah) x(t) + input term. Larger steps without error from
the trapezoid rule. First measure if it pays off; build only then.

## Requirements

- R1: Phase 1 (measure): prototype on 5 benchmark circuits (RC ladder 100,
  LC filter 7th order, buck converter with LC output, 080-style reduced model
  if present, mixed circuit 30 % linear). Report `docs/design/081-exact-steps.md`:
  run time and accuracy vs current engine, at equal max error. Start from the existing
  propagator `ExactStepper` (`crates/lohuwika-core/src/sim/linear_exact.rs`).
- R2: Decision rule: phase 2 only if run time −30 % or better on at least 2
  circuits at equal accuracy; else ticket ends `done` with the report and
  status note "not built".
- R3: Phase 2: option `.options linexact=1`: engine splits linear
  subcircuits that touch nonlinear parts only through ports, steps them with
  precomputed e^(Ah) (Padé with scaling and squaring), couples at ports.
- R4: Results with `linexact=1` equal default results within the engine's
  tolerances on all golden circuits.

## Edge cases and errors

- Step size changes: e^(Ah) cache per distinct h, cache limit 64 entries, then recompute (no error).
- Linear part with singular A (e.g. floating capacitor loop): falls back to normal method, notice `linexact: <part> not eligible: <reason>`.

## Affected areas

- `crates/lohuwika-core/` (partition, stepping), `crates/lohuwika-math/` (expm), `docs/design/081-exact-steps.md`, `CHANGELOG.md`.

## Out of scope

- Nonlinear circuits as a whole.

## Decisions and assumptions

- 2026-12-09: Release: later (Henry). Measure-first rule from ENG-20.
- 2026-12-21: R1 names the existing `ExactStepper`. C8 runs with `linexact=1`; Padé order 1 with scaling and squaring could still pass, so the break is now `I + A·h`.
