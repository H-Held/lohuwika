# 212 - Generic models with exact target values

- Status: in-progress
- Difficulty: hard (closed forms for macromodels, parameter overrides, step-size tolerance)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/212-generic-model-targets
- Merge into: dev
- Needs: none
- Related: 082 (tolerance rule per step size), 211, 213, 150 (opamp state limit)
- Decision: Henry, 2026-12-21 (first oracle data in protected folders of 213)
- Version impact: none

## Goal

Users adapt generic parts with own parameters. Test that the engine computes
these parts right: give parameters, compute the exact result beforehand, compare.
Checks the computing path for adjustable models, not if the model matches a
real part.

## Requirements

- R1: `generic_opamp`, inverting amplifier: DC gain equals
  −(A0·Rf − r_out) / (A0·Rin + Rin + Rf + r_out), ≤ 1e-9 relative
  (`A0` = `a_ol`; no load besides `Rf`).
- R2: `generic_opamp`, non-inverting buffer, small step in linear range: output
  equals closed single-pole response V∞·(1 − e^(−t/τ)), τ from GBW and closed-
  loop gain, ≥ 200 time points, tolerance by step-size rule of 082 (or same
  rule in `tests/oracle/` if 082 not merged).
- R3: `generic_opamp`, input asking beyond rails: output equals rail minus
  headroom parameter exactly (≤ 1e-12 V), with no load.
- R4: R1–R3 with ≥ 3 parameter sets (A0, GBW, headroom) given as overrides in
  the netlist. Targets follow the parameters.
- R5: ≥ 3 further generic library parts with a closed-form behaviour (for
  example `generic_capacitor` with ESR step) with the same R1/R4 pattern. List
  with formula in `crates/lohuwika-cli/tests/oracle/README.md`.
- R6: Targets and formulas in `crates/lohuwika-cli/tests/oracle/`, tests in
  `crates/lohuwika-cli/tests/generic_targets.rs`. Fast class.
- R7: Failure line: `TARGET: <part>: <case>: param=<set>, t=<s>, want=<x>,
  got=<y>, limit=<z>`.

## Edge cases and errors

- Invalid override (unknown parameter name): existing library error code and
  text stay unchanged; test checks it.
- Parameter at its limit (A0 = 1, GBW minimum allowed): formula still matches.

## Affected areas

- `crates/lohuwika-cli/tests/generic_targets.rs`, `tests/oracle/` (new)
- Test netlists under `crates/lohuwika-cli/tests/data/generic_targets/`

## Out of scope

- No change of library parts or engine. Mismatch: bug ticket.
- Overload recovery time of `generic_opamp` (known gap, LoHuWiKa#150).

## Decisions and assumptions

- 2026-12-21: tests through the CLI, because users set overrides there (assumed).
- 2026-12-21: no SPICE `B` source in `lohuwika-spice` today; user formulas via library parameters only (assumed from code search).
- 2026-12-21: R1 includes `r_out` (default 50 Ohm): Vo/Vin of the loop with output resistance.
