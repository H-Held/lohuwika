# 030 - Periodic steady state by shooting

- Status: in-progress
- Difficulty: expert (Newton on the period map, Jacobian by differences, convergence limits)
- Task: ENG-13
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/030-periodic-steady-state-shooting
- Merge into: dev
- Needs: LoHuWiKa#029 (done): `Transient` with `snapshot`/`restore` on `dev`
- Related: LoHuWiKa#018 (period estimate), LoHuWiKa#031 (keeps `Phi`), LoHuWiKa#173 (`--shoot auto`)
- Decision: none
- Version impact: Y

## Goal

Reach the periodic steady state without simulating the whole start-up.

## Requirements

- R1: CLI `lohuwika run --shoot <period_s> [--shoot-iter <n>] [--shoot-tol <rel>]`. Period given by the user. `--shoot auto` is not part of this ticket (LoHuWiKa#173).
- R2: Newton on `x - Phi(x) = 0`, `Phi` = state after one period starting at `x`. Jacobian by finite differences or Broyden updates. Defaults: 20 iterations, `shoot-tol` 1e-6 (max over states of `|x - Phi(x)| / (abstol + reltol*|x|)` <= 1).
- R3: After convergence the run restarts at t = 0 from the found state `x0` and runs to the `.tran` stop time. The CSV has the usual columns and time axis, preceded by the comment line `# shooting: period=<s> s, iterations=<n>`. The skipped start-up is not in the output; the first period is one period of the periodic solution.
- R4: `Phi` (state-transition matrix of the last iteration) is returned by the API (`ShootResult { x0, phi, residual, iterations }`) for LoHuWiKa#031.
- R5: Acceptance: buck converter test circuit: shooting result vs a long transient (settled) at 20 sample points of the last period: within the profile tolerance (`reltol` 1e-3, `abstol` 1e-6) ; runtime of both recorded in `SUMMARY.md`.
- R6: Own test circuits in `crates/lohuwika-cli/tests/data/shooting/` (not `steady/`, that folder belongs to LoHuWiKa#018):
  - `buck.cir`: copy of `examples/buck-12v-to-5v/circuit.cir` (period 10 us).
  - `dc.cir`: DC only, no time-dependent source (for example RC divider at a constant source).
  - `growing.cir`: no periodic solution, a state rises by a fixed amount every period (for example a `pulse` current source into a capacitor without a DC path except `gmin`).

## Edge cases and errors

Codes E0360-E0369 reserved (assumed). E0361 and E0364 belong to LoHuWiKa#173.

- E0360 `shooting: no convergence after <n> iterations, residual <r>`.
- E0362 `shooting: period must be > 0`.
- E0363 `shooting: circuit has no periodic solution near the start (period map singular)`.
- Circuit that is not periodic (DC): converges immediately, one period of constant values.

## Affected areas

- `crates/lohuwika-core/src/`: new `shooting.rs`; `crates/lohuwika-cli/src/lib.rs`; explain texts; `CHANGELOG.md`; `docs/TASKS.md` row ENG-13.
- New: `crates/lohuwika-cli/tests/data/shooting/{buck,dc,growing}.cir`, `crates/lohuwika-cli/tests/shooting.rs`.

## Out of scope

- `--shoot auto` and period detection (LoHuWiKa#173, LoHuWiKa#018), free-running oscillators with unknown period, cache (#031), harmonic balance.
- Inductor `ic` with `uic` in the importer (`crates/lohuwika-spice/src/parts/build.rs`) stays unsupported. Shooting sets the state inside the core, not through netlist initial conditions.

## Decisions and assumptions

- 2026-12-03: output starts at the shooting state (assumed).
- 2026-12-17: `auto` moved to LoHuWiKa#173, own test circuits (R6). Reason: test data and period detection come from #018, which is not built; `Needs` named only 029. Now 030 starts without 018 (Henry, 2026-12-17).
- 2026-12-21: R3: time starts at 0 and the `.tran` stop time is unchanged, so source phases stay those of t = 0 (assumed).
- 2026-12-21: C3: an unknown value of `--shoot` is a command line error, exit 2 (`--help`), not 1.

## Feasibility test 2026-12-17

Local prototype outside the repo (Newton shooting through the public API, finite differences). Circuit: `examples/buck-12v-to-5v/circuit.cir`, period 10 us. Results:

- Cold start `x = 0`: 2 Newton iterations, residual 5e-10 V. Period map almost affine.
- 2 024 accepted steps (9 period runs) instead of 166 929 for the 6 ms transient (x82). Time 6.1 ms instead of 297 ms (x49, median of 5, release, own build profile without LTO).
- Same `x*` for finite-difference steps x0.1 and x10 (base 0.05 V, 5 mA) and for start values near and far (12 V, 3 A, 5 V): deviation at most 7e-7 V, 2e-7 A. Repeat bit-identical.
- Long transient to 12, 20, 40 ms ends within 2e-8 V / 4e-8 A of `x*`. The 6 ms transient of the example is not settled (end state 0.1 mV / 0.16 mA off, LC tau = 2*R*C = 1 ms). Reference for C6 must be the 20 ms run, not 6 ms.
- `vout` avg 4.987313 V, ripple 8.41 mV, `iL` avg 0.99746 A, `iL` pp 0.6729 A. All three `.check` lines of the example pass.

Pitfalls found:

- State used: `v(out)`, `i(L1)`, `v(sw)` (capacitor, inductor, diode junction capacitance). Algebraic nodes follow from them. Finite differences over all MNA unknowns cost n+1 periods per iteration; restrict to dynamic states (capacitor voltages, inductor currents) or use sensitivities.
- `stepwise::Snapshot` is opaque: it restores a state, it cannot set or perturb one. `shooting.rs` needs crate-internal access to the transient state `x`.
- Inductor initial current is not available through the netlist (`ic of an inductor is not supported with uic`). The prototype used an equivalent DC current source parallel to L; inside the core this workaround is not needed.
- 2026-12-21: invalid option values give exit 2 like every other option (`--jobs 0`: E1052, exit 2).
