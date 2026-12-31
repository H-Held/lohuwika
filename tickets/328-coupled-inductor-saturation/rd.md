# 328 - Coupled inductors saturate: `l_vs_current` with `coupling`

- Status: in-progress
- Difficulty: expert
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/328-coupled-inductor-saturation
- Merge into: dev
- Needs: none
- Related: 316, 287, 307
- Decision: none
- Version impact: Z

## Goal

Since 316 the table `l_vs_current` counts in netlists, but not for coupled windings: they stay constant and the program warns. A constant
M next to a falling L gives no energy function: `generic_inductor_coupled` has L = 1.8 uH = M from 17 A on, so `L1 L2 - M^2` is 0.
Idea of 316: a leakage part per winding and one common flux, `phi = (1 - |k|) F(i1) + |k| F(i1 + s i2)`, which stores energy correctly.

## Requirements

- R1: Coupled windings with a table saturate in `.tran`, `--shoot` and at the operating point of `.ac`; the warning of 316 goes away there.
- R2: No energy from nothing over a closed cycle, for every coupling from -1 to 1.
- R3: Without a table the results keep their bytes.

## Edge cases and errors

- Coupling of exactly 1 and -1.
- Two windings with different numbers of turns: decide and document.
- The table is given for one winding, or for both in series aiding: say which, SPEC 13.4.
- `.pz` and `.noise`.

## Affected areas

- `crates/lohuwika-core/src/magnetics.rs`, `sim/circuit/`, both solvers, `crates/lohuwika-spice/src/parts/expand.rs`, SPEC, `docs/parts/inductors.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: 
